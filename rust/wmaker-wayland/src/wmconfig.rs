//! Legacy wmconfig descriptors (util/wmmenugen_parse_wmconfig.c).
//! Native commands are quoted argv lists. Parsing never executes a command.
#[path = "wmconfig_compat.rs"]
pub mod compat;
use std::{
    collections::BTreeMap,
    env, fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use wmaker_wayland::plist::Value;

fn in_path(program: &str) -> bool {
    if Path::new(program).is_absolute() {
        // wmconfig gives an explicit absolute path precedence over PATH.
        return true;
    }
    !program.is_empty()
        && !program.contains('/')
        && env::var_os("PATH").is_some_and(|paths| {
            env::split_paths(&paths).any(|dir| {
                dir.join(program)
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
        })
}

fn terminal_prefix() -> Vec<String> {
    for key in ["WMMENU_TERMINAL", "WMAKER_TERMINAL"] {
        if let Some(args) = env::var(key)
            .ok()
            .and_then(|s| shlex::split(&s))
            .filter(|args| args.first().is_some_and(|s| !s.is_empty()))
        {
            return args;
        }
    }
    [
        "foot",
        "alacritty",
        "kitty",
        "ptyxis",
        "kgx",
        "gnome-terminal",
        "x-terminal-emulator",
        "xterm",
    ]
    .into_iter()
    .find(|s| in_path(s))
    .map(|s| vec![s.to_owned()])
    .unwrap_or_default()
}

#[derive(Clone, Copy)]
enum Output<'a> {
    Wayland(&'a [String]),
    Classic(&'a str),
}

#[derive(Default)]
struct Record<'a> {
    name: Option<&'a str>,
    exec: &'a str,
    group: &'a str,
    restart: Option<&'a str>,
    terminal: bool,
}

impl Record<'_> {
    fn entry(&self, output: Output<'_>) -> Option<(String, Value)> {
        let text = self
            .exec
            .trim_end_matches(|c: char| c.is_whitespace() || c == '&');
        let terminal = self.terminal && self.restart.is_none();
        let (program, action, command) = match output {
            Output::Classic(emulator) => {
                // Legacy fileInPath tests slashes before splitting the first word.
                if !self.exec.starts_with('/')
                    && (self.exec.contains('/') || !in_path(self.exec.split([' ', '\t']).next()?))
                {
                    return None;
                }
                (
                    text.split(' ').next()?.to_owned(),
                    "SHEXEC",
                    compat::command(text, terminal, emulator),
                )
            }
            Output::Wayland(emulator) => {
                let mut args = shlex::split(text)?;
                let program = args.first()?.clone();
                if !in_path(&program) {
                    return None;
                }
                if terminal {
                    let exe = Path::new(emulator.first()?).file_name()?.to_str()?;
                    let mut prefix = emulator.to_vec();
                    if !matches!(prefix.last()?.as_str(), "-e" | "--") {
                        match exe {
                            "ptyxis" | "kgx" | "gnome-terminal" => prefix.push("--".into()),
                            "kitty" => (),
                            _ => prefix.push("-e".into()),
                        }
                    }
                    args.splice(0..0, prefix);
                }
                (
                    program,
                    "EXEC",
                    shlex::try_join(args.iter().map(String::as_str)).ok()?,
                )
            }
        };
        let name = self.name.map(str::to_owned).unwrap_or(program);
        let fields = match self.restart {
            Some("restart") => vec!["Restart Window Maker".into(), "RESTART".into()],
            Some("quit") => vec!["Exit Window Maker".into(), "EXIT".into()],
            Some(_) => vec![format!("Restart {name}"), "RESTART".into(), command],
            None => vec![name.clone(), action.into(), command],
        };
        Some((
            name,
            Value::Array(fields.into_iter().map(Value::String).collect()),
        ))
    }
}

#[derive(Default)]
struct Menu {
    groups: BTreeMap<String, Menu>,
    items: Vec<(String, Value)>,
}

impl Menu {
    fn insert(&mut self, record: Record<'_>, output: Output<'_>) {
        let Some(entry) = record.entry(output) else {
            return;
        };
        let mut groups = record.group.split('/').filter(|s| !s.is_empty()).peekable();
        if groups.peek() == Some(&"Applications") {
            groups.next();
        }
        // Leave space for the entry and its fields within the plist depth limit.
        if groups.clone().count() > 60 {
            return;
        }
        let mut menu = self;
        for group in groups {
            menu = menu.groups.entry(group.into()).or_default();
        }
        menu.items.push(entry);
    }

    fn parse(&mut self, text: &str, output: Output<'_>) {
        let mut previous = "";
        let mut record = Record::default();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') || line.contains('\0') {
                continue;
            }
            let Some((label, fields)) = line.split_once(char::is_whitespace) else {
                continue;
            };
            if label != previous {
                self.insert(std::mem::take(&mut record), output);
                previous = label;
            }
            let Some((key, rest)) = fields.trim_start().split_once(char::is_whitespace) else {
                continue;
            };
            let Some((_, value)) = rest.split_once('"') else {
                continue;
            };
            let Some((value, _)) = value.split_once('"') else {
                continue;
            };
            match key {
                "name" => record.name = Some(value),
                "exec" => record.exec = value,
                "group" => record.group = value,
                "restart" => record.restart = Some(value),
                "terminal" => record.terminal = true,
                _ => (),
            }
        }
        self.insert(record, output);
    }

    fn read(root: &Path, mut parse: impl FnMut(&str)) -> io::Result<()> {
        let mut stack = vec![root.to_owned()];
        while let Some(path) = stack.pop() {
            if path.is_dir() {
                let mut children = Vec::new();
                for entry in fs::read_dir(path)? {
                    let entry = entry?;
                    let ty = entry.file_type()?;
                    if ty.is_file() || ty.is_dir() {
                        children.push(entry.path());
                    }
                }
                children.sort();
                stack.extend(children.into_iter().rev());
            } else if path.is_file() {
                let bytes = fs::read(&path)?;
                if let Ok(text) = std::str::from_utf8(&bytes) {
                    parse(text);
                }
            } else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "expected a file or directory",
                ));
            }
        }
        Ok(())
    }

    fn finish(mut self, title: String) -> Value {
        let mut menu = vec![Value::String(title)];
        let mut groups: Vec<_> = self.groups.into_iter().collect();
        groups.sort_by_cached_key(|(name, _)| name.to_lowercase());
        menu.extend(groups.into_iter().map(|(name, group)| group.finish(name)));
        self.items
            .sort_by_cached_key(|(name, _)| name.to_lowercase());
        menu.extend(self.items.into_iter().map(|(_, value)| value));
        Value::Array(menu)
    }
}

/// The XDG catalog has a single level of categories. Import its items into
/// the same tree so repeated -parser options can share a category.
pub fn generate(
    paths: &[PathBuf],
    xdg: Option<Value>,
    locale: Option<&str>,
    terminal: Option<&[String]>,
) -> io::Result<Value> {
    let pt = locale.map_or_else(wmaker_wayland::portuguese, |s| {
        s.split(['_', '.', '@']).next() == Some("pt")
    });
    let title = if pt { "Aplicativos" } else { "Applications" };
    let mut menu = Menu::default();
    if let Some(Value::Array(root)) = xdg {
        for category in root.into_iter().skip(1) {
            let Value::Array(values) = category else {
                continue;
            };
            let mut values = values.into_iter();
            let Some(Value::String(label)) = values.next() else {
                continue;
            };
            let group = menu.groups.entry(label).or_default();
            for item in values {
                if let Some(name) = item.array().first().and_then(Value::string) {
                    group.items.push((name.into(), item));
                }
            }
        }
    }
    let terminal = terminal.map(<[_]>::to_vec).unwrap_or_else(terminal_prefix);
    for path in paths {
        Menu::read(path, |text| menu.parse(text, Output::Wayland(&terminal)))
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
    }
    Ok(menu.finish(title.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wmaker_wayland::{catalog, defaults::description, plist::parse_exact};

    fn parse(text: &str) -> Value {
        let mut menu = Menu::default();
        menu.parse(text, Output::Wayland(&["foot".into()]));
        let output = description(&menu.finish("Applications".into()));
        parse_exact(output.as_bytes()).unwrap()
    }

    #[test]
    fn nested_groups_sort_before_leaves_and_incomplete_labels_do_not_leak() {
        let menu = parse(
            r#"
          # An invalid descriptor should not supply fields to the next one.
          bad name "Bad"
          bad exec "./missing"
          bad group "Network"
          one exec "/bin/true  & "
          two name "Zulu"
          two group "Applications/Utility"
          two exec "/bin/true"
          three name "Alpha"
          three group "Utility"
          three exec "/bin/false"
          four group "Utility/Tools"
          four exec "/bin/echo hi &"
          five name "Missing exec"
        "#,
        );
        let root = menu.array();
        assert_eq!(root.len(), 3);
        assert_eq!(root[2].array()[0].string(), Some("/bin/true"));
        let group = root[1].array();
        assert_eq!(group[0].string(), Some("Utility"));
        assert_eq!(group[1].array()[0].string(), Some("Tools"));
        assert_eq!(
            group[1].array()[1].array()[2].string(),
            Some("/bin/echo hi")
        );
        assert_eq!(group[2].array()[0].string(), Some("Alpha"));
        assert_eq!(group[3].array()[0].string(), Some("Zulu"));
    }

    #[test]
    fn terminal_keeps_arguments_separate_and_quoted() {
        let menu = parse(
            r#"
          x exec "/bin/echo 'a b' ';' '$HOME' &"
          x terminal "1"
        "#,
        );
        let item = menu.array()[1].array();
        assert_eq!(item[1].string(), Some("EXEC"));
        assert_eq!(
            shlex::split(item[2].string().unwrap()).unwrap(),
            ["foot", "-e", "/bin/echo", "a b", ";", "$HOME"]
        );
    }

    #[test]
    fn restart_and_quit_stay_special_actions() {
        let menu = parse(
            r#"
          a name "A"
          a exec "/bin/true"
          a restart "restart"
          b name "B"
          b exec "/bin/true"
          b restart "quit"
          c name "C"
          c exec "/bin/false"
          c restart "other"
        "#,
        );
        let root = menu.array();
        assert_eq!(root[1].array()[1].string(), Some("RESTART"));
        assert_eq!(root[1].array().len(), 2);
        assert_eq!(root[2].array()[1].string(), Some("EXIT"));
        assert_eq!(root[3].array()[0].string(), Some("Restart C"));
        assert_eq!(root[3].array()[2].string(), Some("/bin/false"));
    }

    #[test]
    fn recursive_directory_merges_xdg_categories_without_following_loops() {
        let root = env::temp_dir().join(format!("wmconfig-test-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let legacy = root.join("wmconfig");
        fs::create_dir_all(legacy.join("nested")).unwrap();
        std::os::unix::fs::symlink(&legacy, legacy.join("loop")).unwrap();
        fs::write(
            legacy.join("nested/app"),
            "x name \"WM\"\nx exec \"/bin/true\"\nx group \"Utility\"",
        )
        .unwrap();
        let desktop = root.join("a.desktop");
        fs::write(
            &desktop,
            "[Desktop Entry]\nType=Application\nName=XDG\nExec=/bin/false\nCategories=Utility;",
        )
        .unwrap();
        let xdg = catalog::generate(&[desktop], Some("C"), Some(&[])).unwrap();
        let menu = generate(&[legacy], Some(xdg), Some("C"), Some(&[])).unwrap();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(menu.array().len(), 2);
        let category = menu.array()[1].array();
        assert_eq!(category[1].array()[0].string(), Some("WM"));
        assert_eq!(category[2].array()[0].string(), Some("XDG"));
    }
}
