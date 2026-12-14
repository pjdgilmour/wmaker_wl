//! Read GNUstep's text property lists without a helper process.
use std::{
    collections::BTreeMap,
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default)]
pub enum Value {
    #[default]
    Empty,
    String(String),
    ByteString(Vec<u8>),
    Data(Vec<u8>),
    Dict(Dictionary),
    Array(Vec<Value>),
}

/// Keep insertion order within each WINGs hash bucket. Rebuilding a
/// WINGs hash table reverses the chains, which affects printed dictionaries.
#[derive(Clone, Debug)]
pub struct Dictionary {
    entries: BTreeMap<String, (i64, Value)>,
    capacity: usize,
    serial: i64,
}

impl Default for Dictionary {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
            capacity: 23,
            serial: 0,
        }
    }
}

impl Dictionary {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries.get(key).map(|(_, value)| value)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Value> {
        self.entries.get_mut(key).map(|(_, value)| value)
    }

    pub fn remove(&mut self, key: &str) {
        self.entries.remove(key);
    }

    pub fn insert(&mut self, key: String, value: Value) {
        self.serial += 1;
        self.entries.insert(key, (-self.serial, value));
        if self.entries.len() > self.capacity {
            self.capacity *= 2;
            for (position, _) in self.entries.values_mut() {
                *position = -*position;
            }
        }
    }

    pub fn spelling(&self, key: &str) -> Option<&str> {
        self.entries
            .keys()
            .find(|k| k.eq_ignore_ascii_case(key))
            .map(String::as_str)
    }

    pub fn ordered(&self) -> impl Iterator<Item = (&str, &Value)> {
        let mut entries: Vec<_> = self.entries.iter().collect();
        entries.sort_by_cached_key(|(key, (order, _))| {
            let hash = key.bytes().take(64).enumerate().fold(0, |hash, (i, b)| {
                hash ^ ((b.to_ascii_lowercase() as usize) << (i % size_of::<usize>()))
            });
            (hash % self.capacity, *order)
        });
        entries
            .into_iter()
            .map(|(key, (_, value))| (key.as_str(), value))
    }
}

impl Value {
    pub fn get(&self, name: &str) -> &Value {
        match self {
            Self::Dict(d) => d
                .get(name)
                .or_else(|| d.get(&name.to_ascii_lowercase()))
                .or_else(|| d.spelling(name).and_then(|key| d.get(key)))
                .unwrap_or(&Self::Empty),
            _ => &Self::Empty,
        }
    }

    pub fn string(&self) -> Option<&str> {
        if let Self::String(s) = self {
            Some(s)
        } else {
            None
        }
    }

    pub fn array(&self) -> &[Self] {
        if let Self::Array(items) = self {
            items
        } else {
            &[]
        }
    }

    fn merge(&mut self, other: Value) {
        match (self, other) {
            (Self::Dict(dst), Self::Dict(src)) => {
                for (key, (_, value)) in src.entries {
                    if let Some((_, old)) = dst.entries.get_mut(&key) {
                        old.merge(value);
                    } else {
                        dst.insert(key, value);
                    }
                }
            }
            (dst, value) => *dst = value,
        }
    }
}

fn expand_path(path: PathBuf, home: Option<&Path>) -> PathBuf {
    for prefix in ["~", "$HOME", "$(HOME)"] {
        if let (Ok(rest), Some(home)) = (path.strip_prefix(prefix), home) {
            return home.join(rest);
        }
    }
    path
}

pub fn user_root() -> Option<PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from);
    env::var_os("WMAKER_USER_ROOT")
        .filter(|s| !s.is_empty())
        .map(|value| expand_path(value.into(), home.as_deref()))
        .or_else(|| home.map(|h| h.join("GNUstep")))
}

pub fn domain(name: &str) -> Value {
    domain_for_screen(name, None)
}

/// Supply the actual logical screen size only once the backend has outputs.
/// In the compositor OPEN_MENU entries remain lazy until their first opening.
pub fn domain_for_screen(name: &str, screen: Option<(i32, i32)>) -> Value {
    let home = env::var_os("HOME").map(PathBuf::from);
    let root = user_root();
    let prefix = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent()?.parent().map(Path::to_owned));
    let locale = crate::messages_locale();
    load_domain(
        name,
        home.as_deref(),
        root.as_deref(),
        prefix.as_deref(),
        locale.as_deref(),
        screen,
    )
}

fn search_dirs(home: Option<&Path>, root: Option<&Path>, prefix: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = root {
        dirs.push(dir.join("Library/WindowMaker"));
    }
    if let Some(dir) = home {
        let default = dir.join("GNUstep/Library/WindowMaker");
        if !dirs.contains(&default) {
            dirs.push(default);
        }
    }
    if let Some(dir) = prefix {
        dirs.push(dir.join("share/WindowMaker"));
    }
    dirs
}

pub fn menu_search() -> Vec<PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let prefix = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent()?.parent().map(Path::to_owned));
    search_dirs(home.as_deref(), user_root().as_deref(), prefix.as_deref())
}

pub fn menu_path(name: &str, search: &[PathBuf]) -> Option<PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let locale = crate::messages_locale();
    MenuFiles {
        home: home.as_deref(),
        dirs: search,
        locale: locale
            .as_deref()
            .and_then(|s| s.split('.').next())
            .filter(|s| !matches!(*s, "" | "C" | "POSIX") && !s.contains('/')),
        screen: None,
        remaining: 0,
        bytes: 0,
    }
    .find(name, Path::new("."))
}

fn load_domain(
    name: &str,
    home: Option<&Path>,
    root: Option<&Path>,
    prefix: Option<&Path>,
    locale: Option<&str>,
    screen: Option<(i32, i32)>,
) -> Value {
    let system = prefix.map(|dir| dir.join("etc/WindowMaker").join(name));
    let personal = root.map(|dir| dir.join("Defaults").join(name));
    if name == "WMRootMenu" {
        // A menu is replaced as a unit. Resolve user references before falling
        // back to the installed menu, then to the embedded one.
        let dirs = search_dirs(home, root, prefix);
        let locale = locale
            .and_then(|s| s.split('.').next())
            .filter(|s| !matches!(*s, "" | "C" | "POSIX") && !s.contains('/'));
        for path in [personal, system].into_iter().flatten() {
            let mut files = MenuFiles {
                home,
                dirs: &dirs,
                locale,
                screen,
                remaining: 64,
                bytes: 1024 * 1024,
            };
            if let Some(menu) = files.load(&path, 0) {
                return menu;
            }
        }
        return parse(include_str!("../../../WindowMaker/plmenu.in")).unwrap_or_default();
    }
    let mut data = match name {
        "WindowMaker" => parse(include_str!("../../../WindowMaker/Defaults/WindowMaker.in")),
        "WMState" => parse(include_str!("../../../WindowMaker/Defaults/WMState.in")),
        _ => None,
    }
    .unwrap_or_default();
    for path in [system, personal].into_iter().flatten() {
        if let Ok(text) = fs::read_to_string(&path) {
            // Instance, class and Wayland app IDs are case-sensitive.
            let parsed = if name == "WMWindowAttributes" {
                parse_exact(text.as_bytes())
            } else {
                parse(&text)
            };
            match parsed {
                Some(value) => data.merge(value),
                None => eprintln!("Cannot parse {}", path.display()),
            }
        }
    }
    data
}

// Bound both chains of aliases and the
// total work of a tree that includes the same menu in several branches.
struct MenuFiles<'a> {
    home: Option<&'a Path>,
    dirs: &'a [PathBuf],
    locale: Option<&'a str>,
    screen: Option<(i32, i32)>,
    remaining: usize,
    bytes: u64,
}

impl MenuFiles<'_> {
    fn find(&self, name: &str, parent: &Path) -> Option<PathBuf> {
        if name.is_empty() || name.trim_start().starts_with('|') {
            return None;
        }
        let path = expand_path(name.into(), self.home);
        let mut candidates = self
            .dirs
            .iter()
            .map(|dir| dir.join(&path))
            .chain([parent.join(&path)]);
        candidates.find_map(|candidate| {
            if let Some(locale) = self.locale {
                let language = locale.split_once('_').map(|(lang, _)| lang);
                for suffix in [Some(locale), language].into_iter().flatten() {
                    let mut localized = candidate.as_os_str().to_owned();
                    localized.push(".");
                    localized.push(suffix);
                    let localized = PathBuf::from(localized);
                    if localized.is_file() {
                        return Some(localized);
                    }
                }
            }
            candidate.is_file().then_some(candidate)
        })
    }

    fn load(&mut self, path: &Path, depth: usize) -> Option<Value> {
        if depth >= 8 || self.remaining == 0 || self.bytes == 0 || !path.is_file() {
            return None;
        }
        self.remaining -= 1;
        let mut text = String::new();
        let read = fs::File::open(path)
            .ok()?
            .take(self.bytes + 1)
            .read_to_string(&mut text)
            .ok()?;
        if read as u64 > self.bytes {
            self.bytes = 0;
            return None;
        }
        self.bytes -= read as u64;
        let parent = path.parent()?;
        match parse(&text).or_else(|| match self.screen {
            Some(size) => crate::menu_parser::parse_with_screen(&text, path, self.dirs, size).ok(),
            None => crate::menu_parser::parse(&text, path, self.dirs).ok(),
        })? {
            Value::String(name) => self.load(&self.find(&name, parent)?, depth + 1),
            Value::Array(mut fields) if fields.first()?.string().is_some() => {
                if self.screen.is_none() {
                    self.expand_submenus(&mut fields, parent, depth);
                } else {
                    self.relative_sources(&mut fields, parent);
                }
                Some(Value::Array(fields))
            }
            _ => None,
        }
    }

    fn relative_sources(&self, fields: &mut [Value], parent: &Path) {
        for entry in fields.iter_mut().skip(1) {
            let Value::Array(items) = entry else { continue };
            if matches!(items.get(1), Some(Value::Array(_))) {
                self.relative_sources(items, parent);
                continue;
            }
            if let [_, Value::String(cmd), Value::String(name)] = items.as_mut_slice() {
                if cmd == "OPEN_MENU"
                    && Path::new(name).is_relative()
                    && !name.contains(['"', '|', '$'])
                {
                    if let Some(path) = self
                        .find(name, parent)
                        .filter(|p| p.parent() == Some(parent))
                    {
                        *name = format!("\"{}\"", path.display());
                    }
                }
            }
        }
    }

    fn expand_submenus(&mut self, fields: &mut [Value], parent: &Path, depth: usize) {
        if depth + 1 >= 8 {
            return;
        }
        for entry in fields.iter_mut().skip(1) {
            let Value::Array(items) = entry else { continue };
            if matches!(items.get(1), Some(Value::Array(_))) {
                self.expand_submenus(items, parent, depth + 1);
                continue;
            }
            let [Value::String(label), Value::String(command), Value::String(name)] =
                items.as_slice()
            else {
                continue;
            };
            if command != "OPEN_MENU" || self.remaining == 0 {
                continue;
            }
            if let Some(Value::Array(mut submenu)) = self
                .find(name, parent)
                .and_then(|p| self.load(&p, depth + 1))
            {
                submenu[0] = Value::String(label.clone());
                *items = submenu;
            }
        }
    }
}

pub fn parse(text: &str) -> Option<Value> {
    parse_options(text.as_bytes(), false)
}

/// The defaults tools use case-sensitive keys and the WINGs token grammar.
pub fn parse_exact(bytes: &[u8]) -> Option<Value> {
    parse_options(bytes, true)
}

fn parse_options(bytes: &[u8], exact: bool) -> Option<Value> {
    let mut reader = Reader { bytes, exact };
    let value = reader.value(0)?;
    reader.space()?;
    reader.bytes.is_empty().then_some(value)
}

struct Reader<'a> {
    bytes: &'a [u8],
    exact: bool,
}
impl Reader<'_> {
    fn take(&mut self, byte: u8) -> bool {
        if self.bytes.first() == Some(&byte) {
            self.bytes = &self.bytes[1..];
            true
        } else {
            false
        }
    }

    fn space(&mut self) -> Option<()> {
        loop {
            self.bytes = self.bytes.trim_ascii_start();
            if self.exact {
                return Some(());
            }
            if let Some(rest) = self.bytes.strip_prefix(b"//") {
                self.bytes = &rest[rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len())..];
            } else if let Some(rest) = self.bytes.strip_prefix(b"/*") {
                self.bytes = &rest[rest.windows(2).position(|p| p == b"*/")? + 2..];
            } else {
                return Some(());
            }
        }
    }

    fn string(&mut self) -> Option<Vec<u8>> {
        self.space()?;
        if !self.take(b'"') {
            let n = self
                .bytes
                .iter()
                .position(|b| {
                    if self.exact {
                        !b.is_ascii_alphanumeric() && !b"._/+".contains(b)
                    } else {
                        b.is_ascii_whitespace() || b"{}()=;,\"".contains(b)
                    }
                })
                .unwrap_or(self.bytes.len());
            if n == 0 {
                return None;
            }
            let (value, rest) = self.bytes.split_at(n);
            self.bytes = rest;
            return Some(value.to_vec());
        }
        let mut bytes = Vec::new();
        while !self.take(b'"') {
            let escaped = self.take(b'\\');
            let mut b = *self.bytes.first()?;
            self.bytes = &self.bytes[1..];
            if escaped {
                b = match b {
                    b'a' => 7,
                    b'b' => 8,
                    b'v' => 11,
                    b'f' => 12,
                    b'n' => b'\n',
                    b't' => b'\t',
                    b'r' => b'\r',
                    b'0'..=b'7' => {
                        let mut num = b - b'0';
                        for _ in 0..2 {
                            let Some(&digit @ b'0'..=b'7') = self.bytes.first() else {
                                break;
                            };
                            self.bytes = &self.bytes[1..];
                            num = num.wrapping_mul(8) + (digit - b'0');
                        }
                        num
                    }
                    _ => b,
                }
            }
            bytes.push(b);
        }
        Some(bytes)
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > 64 {
            return None;
        }
        self.space()?;
        if self.take(b'{') {
            let mut dict = Dictionary::default();
            self.space()?;
            while !self.take(b'}') {
                let mut key = String::from_utf8(self.string()?).ok()?;
                if !self.exact {
                    key.make_ascii_lowercase();
                }
                self.space()?;
                if !self.take(b'=') {
                    return None;
                }
                dict.insert(key, self.value(depth + 1)?);
                self.space()?;
                if !self.take(b';') {
                    return None;
                }
                self.space()?;
            }
            return Some(Value::Dict(dict));
        }
        if self.take(b'(') {
            let mut values = Vec::new();
            self.space()?;
            if self.exact {
                self.take(b',');
            }
            while !self.take(b')') {
                values.push(self.value(depth + 1)?);
                self.space()?;
                if self.take(b')') {
                    break;
                }
                if !self.take(b',') {
                    return None;
                }
                self.space()?;
                if self.exact && self.bytes.first() == Some(&b')') {
                    return None;
                }
            }
            return Some(Value::Array(values));
        }
        if self.take(b'<') {
            let end = self.bytes.iter().position(|&b| b == b'>')?;
            let mut digits = self.bytes[..end]
                .iter()
                .filter(|b| !b.is_ascii_whitespace());
            let mut data = Vec::new();
            while let Some(&high) = digits.next() {
                let low = *digits.next()?;
                let byte = (high as char).to_digit(16)? * 16 + (low as char).to_digit(16)?;
                data.push(byte as u8);
            }
            self.bytes = &self.bytes[end + 1..];
            return Some(Value::Data(data));
        }
        let bytes = self.string()?;
        Some(match String::from_utf8(bytes) {
            Ok(s) => Value::String(s),
            Err(e) if self.exact => Value::ByteString(e.into_bytes()),
            Err(e) => Value::String(String::from_utf8_lossy(e.as_bytes()).into_owned()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn window_attributes_keep_distinct_app_ids() {
        menu_fixture("attributes", |dir| {
            let defaults = dir.join("Defaults");
            std::fs::create_dir_all(&defaults).unwrap();
            std::fs::write(
                defaults.join("WMWindowAttributes"),
                "{Ab={Icon=a;};ab={Icon=b;};}",
            )
            .unwrap();
            let Value::Dict(data) =
                load_domain("WMWindowAttributes", None, Some(dir), None, None, None)
            else {
                panic!()
            };
            assert_eq!(data.get("Ab").unwrap().get("Icon").string(), Some("a"));
            assert_eq!(data.get("ab").unwrap().get("Icon").string(), Some("b"));
        });
    }
    #[test]
    fn defaults_files_and_overrides() {
        let mut window =
            parse(include_str!("../../../WindowMaker/Defaults/WindowMaker.in")).unwrap();
        assert_eq!(window.get("IconSize").string(), Some("64"));
        window.merge(parse(r#"{ iconsize = 48; /* retained */ Test = ("a,b", "Olá"); }"#).unwrap());
        assert_eq!(window.get("IconSize").string(), Some("48"));
        assert_eq!(window.get("test").array()[1].string(), Some("Olá"));
        assert!(parse(include_str!("../../../WindowMaker/Defaults/WMState.in")).is_some());
        assert!(parse(include_str!("../../../WindowMaker/plmenu.in")).is_some());
        assert!(parse("{ a = (1,2; }").is_none());
        assert!(parse(&"(".repeat(500)).is_none());
    }

    fn menu_fixture(name: &str, test: impl FnOnce(&Path)) {
        let dir = env::temp_dir().join(format!("wmaker-menu-{}-{name}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for subdir in [
            "user/Defaults",
            "user/Library/WindowMaker",
            "etc/WindowMaker",
            "share/WindowMaker",
        ] {
            fs::create_dir_all(dir.join(subdir)).unwrap();
        }
        fs::write(
            dir.join("etc/WindowMaker/WMRootMenu"),
            "(System, (Quit, EXIT))",
        )
        .unwrap();
        test(&dir);
        fs::remove_dir_all(dir).unwrap();
    }

    fn menu(dir: &Path) -> Value {
        load_domain(
            "WMRootMenu",
            Some(dir),
            Some(&dir.join("user")),
            Some(dir),
            Some("pt_BR.UTF-8"),
            None,
        )
    }

    #[test]
    fn referenced_menu_prefers_personal_files_and_localized_variants() {
        menu_fixture("locale", |dir| {
            let personal = dir.join("user/Library/WindowMaker");
            fs::write(dir.join("user/Defaults/WMRootMenu"), "plmenu").unwrap();
            fs::write(dir.join("share/WindowMaker/plmenu"), "(Installed)").unwrap();
            assert_eq!(menu(dir).array()[0].string(), Some("Installed"));
            fs::write(personal.join("plmenu"), "(Personal)").unwrap();
            fs::write(personal.join("plmenu.pt"), "(Idioma)").unwrap();
            assert_eq!(menu(dir).array()[0].string(), Some("Idioma"));
            fs::write(
                personal.join("plmenu.pt_BR"),
                r#"("Brasil",("Sub",OPEN_MENU,"~/submenu"))"#,
            )
            .unwrap();
            fs::write(dir.join("submenu"), r#"(Tools,(Editor,EXEC,"editor a,b"))"#).unwrap();
            let root = menu(dir);
            assert_eq!(root.array()[0].string(), Some("Brasil"));
            let sub = root.array()[1].array();
            assert_eq!(sub[0].string(), Some("Sub"));
            assert_eq!(sub[1].array()[2].string(), Some("editor a,b"));
        });
    }

    #[test]
    fn compositor_loads_traditional_root_and_leaves_file_sources_lazy() {
        menu_fixture("screen", |dir| {
            let user = dir.join("user/Defaults");
            fs::write(user.join("WMRootMenu"), "menu").unwrap();
            fs::write(
                user.join("menu"),
                "Tools MENU\nWidth EXEC echo SCR_WIDTH\nExternal OPEN_MENU child\nTools END\n",
            )
            .unwrap();
            fs::write(user.join("child"), "(Sub,(Save,SAVE_SESSION))").unwrap();
            let menu = load_domain(
                "WMRootMenu",
                Some(dir),
                Some(&dir.join("user")),
                Some(dir),
                None,
                Some((960, 720)),
            );
            assert_eq!(menu.array()[1].array()[2].string(), Some("echo 960"));
            assert_eq!(menu.array()[2].array()[1].string(), Some("OPEN_MENU"));
        })
    }
    #[test]
    fn menu_references_are_bounded_and_never_execute_pipes() {
        menu_fixture("limits", |dir| {
            let user = dir.join("user/Defaults/WMRootMenu");
            let marker = dir.join("marker");
            for invalid in [
                "WMRootMenu".into(),
                "missing".into(),
                "(".repeat(1_048_577),
                format!(r#""|touch {}""#, marker.display()),
            ] {
                fs::write(&user, invalid).unwrap();
                assert_eq!(menu(dir).array()[0].string(), Some("System"));
            }
            fs::write(
                &user,
                format!(
                    r#"(User,(Pipe,OPEN_MENU,"|touch {}"),(Quit,EXIT))"#,
                    marker.display()
                ),
            )
            .unwrap();
            assert_eq!(menu(dir).array()[0].string(), Some("User"));
            assert!(!marker.exists());
        });
    }
}
