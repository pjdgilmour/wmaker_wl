//! src/rootmenu.c: constructMenu, constructPLMenuFromPipe and readMenuDirectory.
//! A menu generator may itself be a Wayland client. Never wait for it on the
//! compositor thread, or it cannot finish connecting to the display.
use crate::plist::{self, Value};
use smithay::reexports::calloop::LoopSignal;
use std::{
    ffi::{CString, OsStr, OsString},
    fs,
    io::{self, Read},
    os::unix::{ffi::OsStrExt, fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Pipe {
        command: String,
        plist: bool,
        refresh: bool,
    },
    Files {
        paths: Vec<String>,
        command: Option<String>,
        noext: bool,
    },
}

#[derive(Clone, Debug)]
pub enum Contents {
    Definition(Value),
    Directory(Vec<(String, Entry)>),
}
#[derive(Clone, Debug)]
pub enum Entry {
    Folder(Source),
    Command(Vec<String>),
}

// next_token only treats a double quote at the beginning of a word as
// special. Everything after WITH belongs to the shell command.
fn separate(mut line: &str) -> Option<(Vec<&str>, Option<&str>)> {
    let mut args = vec![];
    loop {
        line = line.trim_start_matches([' ', '\t']);
        if line.is_empty() {
            return Some((args, None));
        }
        let token;
        if let Some(rest) = line.strip_prefix('"') {
            (token, line) = rest.split_once('"')?;
        } else {
            let mut chars = line.char_indices();
            let mut end = line.len();
            while let Some((i, c)) = chars.next() {
                match c {
                    '\\' => {
                        chars.next();
                    }
                    ' ' | '\t' => {
                        end = i;
                        break;
                    }
                    _ => {}
                }
            }
            (token, line) = line.split_at(end);
        }
        if token == "WITH" {
            let tail = line.trim_start_matches([' ', '\t']);
            return Some((args, (!tail.is_empty()).then_some(tail)));
        }
        args.push(token);
    }
}

fn expand(name: &str) -> String {
    for (prefix, root) in [
        ("#usergnusteppath#", plist::user_root()),
        (
            "#wmdatadir#",
            std::env::current_exe()
                .ok()
                .and_then(|e| Some(e.parent()?.parent()?.join("share/WindowMaker"))),
        ),
        ("~", std::env::var_os("HOME").map(PathBuf::from)),
    ] {
        if let (Some(rest), Some(dir)) = (name.strip_prefix(prefix), root) {
            if rest.is_empty() || rest.starts_with('/') {
                return format!("{}{rest}", dir.display());
            }
        }
    }
    let mut result = String::new();
    let mut rest = name;
    while let Some((prefix, tail)) = rest.split_once('$') {
        result.push_str(prefix);
        let (key, remainder) =
            if let Some((key, r)) = tail.strip_prefix('(').and_then(|t| t.split_once(')')) {
                (key, r)
            } else {
                tail.split_at(
                    tail.find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                        .unwrap_or(tail.len()),
                )
            };
        if let Ok(value) = std::env::var(key) {
            result.push_str(&value)
        } else {
            result.push('$');
            result.push_str(&tail[..tail.len() - remainder.len()]);
        }
        rest = remainder;
    }
    result.push_str(rest);
    result
}
fn accessible(path: &Path, mode: i32) -> bool {
    let Ok(name) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: name is a NUL-terminated pathname valid for the call.
    unsafe { libc::access(name.as_ptr(), mode) == 0 }
}

impl Source {
    pub fn parse(spec: &str, plist: bool) -> Option<Self> {
        let (args, command) = separate(spec)?;
        let first = *args.first()?;
        if first.starts_with('|') {
            let refresh = first.starts_with("||");
            let command = args.join(" ")[1 + usize::from(refresh)..]
                .trim_start()
                .to_owned();
            return (!command.is_empty()).then_some(Self::Pipe {
                command,
                plist,
                refresh,
            });
        }
        if plist || first.is_empty() {
            return None;
        }
        let noext = args.contains(&"-noext");
        let paths: Vec<_> = args
            .into_iter()
            .filter(|a| *a != "-noext")
            .map(expand)
            .collect();
        (!paths.is_empty()).then_some(Self::Files {
            paths,
            noext,
            command: command.map(String::from),
        })
    }
    pub fn cache(&self) -> bool {
        matches!(self, Self::Pipe { refresh: false, .. })
    }
    fn load(&self, socket: &OsStr, size: (i32, i32), cancel: &AtomicBool) -> Option<Contents> {
        let search = plist::menu_search();
        match self {
            Self::Pipe {
                command,
                plist: is_plist,
                ..
            } => {
                let text = pipe(command, socket, cancel).ok()?;
                let value = if *is_plist {
                    plist::parse(&text)?
                } else {
                    wmaker_wayland::menu_parser::parse_with_screen(
                        &text,
                        Path::new(command),
                        &search,
                        size,
                    )
                    .ok()?
                };
                value.array().first()?.string()?;
                Some(Contents::Definition(value))
            }
            Self::Files {
                paths,
                command,
                noext,
            } => {
                let paths: Vec<_> = paths
                    .iter()
                    .map(|p| plist::menu_path(p, &search).unwrap_or_else(|| p.into()))
                    .collect();
                let first = paths.iter().find(|p| p.exists())?;
                if first.is_dir() {
                    return directory(&paths, *noext, command.as_deref());
                }
                if !first.is_file() {
                    return None;
                }
                let mut text = String::new();
                fs::File::open(first)
                    .ok()?
                    .take(LIMIT + 1)
                    .read_to_string(&mut text)
                    .ok()?;
                if text.len() as u64 > LIMIT {
                    return None;
                }
                let value = plist::parse(&text).or_else(|| {
                    wmaker_wayland::menu_parser::parse_with_screen(&text, first, &search, size).ok()
                })?;
                value.array().first()?.string()?;
                Some(Contents::Definition(value))
            }
        }
    }
}

fn directory(paths: &[PathBuf], noext: bool, command: Option<&str>) -> Option<Contents> {
    let mut entries = vec![];
    for dir in paths {
        let Ok(files) = fs::read_dir(dir) else {
            continue;
        };
        for file in files.flatten() {
            let Ok(name) = file.file_name().into_string() else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let path = file.path();
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let package = meta.is_dir() && name.len() > 7 && name.ends_with(".themed");
            let action = if meta.is_dir() && !package {
                if !accessible(&path, libc::X_OK) {
                    continue;
                }
                Entry::Folder(Source::Files {
                    paths: vec![path.to_string_lossy().into_owned()],
                    noext,
                    command: command.map(String::from),
                })
            } else if meta.is_file() || package {
                let Some(path_str) = path.to_str() else {
                    continue;
                };
                // A file name is data even when it contains shell punctuation.
                let argv = if let Some(cmd) = command {
                    if !accessible(&path, libc::R_OK) {
                        continue;
                    }
                    let cmd = crate::menu_command::native_command(cmd);
                    vec![
                        "/bin/sh".into(),
                        "-c".into(),
                        format!("{cmd} \"$1\""),
                        "wmaker".into(),
                        path_str.into(),
                    ]
                } else {
                    if meta.permissions().mode() & 0o111 == 0 || !accessible(&path, libc::X_OK) {
                        continue;
                    }
                    vec![path_str.into()]
                };
                Entry::Command(argv)
            } else {
                continue;
            };
            entries.push((name, action));
        }
    }
    if entries.is_empty() {
        return None;
    }
    // strcmp before removing extensions, with subdirectories first.
    entries.sort_by(|(a, x), (b, y)| {
        matches!(x, Entry::Command(_))
            .cmp(&matches!(y, Entry::Command(_)))
            .then(a.cmp(b))
    });
    if noext {
        for (name, action) in &mut entries {
            if let (Entry::Command(_), Some(dot)) = (action, name.rfind('.')) {
                name.truncate(dot)
            }
        }
    }
    Some(Contents::Directory(entries))
}

const LIMIT: u64 = 8 * 1024 * 1024;
fn pipe(command: &str, socket: &OsStr, cancel: &AtomicBool) -> io::Result<String> {
    let mut child = Command::new("/bin/sh")
        .args(["-c", command])
        .env("WAYLAND_DISPLAY", socket)
        .env_remove("WAYLAND_SOCKET")
        .env_remove("DISPLAY")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut stdout = child.stdout.take().unwrap();
    let result = (|| {
        use std::os::fd::AsRawFd;
        let mut poll = libc::pollfd {
            fd: stdout.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let mut output = vec![];
        let mut buf = [0; 8192];
        while !cancel.load(Ordering::Relaxed) {
            // SAFETY: stdout owns this fd and poll points to one pollfd.
            match unsafe { libc::poll(&mut poll, 1, 100) } {
                -1 => {
                    let e = io::Error::last_os_error();
                    if e.kind() == io::ErrorKind::Interrupted {
                        continue;
                    }
                    return Err(e);
                }
                0 => continue,
                _ => {}
            }
            let n = stdout.read(&mut buf)?;
            if n == 0 {
                while !cancel.load(Ordering::Relaxed) {
                    if child.try_wait()?.is_some() {
                        return String::from_utf8(output)
                            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e));
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                break;
            }
            if (output.len() + n) as u64 > LIMIT {
                return Err(io::ErrorKind::InvalidData.into());
            }
            output.extend_from_slice(&buf[..n]);
        }
        Err(io::ErrorKind::Interrupted.into())
    })();
    if result.is_err() && child.try_wait()?.is_none() {
        // SAFETY: the unreaped child is the leader of its own process group.
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGKILL);
        }
        child.wait()?;
    }
    result
}

pub struct Pending {
    pub result: mpsc::Receiver<Option<Contents>>,
    cancel: Arc<AtomicBool>,
}
impl Pending {
    pub fn start(
        source: Source,
        socket: OsString,
        size: (i32, i32),
        signal: LoopSignal,
    ) -> io::Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let cancelled = cancel.clone();
        let (tx, result) = mpsc::channel();
        std::thread::Builder::new().spawn(move || {
            let value = source.load(&socket, size, &cancelled);
            if tx.send(value).is_ok() {
                signal.wakeup()
            }
        })?;
        Ok(Self { result, cancel })
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(name: &str, test: impl FnOnce(&Path)) {
        let dir =
            std::env::temp_dir().join(format!("wmaker-open-menu-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        test(&dir);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn directory_order_and_file_package_match_rootmenu() {
        fixture("dirs", |dir| {
            let other = dir.join("other path");
            let first = dir.join("files");
            fs::create_dir(&first).unwrap();
            fs::create_dir(&other).unwrap();
            fs::create_dir(first.join("z.folder")).unwrap();
            fs::create_dir(other.join("Blue.themed")).unwrap();
            for name in [".hidden", "a.b.style", "C.style", "q %'$().txt"] {
                fs::write(first.join(name), "").unwrap();
            }
            let args = format!(
                "-noext {} \"{}\" WITH cat -n",
                first.display(),
                other.display()
            );
            let source = Source::parse(&args, false).unwrap();
            let Some(Contents::Directory(entries)) =
                source.load(OsStr::new(""), (1, 1), &AtomicBool::new(false))
            else {
                panic!()
            };
            assert_eq!(
                entries.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>(),
                ["z.folder", "Blue", "C", "a.b", "q %'$()"]
            );
            assert!(
                matches!(&entries[0].1,Entry::Folder(Source::Files{noext:true,command:Some(cmd),..}) if cmd=="cat -n")
            );
            let Entry::Command(args) = &entries[4].1 else {
                panic!()
            };
            assert_eq!(args[2], "cat -n \"$1\"");
            assert_eq!(Path::new(&args[4]), first.join("q %'$().txt"));
            fs::set_permissions(first.join("C.style"), fs::Permissions::from_mode(0o700)).unwrap();
            let Contents::Directory(exec) = directory(&[first], false, None).unwrap() else {
                panic!()
            };
            assert_eq!(exec.len(), 2);
            assert_eq!(exec[1].0, "C.style");
        })
    }

    #[test]
    fn submenu_reads_updated_text_and_plist_at_activation() {
        fixture("files", |dir| {
            let file = dir.join("menu");
            fs::write(
                &file,
                "Tools MENU\nScreen EXEC echo SCR_WIDTH SCR_HEIGHT\nTools END\n",
            )
            .unwrap();
            let source = Source::parse(file.to_str().unwrap(), false).unwrap();
            let load = || {
                let Some(Contents::Definition(value)) =
                    source.load(OsStr::new(""), (800, 600), &AtomicBool::new(false))
                else {
                    panic!()
                };
                value
            };
            assert_eq!(load().array()[1].array()[2].string(), Some("echo 800 600"));
            fs::write(file, "(New,(Save,SAVE_SESSION))").unwrap();
            assert_eq!(load().array()[0].string(), Some("New"));
        });
    }

    #[test]
    fn pipe_menu_lifetime_and_invalid_specifications() {
        assert!(Source::parse("|foo", true).unwrap().cache());
        assert!(!Source::parse("||foo", false).unwrap().cache());
        assert_eq!(
            separate(r#"| echo "hello world" WITH test -x"#),
            Some((vec!["|", "echo", "hello world"], Some("test -x")))
        );
        assert!(Source::parse("file", true).is_none());
        for bad in ["", "||", "|", "-noext", "\"incomplete"] {
            assert!(Source::parse(bad, false).is_none());
        }
    }
}
