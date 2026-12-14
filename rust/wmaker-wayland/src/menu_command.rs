//! src/misc.c ExpandOptions and parseuserinputpart. Pause expansion while
//! a dialog or the seat's PRIMARY source is supplying its answer.
use crate::WindowMaker;
use smithay::wayland::selection::primary_selection::request_primary_client_selection;
use std::{
    io::{self, Read},
    os::unix::net::UnixStream,
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub struct Expansion {
    output: String,
    rest: String,
    selection: bool,
}
pub enum Step {
    Prompt {
        title: String,
        caption: String,
        next: Expansion,
    },
    Selection(String),
    Ready(String),
}

fn field<'a>(input: &mut &'a str, comma: bool) -> Option<&'a str> {
    let text = input.get(1..)?;
    let mut depth = 0;
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                if depth > 0 {
                    depth -= 1
                } else {
                    *input = &text[i..];
                    return Some(&text[..i]);
                }
            }
            ',' if comma && depth == 0 => {
                *input = &text[i..];
                return Some(&text[..i]);
            }
            _ => {}
        }
    }
    *input = "";
    None
}

// Selection text can come from another client. Supply it as an argument
// instead of parsing it as shell syntax, including in echo '%s'.
fn selected_arg(output: &str) -> &'static str {
    let mut quote = None;
    let mut chars = output.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if q == c => quote = None,
            (Some('\''), _) => {}
            (_, '\\') => {
                chars.next();
            }
            (None, '\'' | '"') => quote = Some(c),
            _ => {}
        }
    }
    match quote {
        Some('\'') => "'\"${1}\"'",
        Some('"') => "${1}",
        _ => "\"${1}\"",
    }
}

impl Expansion {
    pub fn new(command: String) -> Self {
        Self {
            output: String::new(),
            rest: command,
            selection: false,
        }
    }
    pub fn advance(mut self, answer: &str, workspace: usize) -> Step {
        self.output.push_str(answer);
        let input = std::mem::take(&mut self.rest);
        let mut rest = input.as_str();
        while let Some((text, tail)) = rest.split_once(['%', '\\']) {
            self.output.push_str(text);
            let escape = rest.as_bytes()[text.len()] == b'\\';
            let Some(option) = tail.chars().next() else {
                rest = "";
                break;
            };
            rest = &tail[option.len_utf8()..];
            if escape {
                self.output.push(match option {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    c => c,
                });
                continue;
            }
            match option {
                'W' => self.output.push_str(&format!("0x{:x}", workspace + 1)),
                // There is no X window ID for a native surface.
                'w' => self.output.push(' '),
                's' => {
                    self.selection = true;
                    self.output.push_str(selected_arg(&self.output));
                }
                'a' | 'A' => {
                    let mut title = None;
                    let mut caption = None;
                    if rest.starts_with('(') {
                        title = field(&mut rest, true);
                        if rest.starts_with(',') {
                            caption = field(&mut rest, true);
                        }
                        if rest.starts_with(',') {
                            field(&mut rest, false);
                        }
                        rest = rest.strip_prefix(')').unwrap_or(rest);
                    }
                    self.rest = rest.into();
                    return Step::Prompt {
                        title: title.unwrap_or("Program Arguments").into(),
                        caption: caption.unwrap_or("Enter command arguments:").into(),
                        next: self,
                    };
                }
                c => {
                    self.output.push('%');
                    self.output.push(c);
                }
            }
        }
        self.output.push_str(rest);
        if self.selection {
            Step::Selection(self.output)
        } else {
            Step::Ready(self.output)
        }
    }
}

// Installed helpers carry the -wayland suffix where their X11 counterparts
// need to remain available in the same prefix.
pub fn native_command(line: &str) -> String {
    let name = line.split_ascii_whitespace().next().unwrap_or("");
    let bin = match name {
        "getstyle" => "getstyle-wayland",
        "setstyle" => "setstyle-wayland",
        "wmsetbg" => "wmsetbg-wayland",
        "geticonset" | "seticons" | "wdwrite" | "wdread" => name,
        _ => return line.into(),
    };
    let Ok(exe) = std::env::current_exe() else {
        return line.into();
    };
    let sibling = exe.with_file_name(bin);
    if !sibling.is_file() {
        return line.into();
    }
    let path = sibling.to_string_lossy();
    let Ok(program) = shlex::try_quote(&path) else {
        return line.into();
    };
    format!("{program}{}", &line[name.len()..])
}

pub fn shell(command: String, selection: Option<String>) -> Vec<String> {
    let mut args = vec!["/bin/sh".into(), "-c".into(), command];
    if let Some(text) = selection {
        args.extend(["wmaker".into(), text]);
    }
    args
}

pub struct Selection {
    reader: UnixStream,
    bytes: Vec<u8>,
    start: Instant,
    command: String,
}
impl Selection {
    pub fn request(wm: &WindowMaker, command: String) -> Option<Self> {
        for mime in [
            "text/plain;charset=utf-8",
            "UTF8_STRING",
            "text/plain",
            "STRING",
        ] {
            let (reader, writer) = UnixStream::pair().ok()?;
            reader.set_nonblocking(true).ok()?;
            if request_primary_client_selection(&wm.seat, mime.into(), writer.into()).is_ok() {
                return Some(Self {
                    reader,
                    command,
                    start: Instant::now(),
                    bytes: vec![],
                });
            }
        }
        None
    }
    pub fn poll(&mut self) -> io::Result<Option<Vec<String>>> {
        if self.start.elapsed() > Duration::from_secs(10) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let mut buf = [0; 8192];
        loop {
            match self.reader.read(&mut buf) {
                Ok(0) => {
                    let text = String::from_utf8(std::mem::take(&mut self.bytes))
                        .map_err(|_| io::ErrorKind::InvalidData)?;
                    return Ok(Some(shell(std::mem::take(&mut self.command), Some(text))));
                }
                Ok(n) if self.bytes.len() + n < 128 * 1024 => {
                    self.bytes.extend_from_slice(&buf[..n])
                }
                Ok(_) => return Err(io::ErrorKind::InvalidData.into()),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expand_options_tracks_nested_dialogs_and_escaped_percent() {
        let run = Expansion::new(
            r"view %a(Title (x,y),File name) %A(Second,Option,name) \%s %W %x\n".into(),
        );
        let Step::Prompt {
            title,
            caption,
            next,
        } = run.advance("", 11)
        else {
            panic!()
        };
        assert_eq!(
            (title.as_str(), caption.as_str()),
            ("Title (x,y)", "File name")
        );
        let Step::Prompt { next, .. } = next.advance("a.pdf", 11) else {
            panic!()
        };
        let Step::Ready(command) = next.advance("b.pdf", 11) else {
            panic!()
        };
        assert_eq!(command, "view a.pdf b.pdf %s 0xc %x\n");
    }
    #[test]
    fn primary_text_is_a_single_argument_in_all_three_quoting_modes() {
        let value = "a'b\"c $(echo bad) $HOME; &";
        let Step::Selection(cmd) =
            Expansion::new(r#"printf '<%s>' %s '%s' "%s""#.replacen("%s", r"\%s", 1))
                .advance("", 0)
        else {
            panic!()
        };
        let argv = shell(cmd, Some(value.into()));
        let out = std::process::Command::new(&argv[0])
            .args(&argv[1..])
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            format!("<{value}>").repeat(3)
        );
    }
}
