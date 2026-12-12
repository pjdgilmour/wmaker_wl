//! Window Maker's XDG applications menu. Discovery reads files and executable
//! metadata only. EXEC entries encode an argument vector for the Wayland shell.
use crate::plist::Value;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    env, fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const CATEGORIES: &[(&str, &str, &str)] = &[
    ("AudioVideo", "Audio & Video", "Áudio e vídeo"),
    ("Audio", "Audio", "Áudio"),
    ("Video", "Video", "Vídeo"),
    ("Development", "Development", "Desenvolvimento"),
    ("Education", "Education", "Educação"),
    ("Game", "Game", "Jogos"),
    ("Graphics", "Graphics", "Gráficos"),
    ("Network", "Network", "Rede"),
    ("Office", "Office", "Escritório"),
    ("Science", "Science", "Ciência"),
    ("Settings", "Settings", "Configurações"),
    ("System", "System", "Sistema"),
    ("Utility", "Utility", "Utilitários"),
    ("Screensaver", "Screensaver", "Proteção de tela"),
    ("TrayIcon", "Tray Icon", "Ícone da bandeja"),
    ("Applet", "Applet", "Miniaplicativo"),
    ("Shell", "Shell", "Shell"),
];

pub fn category(list: &str, portuguese: bool) -> &'static str {
    for key in list.split(';') {
        if let Some((_, en, pt)) = CATEGORIES.iter().find(|(id, _, _)| *id == key) {
            return if portuguese { pt } else { en };
        }
    }
    if portuguese {
        "Outros"
    } else {
        "Other"
    }
}

pub fn name_keys(locale: &str) -> Vec<String> {
    let (base, modifier) = locale.split_once('@').unwrap_or((locale, ""));
    let base = base.split('.').next().unwrap_or_default();
    let language = base.split('_').next().unwrap_or_default();
    let mut keys = Vec::new();
    for tag in [base, language] {
        if !modifier.is_empty() {
            keys.push(format!("Name[{tag}@{modifier}]"));
        }
        keys.push(format!("Name[{tag}]"));
        if base == language {
            break;
        }
    }
    keys.push("Name".into());
    keys
}

fn unescape(value: &str) -> String {
    let mut chars = value.chars();
    let mut result = String::new();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('s') => result.push(' '),
                Some('n') => result.push('\n'),
                Some('t') => result.push('\t'),
                Some('r') => result.push('\r'),
                Some('\\') => result.push('\\'),
                Some(other) => result.extend(['\\', other]),
                None => result.push('\\'),
            }
        } else {
            result.push(ch);
        }
    }
    result
}

fn available(program: &str) -> bool {
    let executable = |file: &Path| {
        file.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    let path = Path::new(program);
    if path.is_absolute() {
        return executable(path);
    }
    !program.contains('/')
        && env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .any(|dir| executable(&dir.join(path)))
}

fn terminal_prefix() -> Vec<String> {
    if let Some(args) = env::var("WMAKER_TERMINAL")
        .ok()
        .and_then(|s| shlex::split(&s))
        .filter(|a| a.first().is_some_and(|s| !s.is_empty()))
    {
        return args;
    }
    [
        "foot",
        "alacritty",
        "kitty",
        "ptyxis",
        "kgx",
        "gnome-terminal",
        "xterm",
    ]
    .into_iter()
    .find(|p| available(p))
    .map(|p| vec![p.into()])
    .unwrap_or_default()
}

// Expand fields after splitting. Values from Name, Icon and the file path
// stay single arguments even when they contain whitespace or shell syntax.
fn command(words: &[String], name: &str, icon: &str, file: &Path) -> Option<Vec<String>> {
    if words.first()?.is_empty() || words[0].contains('%') {
        return None;
    }
    let mut args = vec![words[0].clone()];
    for word in &words[1..] {
        if word == "%i" {
            if !icon.is_empty() {
                args.extend(["--icon".into(), icon.into()]);
            }
            continue;
        }
        let mut arg = String::new();
        let mut chars = word.chars();
        while let Some(ch) = chars.next() {
            if ch != '%' {
                arg.push(ch);
                continue;
            }
            match chars.next()? {
                '%' => arg.push('%'),
                'c' => arg.push_str(name),
                'k' => arg.push_str(file.to_str()?),
                // No files are supplied by a launch from the root menu.
                'f' | 'F' | 'u' | 'U' | 'd' | 'D' | 'n' | 'N' | 'v' | 'm' => (),
                _ => return None,
            }
        }
        if !arg.is_empty() || word.is_empty() {
            args.push(arg);
        }
    }
    Some(args)
}

struct Entry {
    category: &'static str,
    name: String,
    command: String,
}

fn parse(
    text: &str,
    file: &Path,
    names: &[String],
    pt: bool,
    terminal: &[String],
) -> Option<Entry> {
    if text.contains('\0') {
        return None;
    }
    let fields: HashMap<_, _> = text
        .lines()
        .map(str::trim)
        .skip_while(|s| *s != "[Desktop Entry]")
        .skip(1)
        .take_while(|s| !s.starts_with('['))
        .filter(|s| !s.starts_with('#'))
        .filter_map(|s| s.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .collect();
    let get = |key: &str| fields.get(key).copied().unwrap_or_default();
    let flag = |key| get(key).eq_ignore_ascii_case("true") || get(key) == "1";
    let includes_wmaker = |key| {
        get(key)
            .split(';')
            .any(|s| s.eq_ignore_ascii_case("WindowMaker") || s.eq_ignore_ascii_case("WMaker"))
    };
    if get("Type") != "Application"
        || flag("NoDisplay")
        || flag("Hidden")
        || (!get("OnlyShowIn").is_empty() && !includes_wmaker("OnlyShowIn"))
        || includes_wmaker("NotShowIn")
    {
        return None;
    }
    let check = unescape(get("TryExec"));
    if !check.is_empty() && !available(&check) {
        return None;
    }
    let words = if get("Exec").is_empty() {
        vec![check]
    } else {
        shlex::split(&unescape(get("Exec")))?
    };
    let name = names
        .iter()
        .map(|k| get(k))
        .find(|s| !s.is_empty())
        .map(unescape)
        .or_else(|| words.first().cloned())?;
    let mut args = command(&words, &name, &unescape(get("Icon")), file)?;
    if flag("Terminal") {
        let program = Path::new(terminal.first()?).file_name()?.to_str()?;
        let mut prefix = terminal.to_vec();
        if !matches!(prefix.last()?.as_str(), "--" | "-e") {
            match program {
                "ptyxis" | "kgx" | "gnome-terminal" => prefix.push("--".into()),
                "kitty" => (),
                _ => prefix.push("-e".into()),
            }
        }
        args.splice(0..0, prefix);
    }
    let cwd = unescape(get("Path"));
    if Path::new(&cwd).is_absolute() {
        args.splice(0..0, ["env".into(), format!("--chdir={cwd}"), "--".into()]);
    }
    Some(Entry {
        category: category(get("Categories"), pt),
        name,
        command: shlex::try_join(args.iter().map(String::as_str)).ok()?,
    })
}

fn search_dirs() -> Vec<PathBuf> {
    let home = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")));
    let dirs = env::var_os("XDG_DATA_DIRS")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    home.into_iter()
        .chain(env::split_paths(&dirs))
        .filter(|p| p.is_absolute())
        .map(|p| p.join("applications"))
        .collect()
}

fn desktop_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    if root.is_file() {
        return Ok(vec![root.to_owned()]);
    }
    let mut files = Vec::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if dir == root => return Err(error),
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|ty| ty.is_dir()) {
                dirs.push(path);
            } else if path.extension().is_some_and(|s| s == "desktop") && path.is_file() {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Explicit paths are processed in order. With no paths, scan the XDG data
/// directories and tolerate missing search roots.
pub fn generate(
    paths: &[PathBuf],
    locale: Option<&str>,
    terminal: Option<&[String]>,
) -> io::Result<Value> {
    discover(paths, locale, terminal).map(|c| c.menu)
}

#[derive(Default)]
pub struct Catalog {
    pub menu: Value,
    pub programs: BTreeMap<String, Vec<String>>,
}

fn discover(
    paths: &[PathBuf],
    locale: Option<&str>,
    terminal: Option<&[String]>,
) -> io::Result<Catalog> {
    let mut programs = BTreeMap::new();
    let language = locale
        .map(str::to_owned)
        .or_else(crate::messages_locale)
        .unwrap_or_default();
    let names = name_keys(&language);
    let pt = language.split(['_', '.', '@']).next() == Some("pt");
    let terminal = terminal.map(<[_]>::to_vec).unwrap_or_else(terminal_prefix);
    let mut seen = HashSet::new();
    let mut groups = BTreeMap::<_, Vec<Entry>>::new();
    let defaults = paths.is_empty();
    let roots = if defaults {
        search_dirs()
    } else {
        paths.to_owned()
    };
    for root in roots {
        let files = match desktop_files(&root) {
            Ok(files) => files,
            Err(_) if defaults => continue,
            Err(e) => return Err(io::Error::new(e.kind(), format!("{}: {e}", root.display()))),
        };
        for path in files {
            // A user's Hidden=true entry must also mask its system counterpart.
            let id = path
                .strip_prefix(&root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('/', "-");
            if path != root && !seen.insert(id.clone()) {
                continue;
            }
            let text = match fs::read_to_string(&path) {
                Ok(text) => text,
                Err(e) if path == root => return Err(e),
                Err(_) => continue,
            };
            let file = std::path::absolute(&path).unwrap_or(path);
            if let Some(entry) = parse(&text, &file, &names, pt, &terminal) {
                if let Some(argv) = shlex::split(&entry.command).filter(|v| !v.is_empty()) {
                    programs.insert(id, argv);
                }
                groups.entry(entry.category).or_default().push(entry);
            }
        }
    }
    let title = if pt { "Aplicativos" } else { "Applications" };
    let mut menu = vec![Value::String(title.into())];
    for (group, mut entries) in groups {
        entries.sort_by_cached_key(|e| e.name.to_lowercase());
        let mut submenu = vec![Value::String(group.into())];
        submenu.extend(entries.into_iter().map(|e| {
            Value::Array(vec![
                Value::String(e.name),
                Value::String("EXEC".into()),
                Value::String(e.command),
            ])
        }));
        menu.push(Value::Array(submenu));
    }
    Ok(Catalog {
        menu: Value::Array(menu),
        programs,
    })
}

/// Discover applications for the compositor's root menu.
pub fn applications() -> Catalog {
    discover(&[], None, None).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{defaults::description, plist::parse_exact};

    fn fixture(fields: &str) -> Option<Entry> {
        parse(
            &format!("[Desktop Entry]\nType=Application\n{fields}"),
            Path::new("/test path/App.desktop"),
            &name_keys("pt_BR.UTF-8@latin"),
            true,
            &["foot".into()],
        )
    }

    #[test]
    fn locale_priority_and_first_known_category() {
        let entry = fixture(
            "Name[pt@latin]=Lang\nName[pt_BR]=País\nName[pt]=Brasil\nName=Fallback\n\
            Categories=GTK;Development;Utility;\nExec=app\n[Desktop Action Open]\nName=Action",
        )
        .unwrap();
        assert_eq!(entry.name, "País");
        assert_eq!(entry.category, "Desenvolvimento");
        assert_eq!(
            fixture("Name[pt_BR@latin]=A\\sB\nName=Default\nExec=app")
                .unwrap()
                .name,
            "A B"
        );
        assert_eq!(fixture("Exec=app").unwrap().name, "app");
        assert_eq!(category("Unknown;", false), "Other");
    }

    #[test]
    fn fields_do_not_inject_arguments_or_expand_shell_syntax() {
        let entry = fixture(
            "Name=Local $(echo ignored)\nIcon=my icon\n\
            Exec=app \"two words\" %c %k %i %U %f %%\nTerminal=true",
        )
        .unwrap();
        assert_eq!(
            shlex::split(&entry.command).unwrap(),
            [
                "foot",
                "-e",
                "app",
                "two words",
                "Local $(echo ignored)",
                "/test path/App.desktop",
                "--icon",
                "my icon",
                "%",
            ]
        );
        assert!(fixture("Exec=app %x").is_none());
        assert!(fixture("Exec=app \"open").is_none());
        assert!(fixture("Exec=%c untrusted").is_none());
    }

    #[test]
    fn desktop_visibility_and_tryexec() {
        for field in [
            "Type=Link",
            "Hidden=true",
            "NoDisplay=true",
            "OnlyShowIn=GNOME;",
            "NotShowIn=KDE;WindowMaker;",
            "TryExec=/dev/null",
        ] {
            assert!(fixture(&format!("Exec=app\n{field}")).is_none(), "{field}");
        }
        let entry = fixture("OnlyShowIn=WMaker;\nTryExec=/bin/sh\nExec=app --open %F").unwrap();
        assert_eq!(entry.command, "app --open");
        assert!(fixture("Name=No Exec").is_none());
    }

    #[test]
    fn recursive_scan_masks_system_ids_and_roundtrips_plist() {
        let dir = env::temp_dir().join(format!("wmmenugen-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let user = dir.join("user");
        let system = dir.join("system");
        fs::create_dir(&user).unwrap();
        fs::create_dir_all(system.join("sub")).unwrap();
        std::os::unix::fs::symlink(&system, system.join("loop")).unwrap();
        fs::write(user.join("sub-app.desktop"), "[Desktop Entry]\nHidden=true").unwrap();
        for (file, name) in [
            ("sub/app.desktop", "Masked"),
            ("abc.txt", "Ignored"),
            ("a.desktop", "banana"),
            ("b.desktop", "Açúcar"),
        ] {
            fs::write(
                system.join(file),
                format!(
                "[Desktop Entry]\nType=Application\nExec=app %U\nName={name}\nCategories=Utility;"
            ),
            )
            .unwrap();
        }
        let generated = generate(&[user, system], Some("pt_BR"), Some(&[])).unwrap();
        fs::remove_dir_all(dir).unwrap();
        let menu = parse_exact(description(&generated).as_bytes()).unwrap();
        assert_eq!(menu.array()[0].string(), Some("Aplicativos"));
        let category = menu.array()[1].array();
        assert_eq!(category.len(), 3);
        assert_eq!(category[0].string(), Some("Utilitários"));
        assert_eq!(category[1].array()[0].string(), Some("Açúcar"));
        assert_eq!(category[2].array()[0].string(), Some("banana"));
        assert_eq!(category[2].array()[1].string(), Some("EXEC"));
        assert_eq!(category[2].array()[2].string(), Some("app"));
    }
}
