//! Classic Window Maker text menus. WINGs/menuparser.c and
//! menuparser_macros.c tokenize the input before src/rootmenu.c builds
//! cascades. Produce the same arrays used by property-list menus here.
use crate::plist::Value;
use std::{
    collections::HashMap,
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};

const MAXLINE: usize = 1024;
const MAX_NESTED_MACROS: usize = 24;
const MAX_NESTED_INCLUDES: usize = 16;
const MAX_MACRO_ARG_COUNT: usize = 32;

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn space(c: char) -> bool {
    c.is_ascii_whitespace() || c == '\x0b'
}

enum Part {
    Literal(String),
    Argument(usize),
}

struct Definition {
    // None is an object-like macro, Some(0) still requires parentheses.
    arity: Option<usize>,
    parts: Vec<Part>,
}

type Macros = HashMap<String, Definition>;

struct Source<'a> {
    path: &'a Path,
    level: usize,
    input: &'a str,
    line: String,
    number: usize,
    pos: usize,
    expansions: usize,
}

impl<'a> Source<'a> {
    fn new(input: &'a str, path: &'a Path, level: usize) -> Self {
        Self {
            path,
            level,
            input,
            line: String::new(),
            number: 0,
            pos: 0,
            expansions: 0,
        }
    }

    fn read_line(&mut self) -> bool {
        let chunk = &self.input[..self.input.floor_char_boundary(MAXLINE - 1)];
        if chunk.is_empty() {
            return false;
        }
        let end = chunk.find('\n').map_or(chunk.len(), |n| n + 1);
        self.line.clear();
        self.line
            .push_str(chunk[..end].split('\0').next().unwrap_or_default());
        self.input = &self.input[end..];
        self.pos = 0;
        self.number += 1;
        self.expansions = 0;
        true
    }

    fn rest(&self) -> &str {
        &self.line[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn take_while(&mut self, test: impl Fn(char) -> bool) -> &str {
        let start = self.pos;
        while let Some(c) = self.peek().filter(|c| test(*c)) {
            self.pos += c.len_utf8();
        }
        &self.line[start..self.pos]
    }

    fn boundary(&self) -> bool {
        self.rest().starts_with("//") || self.rest().starts_with("/*") || self.rest() == "\\\n"
    }

    fn skip(&mut self) -> bool {
        loop {
            self.take_while(space);
            if self.rest().is_empty() || self.rest().starts_with("//") {
                return false;
            }
            if self.rest().starts_with("/*") {
                self.pos += 2;
                loop {
                    if let Some(end) = self.rest().find("*/") {
                        self.pos += end + 2;
                        break;
                    }
                    if !self.read_line() {
                        self.pos = self.line.len();
                        return false;
                    }
                }
            } else if self.rest() == "\\\n" {
                if !self.read_line() {
                    return false;
                }
            } else {
                return true;
            }
        }
    }

    fn define(&mut self) -> Option<(String, Definition)> {
        let mut name = self.take_while(name_char).to_owned();
        name.truncate(63);
        let mut args = Vec::new();
        let function = self.peek() == Some('(');
        if function {
            self.next();
            loop {
                self.skip();
                if self.peek() == Some(')') {
                    self.next();
                    break;
                }
                let arg = self.take_while(name_char);
                if arg.is_empty() || args.len() >= MAX_MACRO_ARG_COUNT {
                    return None;
                }
                args.push(arg.to_owned());
                self.skip();
                match self.next()? {
                    ',' => (),
                    ')' => break,
                    _ => return None,
                }
            }
        }

        // WINGs records literal spans interleaved with parameter numbers.
        // A substituted parameter always receives a trailing space.
        let mut parts = Vec::new();
        let mut literal = String::new();
        let mut size = 0;
        while self.skip() {
            if name_char(self.peek()?) {
                let word = self.take_while(name_char);
                if let Some(i) = args.iter().position(|s| s == word) {
                    size += literal.len() + 3;
                    parts.push(Part::Literal(std::mem::take(&mut literal)));
                    parts.push(Part::Argument(i));
                    literal.push(' ');
                } else {
                    literal.push_str(word);
                    if self.peek().is_some_and(space) {
                        literal.push(' ');
                    }
                }
            } else {
                while self.peek().is_some_and(|c| !name_char(c)) && !self.boundary() {
                    literal.push(self.next()?);
                }
            }
            if size + literal.len() >= MAXLINE * 4 - 5 {
                return None;
            }
        }
        parts.push(Part::Literal(literal));
        Some((
            name,
            Definition {
                arity: function.then_some(args.len()),
                parts,
            },
        ))
    }

    fn arguments(&mut self, count: usize) -> Option<Vec<String>> {
        self.skip();
        if self.peek() != Some('(') {
            return None;
        }
        self.next();
        self.skip();
        let mut args = Vec::new();
        loop {
            let mut arg = String::new();
            // As in menu_parser_read_macro_args, a nested '(' prevents
            // further separators on this line from terminating the argument.
            let mut nested = false;
            loop {
                match self.peek()? {
                    ',' | ')' if !nested => break,
                    quote @ ('"' | '\'') => {
                        arg.push(self.next()?);
                        arg.push_str(self.take_while(|c| c != quote));
                        self.next()?;
                    }
                    c if space(c) => {
                        arg.push(' ');
                        self.skip();
                    }
                    c => {
                        nested |= c == '(';
                        arg.push(self.next()?);
                    }
                }
            }
            args.push(arg);
            if self.next()? == ')' {
                return (args.len() >= count).then_some(args);
            }
            if args.len() >= count {
                return None;
            }
        }
    }

    fn expand(&mut self, name: &str, def: &Definition) {
        let args = match def.arity {
            Some(n) => match self.arguments(n) {
                Some(args) => args,
                None => return,
            },
            None => Vec::new(),
        };
        let mut value = match name {
            "__FILE__" => format!("\"{}\"", self.path.display()),
            "__LINE__" => self.number.to_string(),
            "__INCLUDE_LEVEL__" => self.level.to_string(),
            _ => String::new(),
        };
        for part in &def.parts {
            value.push_str(match part {
                Part::Literal(s) => s,
                Part::Argument(i) => &args[*i],
            });
            if value.len() >= MAXLINE {
                break;
            }
        }
        // Re-scan the replacement and the remaining input together.
        value.push_str(self.rest());
        value.truncate(value.floor_char_boundary(MAXLINE - 2));
        self.line = value;
        self.pos = 0;
    }

    fn token(&mut self, macros: &Macros) -> Option<String> {
        if !self.skip() {
            return None;
        }
        let mut token = String::new();
        let mut depth = 0;
        while let Some(c) = self.peek() {
            if space(c) || self.boundary() {
                break;
            }
            if name_char(c) {
                let name = self.take_while(name_char);
                if let Some(def) = macros.get(name) {
                    let name = name.to_owned();
                    self.expand(&name, def);
                    depth += 1;
                    self.expansions += 1;
                    // Also bound recursive replacements split across tokens.
                    if self.expansions > MAXLINE * MAX_NESTED_MACROS {
                        self.pos = self.line.len();
                        break;
                    }
                    if depth > MAX_NESTED_MACROS {
                        self.take_while(name_char);
                        break;
                    }
                } else {
                    token.push_str(name);
                }
                continue;
            }
            self.next();
            match c {
                '\\' => {
                    if let Some(escaped) = self.next() {
                        token.push(escaped);
                    }
                }
                '"' => {
                    while let Some(mut ch) = self.next() {
                        if matches!(ch, '"' | '\n') {
                            break;
                        }
                        if ch == '\\' {
                            let Some(escaped) = self.next().filter(|c| *c != '\n') else {
                                break;
                            };
                            ch = escaped;
                        }
                        token.push(ch);
                    }
                }
                '\'' => {
                    token.push(c);
                    token.push_str(self.take_while(|ch| !matches!(ch, '\'' | '\n')));
                    if self.peek() == Some('\'') {
                        token.push(self.next()?);
                    }
                }
                _ => token.push(c),
            }
        }
        Some(token)
    }
}

fn user_name(uid: libc::uid_t) -> String {
    use std::ffi::CStr;
    // Use the reentrant forms of WINGs' getlogin and getpwuid to avoid
    // sharing libc's static storage with another thread.
    unsafe extern "C" {
        fn getlogin_r(buf: *mut libc::c_char, len: usize) -> libc::c_int;
    }
    let mut buf = [0; 16384];
    let mut entry = std::mem::MaybeUninit::uninit();
    let mut result = std::ptr::null_mut();
    // SAFETY: both functions are given writable buffers of the indicated
    // lengths. We only inspect the returned C strings on success and copy
    // them while their backing storage is still live.
    unsafe {
        if getlogin_r(buf.as_mut_ptr(), buf.len()) == 0 {
            return CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned();
        }
        if libc::getpwuid_r(
            uid,
            entry.as_mut_ptr(),
            buf.as_mut_ptr(),
            buf.len(),
            &mut result,
        ) == 0
            && !result.is_null()
            && !(*result).pw_name.is_null()
        {
            return CStr::from_ptr((*result).pw_name)
                .to_string_lossy()
                .into_owned();
        }
    }
    uid.to_string()
}

fn presets(path: &Path, screen: Option<(i32, i32)>) -> Macros {
    let version = option_env!("WMAKER_VERSION").unwrap_or("0.96.0");
    let host = env::var("HOSTNAME")
        .or_else(|_| env::var("HOST"))
        .or_else(|_| {
            fs::read_to_string("/proc/sys/kernel/hostname").map(|s| s.trim_end().to_owned())
        })
        .unwrap_or_else(|_| "???".into());
    // SAFETY: getuid takes no arguments and has no failure mode.
    let uid = unsafe { libc::getuid() };
    let mut macros = Macros::new();
    let mut register = |key: &str, value: String| {
        macros.insert(
            key.into(),
            Definition {
                arity: None,
                parts: vec![Part::Literal(value)],
            },
        );
    };
    register("__BASE_FILE__", format!("\"{}\"", path.display()));
    for key in ["__FILE__", "__LINE__", "__INCLUDE_LEVEL__"] {
        register(key, String::new());
    }
    register("HOST", host);
    register("UID", uid.to_string());
    register("USER", user_name(uid));
    register("__VERSION__", version.into());
    register("WM_VERSION", format!("\"{version}\""));
    register("DISPLAY", env::var("DISPLAY").unwrap_or_default());
    // The Wayland compositor uses eight bits per RGB channel (TrueColor).
    register("VISUAL", "4".into());
    register("DEPTH", "24".into());
    if let Some((w, h)) = screen {
        register("SCR_WIDTH", w.to_string());
        register("SCR_HEIGHT", h.to_string());
    }
    macros
}

struct Parser<'a> {
    search: &'a [PathBuf],
    macros: Macros,
    menus: Vec<Vec<Value>>,
    include_bytes: u64,
}

impl Parser<'_> {
    fn include(&mut self, path: &Path, name: &Path) -> Option<String> {
        let here = path.parent().unwrap_or(Path::new(""));
        let dirs = std::iter::once(here).chain(self.search.iter().map(PathBuf::as_path));
        if self.include_bytes == 0 {
            return None;
        }
        for dir in dirs {
            let file = match (dir.strip_prefix("~"), env::var_os("HOME")) {
                (Ok(rest), Some(home)) if dir != here => PathBuf::from(home).join(rest).join(name),
                _ => dir.join(name),
            };
            if file.is_file() {
                if let Ok(f) = fs::File::open(file) {
                    let mut bytes = Vec::new();
                    let len = f
                        .take(self.include_bytes + 1)
                        .read_to_end(&mut bytes)
                        .ok()? as u64;
                    if len > self.include_bytes {
                        self.include_bytes = 0;
                        return None;
                    }
                    self.include_bytes -= len;
                    return Some(String::from_utf8_lossy(&bytes).into_owned());
                }
            }
            if name.is_absolute() {
                break;
            }
        }
        None
    }

    // A file has its own conditional stack but shares the macro table and
    // current cascade with the file which included it.
    fn file(&mut self, mut src: Source<'_>) -> Result<Option<Value>, String> {
        let mut conditions = Vec::new();
        while src.read_line() {
            if !src.skip() {
                continue;
            }
            let active = conditions.iter().all(|&flag| flag);
            if src.peek() != Some('#') {
                if active {
                    if let Some(menu) = self.entry(&mut src)? {
                        return Ok(Some(menu));
                    }
                }
                continue;
            }
            src.next();
            src.take_while(space);
            let directive = src.take_while(|c| !space(c)).to_owned();
            match directive.as_str() {
                "ifdef" | "ifndef" if conditions.len() < 32 && src.skip() => {
                    let defined = self.macros.contains_key(src.take_while(name_char));
                    conditions.push(defined == (directive == "ifdef"));
                }
                "else" => {
                    if let Some(flag) = conditions.last_mut() {
                        *flag = !*flag;
                    }
                }
                "endif" => {
                    conditions.pop();
                }
                "define" if active && src.skip() => {
                    if let Some((name, def)) = src.define() {
                        self.macros.entry(name).or_insert(def);
                    }
                }
                "include" if active && src.level <= MAX_NESTED_INCLUDES && src.skip() => {
                    let end = match src.next() {
                        Some('<') => '>',
                        Some('"') => '"',
                        _ => continue,
                    };
                    let Some((name, _)) = src.rest().split_once(end) else {
                        continue;
                    };
                    let name = Path::new(name);
                    if let Some(text) = self.include(src.path, name) {
                        let included = Source::new(&text, name, src.level + 1);
                        if let Some(menu) = self.file(included)? {
                            return Ok(Some(menu));
                        }
                    }
                }
                _ => continue,
            }
            src.skip();
        }
        Ok(None)
    }

    fn entry(&mut self, src: &mut Source<'_>) -> Result<Option<Value>, String> {
        let title = src.token(&self.macros).unwrap_or_default();
        let mut shortcut = None;
        let mut command = src.token(&self.macros);
        while command.as_deref() == Some("SHORTCUT") {
            shortcut = src.token(&self.macros);
            command = src.token(&self.macros);
        }
        let mut params: Option<String> = None;
        while let Some(token) = src.token(&self.macros) {
            if let Some(args) = &mut params {
                args.push(' ');
            }
            let args = params.get_or_insert_with(String::new);
            args.push_str(&token);
            args.truncate(args.floor_char_boundary(MAXLINE - 1));
        }
        let Some(command) = command.filter(|s| !s.is_empty()) else {
            // parseCascade destroys just the failed submenu and resumes
            // reading from its parent, unless the root itself failed.
            if self.menus.len() > 1 {
                self.menus.pop();
                return Ok(None);
            }
            return Err(format!(
                "{}:{}: missing command in menu config",
                src.path.display(),
                src.number
            ));
        };
        if command.eq_ignore_ascii_case("MENU") {
            // Keep nested values within the depth supported by plist.rs.
            if self.menus.len() >= 64 {
                return Err(format!(
                    "{}:{}: menu nested too deeply",
                    src.path.display(),
                    src.number
                ));
            }
            self.menus.push(vec![Value::String(title)]);
        } else if self.menus.is_empty() {
            return Err(format!(
                "{}:{}: invalid menu, no menu title given",
                src.path.display(),
                src.number
            ));
        } else if command.eq_ignore_ascii_case("END") {
            let menu = Value::Array(self.menus.pop().unwrap());
            if let Some(parent) = self.menus.last_mut() {
                parent.push(menu);
            } else {
                return Ok(Some(menu));
            }
        } else {
            let mut row = vec![Value::String(title)];
            if let Some(key) = shortcut {
                row.push(Value::String("SHORTCUT".into()));
                row.push(Value::String(key));
            }
            row.push(Value::String(command));
            if let Some(params) = params {
                row.push(Value::String(params));
            }
            self.menus.last_mut().unwrap().push(Value::Array(row));
        }
        Ok(None)
    }
}

fn read_menu(
    text: &str,
    path: &Path,
    search: &[PathBuf],
    size: Option<(i32, i32)>,
) -> Result<Value, String> {
    let mut parser = Parser {
        search,
        macros: presets(path, size),
        menus: Vec::new(),
        include_bytes: 1024 * 1024,
    };
    parser
        .file(Source::new(text, path, 0))?
        .ok_or_else(|| format!("{}: END declaration missing", path.display()))
}

pub fn parse(text: &str, path: &Path, search: &[PathBuf]) -> Result<Value, String> {
    read_menu(text, path, search, None)
}

pub fn parse_with_screen(
    text: &str,
    path: &Path,
    search: &[PathBuf],
    size: (i32, i32),
) -> Result<Value, String> {
    read_menu(text, path, search, Some(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(v: &Value) -> Vec<&str> {
        v.array().iter().map(|v| v.string().unwrap()).collect()
    }

    #[test]
    fn shortcuts_quotes_escapes_and_comments() {
        let menu = parse(
            r#" "My Menu" menu
                "Browser" SHORTCUT Escape SHORTCUT Shift+X EXEC "https://example.org" // comment
                "Sub" MENU
                   "Q" EXEC 'one two' "a \"quote\"" a\ b
                   "Q2" EXEC abc/*inline*/def \
                      arg /*multi
line*/ __LINE__
                "Other name" END
                "My Menu" end
                "ignored" EXEC true
            "#,
            Path::new("menu"),
            &[],
        )
        .unwrap();
        let rows = menu.array();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].string(), Some("My Menu"));
        assert_eq!(
            fields(&rows[1]),
            [
                "Browser",
                "SHORTCUT",
                "Shift+X",
                "EXEC",
                "https://example.org"
            ]
        );
        let sub = rows[2].array();
        assert_eq!(sub[0].string(), Some("Sub"));
        assert_eq!(fields(&sub[1]), ["Q", "EXEC", "'one two' a \"quote\" a b"]);
        assert_eq!(fields(&sub[2]), ["Q2", "EXEC", "abc def arg 7"]);
    }

    #[test]
    fn definitions_are_rescanned_and_keep_first_definition() {
        let menu = parse_with_screen(
            r#"#define ADD(x) EXEC x --extra
#define BROWSE firefox
#define BROWSE xterm
Root MENU
#ifndef BROWSE
#ifdef __LINE__
"skip" EXEC skip
#else
"skip" EXEC skip
#endif
#else
"URL" ADD(BROWSE) "BROWSE" 'BROWSE'
#endif
"Size" EXEC SCR_WIDTH SCR_HEIGHT __INCLUDE_LEVEL__ __FILE__
Root END"#,
            Path::new("my menu"),
            &[],
            (1920, 1080),
        )
        .unwrap();
        let rows = menu.array();
        assert_eq!(rows.len(), 3);
        assert_eq!(
            fields(&rows[1]),
            ["URL", "EXEC", "firefox --extra BROWSE 'BROWSE'"]
        );
        assert_eq!(fields(&rows[2]), ["Size", "EXEC", "1920 1080 0 my menu"]);
    }

    #[test]
    fn distributed_menu_and_macros_match_wings_rows() {
        let text =
            include_str!("../../../WindowMaker/menu.in").replace("\"wmmacros\"", "<wmmacros.in>");
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../WindowMaker");
        let menu = parse(&text, Path::new("menu"), &[dir]).unwrap();
        assert_eq!(menu.array()[0].string(), Some("Applications"));
        assert_eq!(
            fields(&menu.array()[1].array()[1]),
            ["Info Panel", "INFO_PANEL"]
        );
        let entry = menu
            .array()
            .iter()
            .flat_map(|v| v.array())
            .find(|v| v.array().first().and_then(Value::string) == Some("Search in Manual"))
            .unwrap();
        assert_eq!(fields(entry), ["Search in Manual", "SHEXEC",
            "if ( man %s > /dev/null ); then man %s | xless;else xmessage -center -title Manual Browser Sorry, but there is no manual page entry for %s ...;fi"]);
    }

    #[test]
    fn malformed_root_fails_and_invalid_submenu_is_discarded() {
        let path = Path::new("menu");
        for bad in ["Root EXEC ls", "Root MENU", "Root MENU\nBad\nRoot END"] {
            assert!(parse(bad, path, &[]).is_err());
        }
        let menu = parse("Root MENU\nBad MENU\nOops\nQuit EXIT\nRoot END", path, &[]).unwrap();
        assert_eq!(fields(&menu.array()[1]), ["Quit", "EXIT"]);
    }
}
