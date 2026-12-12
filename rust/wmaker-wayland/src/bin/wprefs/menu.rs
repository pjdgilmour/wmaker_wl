//! WPrefs application menu, translated from Menu.c and editmenu.c.
//! Leave unedited entries (including unresolved OPEN_MENU directives) intact.
//! Only the personal WMRootMenu file is writable, never a referenced file.
use ab_glyph::FontArc;
use std::{
    cell::Cell,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
use wmaker_wayland::{
    client::{Event, Keysym},
    defaults,
    plist::{self, Value},
    widgets::Strip,
};

#[path = "menu_model.rs"]
mod model;
use model::*;
use std::{cell::RefCell, time::Instant};
use wmaker_wayland::client::Auxiliary;
const STEP: i32 = 22;
type Rect = (i32, i32, i32, i32);
fn hit((x, y, w, h): Rect, (a, b): (i32, i32)) -> bool {
    (x..x + w).contains(&a) && (y..y + h).contains(&b)
}
#[derive(Clone, Copy)]
enum Action {
    Choose,
    Pad(usize),
    Template(usize),
    Edit(usize),
    Check,
    Clear,
    Capture,
    Internal(usize),
    Confirm(bool),
    Scroll(i32),
    Commands(i32),
}
#[derive(Clone, Copy)]
enum Source {
    Palette(usize),
    Row(usize),
    Title(i32, i32),
}
struct Drag {
    source: Source,
    from: (i32, i32),
    moved: bool,
    copy: bool,
}
const LIMIT: usize = 1024 * 1024; // MenuFiles also limits the entire menu tree to 1 MiB.
const BLACK: [u8; 3] = [0; 3];
const WHITE: [u8; 3] = [255; 3];
const GREY: [u8; 3] = [174, 170, 174];

fn contents(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Ok(m) if m.is_file() && m.len() <= LIMIT as u64 => {}
        _ => return Err(io::ErrorKind::InvalidData.into()),
    }
    let mut data = Vec::new();
    fs::File::open(path)?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut data)?;
    if data.len() > LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some(data))
}

fn valid_menu(data: &Value) -> bool {
    let [Value::String(_), items @ ..] = data.array() else {
        return false;
    };
    items.iter().all(|item| match item.array() {
        [Value::String(_)] | [Value::String(_), Value::Array(_), ..] => valid_menu(item),
        [Value::String(_), Value::String(_), tail @ ..] => {
            tail.iter().all(|v| v.string().is_some())
        }
        _ => false,
    })
}
fn submenu(item: &Value) -> bool {
    matches!(item.array(), [Value::String(_)] | [_, Value::Array(_), ..])
}
fn title(item: &Value) -> &str {
    item.string()
        .or_else(|| item.array().first()?.string())
        .unwrap_or_default()
}
fn fields_mut(item: &mut Value) -> &mut Vec<Value> {
    let Value::Array(values) = item else {
        unreachable!("validated menu")
    };
    values
}

struct TextEdit {
    slot: usize,
    value: String,
    cursor: usize,
}
impl TextEdit {
    fn key(&mut self, key: Keysym) {
        let prev = self.value[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i);
        let next = self.cursor
            + self.value[self.cursor..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        match key {
            Keysym::Home => self.cursor = 0,
            Keysym::End => self.cursor = self.value.len(),
            Keysym::Left => self.cursor = prev,
            Keysym::Right => self.cursor = next,
            Keysym::Delete => self.value.replace_range(self.cursor..next, ""),
            Keysym::BackSpace => {
                self.value.replace_range(prev..self.cursor, "");
                self.cursor = prev;
            }
            _ => {
                if let Some(c) = key
                    .key_char()
                    .filter(|c| !c.is_control() && self.value.len() < 4096)
                {
                    self.value.insert(self.cursor, c);
                    self.cursor += c.len_utf8();
                }
            }
        }
    }
    fn display(&self, width: i32) -> String {
        let prefix = &self.value[..self.cursor];
        let start = prefix
            .char_indices()
            .rev()
            .nth((width / 12).max(1) as usize)
            .map_or(0, |(i, _)| i);
        format!("{}▏{}", &prefix[start..], &self.value[self.cursor..])
    }
}

pub struct Editor {
    pt: bool,
    side: Cell<Rect>,
    pos: Option<(i32, i32)>,
    bounds: Cell<(i32, i32)>,
    hits: RefCell<Vec<(Rect, Action)>>,
    palettes: [Vec<Value>; 3],
    pad: usize,
    choosing: bool,
    offset: usize,
    cmd_offset: usize,
    scroll: usize,
    pointer: (i32, i32),
    drag: Option<Drag>,
    last_click: Option<(usize, Instant)>,
    mods: [bool; 4],
    capturing: bool,
    file: Option<PathBuf>,
    original: Option<Vec<u8>>,
    root: Value,
    path: Vec<usize>,
    selected: usize,
    changed: bool,
    confirm: bool,
    edit: Option<TextEdit>,
}

impl Editor {
    pub fn new(pt: bool) -> Self {
        let personal = defaults::domain_path("WMRootMenu").ok();
        let installed = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.parent()?.join("etc/WindowMaker/WMRootMenu")));
        Self::load(pt, personal, installed.as_deref())
    }
    fn load(pt: bool, file: Option<PathBuf>, installed: Option<&Path>) -> Self {
        let source = file.as_deref().and_then(|path| contents(path).ok());
        let original = source.clone().flatten();
        // Do not use plist::domain here: it expands nested references.
        let root = source
            .and_then(|raw| match raw {
                Some(data) => plist::parse_exact(&data),
                None => {
                    if let Some(path) = installed {
                        if let Some(bytes) = contents(path).ok()? {
                            return plist::parse_exact(&bytes);
                        }
                    }
                    plist::parse(include_str!("../../../../../WindowMaker/plmenu.in"))
                }
            })
            .filter(valid_menu);
        Self {
            pt,
            side: Cell::default(),
            pos: None,
            bounds: Cell::default(),
            hits: RefCell::default(),
            palettes: pads(pt),
            pad: 0,
            choosing: false,
            offset: 0,
            cmd_offset: 0,
            scroll: 0,
            pointer: (0, 0),
            drag: None,
            last_click: None,
            mods: [false; 4],
            capturing: false,
            file: file.filter(|_| root.is_some()),
            original,
            root: root.unwrap_or_default(),
            path: vec![],
            selected: 0,
            changed: false,
            confirm: false,
            edit: None,
        }
    }
    pub fn dirty(&self) -> bool {
        self.changed || self.editing()
    }
    pub fn editing(&self) -> bool {
        self.edit.is_some()
    }
    pub fn revert(&mut self) {
        *self = Self::new(self.pt);
    }
    pub fn save(&mut self) -> Result<(), String> {
        self.finish();
        if !self.changed {
            return Ok(());
        }
        let Some(path) = &self.file else {
            return Err("WMRootMenu".into());
        };
        let bytes = format!("{}\n", defaults::description(&self.root)).into_bytes();
        if bytes.len() > LIMIT || !valid_menu(&self.root) {
            return Err(self
                .tr(
                    "Invalid or oversized menu",
                    "Menu inválido ou grande demais",
                )
                .into());
        }
        defaults::replace_file(path, |_| {
            if contents(path)? != self.original {
                return Err(io::Error::other(self.tr(
                    "Menu changed on disk. Revert first.",
                    "O menu mudou no disco. Reverta o painel.",
                )));
            }
            Ok(self.root.clone())
        })
        .map_err(|e| e.to_string())?;
        self.original = Some(bytes);
        self.changed = false;
        Ok(())
    }
    fn tr(&self, en: &'static str, pt: &'static str) -> &'static str {
        if self.pt {
            pt
        } else {
            en
        }
    }
    fn items(&self) -> &[Value] {
        let mut node = &self.root;
        for &i in &self.path {
            node = &node.array()[i];
        }
        node.array()
    }
    fn items_mut(&mut self) -> &mut Vec<Value> {
        let mut node = &mut self.root;
        for &i in &self.path {
            node = &mut fields_mut(node)[i];
        }
        fields_mut(node)
    }
    pub fn modifiers(&mut self, mods: [bool; 4]) {
        self.mods = mods;
    }
    fn info(&self) -> Option<Info> {
        Info::parse(&self.items()[self.selected])
    }
    fn update(&mut self, data: Info) {
        let i = self.selected;
        let v = data.build(title(&self.items()[i]));
        self.items_mut()[i] = v;
        self.changed = true;
    }
    fn begin(&mut self, slot: usize) {
        let value = if slot == 0 {
            title(&self.items()[self.selected]).to_owned()
        } else if let Some(info) = self.info() {
            match slot {
                1 => info.shortcut,
                2 => info.command,
                3 => info.directories,
                _ => return,
            }
        } else {
            return;
        };
        self.edit = Some(TextEdit {
            slot,
            cursor: value.len(),
            value,
        });
    }
    fn finish(&mut self) {
        let Some(edit) = self.edit.take() else { return };
        let i = self.selected;
        if edit.slot == 0 {
            if !edit.value.trim().is_empty() && edit.value != title(&self.items()[i]) {
                let item = &mut self.items_mut()[i];
                let field = if i == 0 {
                    item
                } else {
                    &mut fields_mut(item)[0]
                };
                *field = Value::String(edit.value);
                self.changed = true;
            }
        } else if let Some(mut info) = self.info() {
            let field = match edit.slot {
                1 => &mut info.shortcut,
                2 => &mut info.command,
                _ => &mut info.directories,
            };
            if *field != edit.value {
                *field = edit.value;
                self.update(info);
            }
        }
    }
    fn enter(&mut self) {
        if self.selected != 0 && submenu(&self.items()[self.selected]) {
            self.path.push(self.selected);
            self.selected = 0;
            self.scroll = 0;
            self.last_click = None;
        }
    }
    fn back(&mut self) {
        if let Some(i) = self.path.pop() {
            self.selected = i;
            self.scroll = 0;
        }
    }
    fn insert(&mut self, n: usize, item: Value) {
        let n = n.clamp(1, self.items().len());
        self.items_mut().insert(n, item);
        self.selected = n;
        self.changed = true;
    }
    fn remove(&mut self) {
        let i = self.selected;
        if i == 0 {
            return;
        }
        if submenu(&self.items()[i]) && !self.confirm {
            self.confirm = true;
            return;
        }
        self.items_mut().remove(i);
        self.selected = i.min(self.items().len() - 1);
        self.changed = true;
        self.confirm = false;
        self.scroll = self.scroll.min(self.items().len().saturating_sub(2));
    }
    fn scroll_pad(&mut self, d: i32) {
        let n = self.palettes[self.pad].len();
        let visible = ((self.bounds.get().1 - 32) / STEP).max(1) as usize;
        self.offset = self
            .offset
            .saturating_add_signed(d as isize)
            .min(n.saturating_sub(visible));
    }
    fn row_at(&self, p: (i32, i32)) -> Option<usize> {
        let rect = self.side.get();
        if !hit(rect, p) {
            return None;
        }
        let n = ((p.1 - rect.1) / STEP) as usize;
        Some(if n == 0 { 0 } else { n + self.scroll })
    }
    fn drop_item(&mut self) {
        let Some(drag) = self.drag.take() else { return };
        if !drag.moved {
            if matches!(drag.source, Source::Title(..)) && !self.path.is_empty() {
                self.back();
                self.last_click = None;
                return;
            }
            if let Source::Row(i) = drag.source {
                if self.pointer.0 >= self.side.get().0 + self.side.get().2 - 25
                    && submenu(&self.items()[i])
                {
                    self.enter();
                }
            }
            return;
        }
        self.last_click = None;
        let Some(mut at) = self.row_at(self.pointer) else {
            if matches!(drag.source, Source::Row(_)) && !drag.copy {
                self.remove();
            }
            return;
        };
        let dy = self.pointer.1 - self.side.get().1;
        if dy % STEP >= STEP / 2 {
            at += 1;
        }
        match drag.source {
            Source::Palette(i) if self.path.len() < 60 => {
                self.insert(at, self.palettes[self.pad][i].clone())
            }
            Source::Row(i) => {
                if drag.copy
                    && defaults::description(&self.root).len()
                        + defaults::description(&self.items()[i]).len()
                        >= LIMIT
                {
                    return;
                }
                let item = if drag.copy {
                    self.items()[i].clone()
                } else {
                    if at > i {
                        at -= 1;
                    }
                    self.items_mut().remove(i)
                };
                self.insert(at, item);
            }
            _ => {}
        }
    }
    fn apply(&mut self, a: Action) {
        match a {
            Action::Choose => self.choosing = !self.choosing,
            Action::Pad(i) => {
                self.choosing = false;
                self.pad = i;
                self.offset = 0;
            }
            Action::Template(i) => {
                self.drag = Some(Drag {
                    source: Source::Palette(i),
                    from: self.pointer,
                    moved: false,
                    copy: true,
                })
            }
            Action::Edit(slot) => self.begin(slot),
            Action::Check => {
                if let Some(mut data) = self.info() {
                    data.checked = !data.checked;
                    self.update(data)
                }
            }
            Action::Clear => {
                if let Some(mut data) = self.info() {
                    data.shortcut.clear();
                    self.update(data)
                }
            }
            Action::Capture => self.capturing = true,
            Action::Internal(i) => {
                if let Some(mut data) = self.info() {
                    if data.kind != Kind::Internal(i) {
                        data.kind = Kind::Internal(i);
                        data.command.clear();
                        data.checked = false;
                        self.update(data);
                    }
                }
            }
            Action::Confirm(yes) => {
                if yes {
                    self.remove()
                } else {
                    self.confirm = false
                }
            }
            Action::Scroll(d) => self.scroll_pad(d),
            Action::Commands(d) => {
                self.cmd_offset = self.cmd_offset.saturating_add_signed(d as isize).min(8)
            }
        }
    }
    pub fn handle(&mut self, event: Event) -> bool {
        if self.file.is_none() {
            return false;
        }
        match event {
            Event::Motion { x, y } => {
                self.pointer = (x, y);
                if let Some(drag) = &mut self.drag {
                    drag.moved |= (x - drag.from.0).abs() > 5 || (y - drag.from.1).abs() > 5;
                    if let Source::Title(dx, dy) = drag.source {
                        if drag.moved {
                            self.pos = Some((x - dx, y - dy));
                        }
                    }
                }
                return false;
            }
            Event::Release => self.drop_item(),
            Event::Scroll(delta) => {
                if self.confirm {
                    return true;
                }
                self.finish();
                let d = if delta > 0. { 1 } else { -1 };
                if hit(self.side.get(), self.pointer) {
                    let n = (self.side.get().3 / STEP) as usize;
                    self.scroll = self
                        .scroll
                        .saturating_add_signed(d as isize)
                        .min(self.items().len().saturating_sub(n));
                } else if self.pointer.0 < 165 {
                    self.scroll_pad(d)
                } else {
                    self.apply(Action::Commands(d));
                }
            }
            Event::Key(key) => {
                if self.drag.is_some() {
                    if key == Keysym::Escape {
                        self.drag = None;
                    }
                    return true;
                }
                if self.capturing {
                    if key.is_modifier_key() {
                        return true;
                    }
                    self.capturing = false;
                    if key != Keysym::Escape {
                        if let Some(mut info) = self.info() {
                            let mut name = String::new();
                            for (active, m) in self
                                .mods
                                .into_iter()
                                .zip(["Control+", "Mod1+", "Shift+", "Mod4+"])
                            {
                                if active {
                                    name.push_str(m);
                                }
                            }
                            name.push_str(&smithay::input::keyboard::xkb::keysym_get_name(key));
                            info.shortcut = name;
                            self.update(info);
                        }
                    }
                } else if self.confirm {
                    self.apply(Action::Confirm(key == Keysym::Return));
                } else if let Some(edit) = &mut self.edit {
                    match key {
                        Keysym::Escape => self.edit = None,
                        Keysym::Return | Keysym::KP_Enter => self.finish(),
                        _ => edit.key(key),
                    }
                } else if self.choosing {
                    match key {
                        Keysym::Up => self.pad = self.pad.saturating_sub(1),
                        Keysym::Down => self.pad = (self.pad + 1).min(2),
                        _ => self.choosing = false,
                    }
                    self.offset = 0;
                } else {
                    match key {
                        Keysym::Left | Keysym::BackSpace => self.back(),
                        Keysym::Right => self.enter(),
                        Keysym::Up => self.selected = self.selected.saturating_sub(1),
                        Keysym::Down => {
                            self.selected = (self.selected + 1).min(self.items().len() - 1)
                        }
                        Keysym::Delete => self.remove(),
                        Keysym::F2 => self.begin(0),
                        Keysym::F3 => self.begin(2),
                        _ => return false,
                    }
                    let rows = (self.side.get().3 / STEP).max(2) as usize;
                    self.scroll = self.scroll.clamp(
                        (self.selected + 1).saturating_sub(rows),
                        self.selected.saturating_sub(1),
                    );
                }
            }
            Event::Click {
                x,
                y,
                button: 0x110,
            } => {
                self.pointer = (x, y);
                self.drag = None;
                self.finish();
                self.capturing = false;
                if !self.confirm {
                    if let Some(i) = self.row_at((x, y)).filter(|&i| i < self.items().len()) {
                        self.selected = i;
                        self.cmd_offset = match self.info().map(|v| v.kind) {
                            Some(Kind::Internal(i)) => i.saturating_sub(3),
                            _ => 0,
                        };
                        let rect = self.side.get();
                        if self
                            .last_click
                            .take()
                            .is_some_and(|(j, t)| i == j && t.elapsed().as_millis() < 300)
                        {
                            self.begin(0);
                        } else {
                            self.last_click = Some((i, Instant::now()));
                            let source = if i == 0 {
                                Source::Title(x - rect.0, y - rect.1)
                            } else {
                                Source::Row(i)
                            };
                            self.drag = Some(Drag {
                                source,
                                from: (x, y),
                                moved: false,
                                copy: self.mods[0],
                            });
                        }
                        return true;
                    }
                }
                let action = self
                    .hits
                    .borrow()
                    .iter()
                    .rev()
                    .find(|(r, _)| hit(*r, (x, y)))
                    .map(|(_, a)| *a);
                if let Some(a) = action {
                    if !self.confirm || matches!(a, Action::Confirm(_)) {
                        self.apply(a);
                    }
                } else if self.choosing {
                    self.choosing = false
                } else {
                    return self.confirm;
                }
            }
            _ => return false,
        }
        true
    }
}
#[path = "menu_ui.rs"]
mod ui;
#[cfg(test)]
mod tests {
    use super::*;
    fn sandbox(tag: &str, test: impl FnOnce(&Path)) {
        let dir = std::env::temp_dir().join(format!("wmaker-menu-{tag}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        test(&dir.join("WMRootMenu"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn menu_c_process_data_and_parse_command() {
        for expected in [
            r#"(X,SHORTCUT,"Control+X",EXEC,xterm)"#,
            r#"(Launch,SHEXEC,"echo $HOME")"#,
            r#"(Actions,OPEN_MENU,"| helper")"#,
            r#"(Generate,OPEN_PLMENU,"|| helper")"#,
            r#"(Directory,OPEN_MENU,"-noext /usr/share /home WITH wmsetbg -u")"#,
            r#"(Settings,OPEN_MENU,"appearance.menu")"#,
            r#"(Exit,SHORTCUT,"Control+F10",EXIT,QUICK)"#,
            r#"(Restart,RESTART,"wmaker --display :0")"#,
            r#"(Workspaces,WORKSPACE_MENU)"#,
            r#"(Windows,WINDOWS_MENU)"#,
        ] {
            let item = plist::parse(expected).unwrap();
            let data = Info::parse(&item).unwrap();
            assert_eq!(
                defaults::description(&data.build(title(&item))),
                defaults::description(&item)
            );
        }
        for pad in pads(false) {
            for item in pad {
                if submenu(&item) {
                    assert!(valid_menu(&item));
                } else {
                    let data = Info::parse(&item).unwrap();
                    assert_eq!(
                        defaults::description(&data.build(title(&item))),
                        defaults::description(&item)
                    );
                }
            }
        }
    }
    #[test]
    fn factory_drag_copies_real_items_and_control_duplicates_in_place() {
        sandbox("drag", |path| {
            fs::write(path, "(Applications,(Exit,EXIT))").unwrap();
            let mut app = Editor::load(false, Some(path.into()), None);
            app.side.set((-120, 7, 110, 44));
            app.pointer = (30, 150);
            app.apply(Action::Template(2));
            app.handle(Event::Motion { x: -90, y: 33 });
            app.handle(Event::Release);
            assert!(submenu(&app.items()[1]));
            app.side.set((-120, 7, 110, 66));
            app.modifiers([true, false, false, false]);
            app.handle(Event::Click {
                x: -90,
                y: 55,
                button: 0x110,
            });
            app.handle(Event::Motion { x: -90, y: 31 });
            app.handle(Event::Release);
            assert_eq!(app.items().len(), 4);
            assert_eq!(title(&app.items()[1]), "Exit");
            app.modifiers([false; 4]);
            app.handle(Event::Click {
                x: -90,
                y: 31,
                button: 0x110,
            });
            app.handle(Event::Motion { x: 41, y: 35 });
            app.handle(Event::Release);
            app.save().unwrap();
            assert_eq!(
                defaults::description(&defaults::read_file(path).unwrap()),
                defaults::description(
                    &plist::parse("(Applications,(Submenu),(Exit,EXIT))").unwrap()
                )
            );
        });
    }
    #[test]
    fn root_edits_preserve_includes_dynamic_and_unknown_entries() {
        sandbox("entries", |file| {
            fs::write(file,r#"(Apps,(Tools,(Edit,EXEC,vi)),(Files,OPEN_MENU,"appearance.menu"),(Pipe,OPEN_PLMENU,"| helper"),(Old,SHORTCUT,"Ctrl+N",XTERM))"#).unwrap();
            let mut app = Editor::load(false, Some(file.into()), None);
            assert!(app.handle(Event::Key(Keysym::Down)));
            assert!(app.handle(Event::Key(Keysym::Right)));
            assert!(app.handle(Event::Key(Keysym::Down)));
            assert!(app.handle(Event::Key(Keysym::F3)));
            assert!(app.handle(Event::Key(Keysym::m)));
            assert!(app.handle(Event::Key(Keysym::Return)));
            assert_eq!(app.items()[1].array()[2].string(), Some("vim"));
            app.insert(
                1,
                Value::Array(vec![string("New item"), string("EXEC"), string("xterm")]),
            );
            app.back();
            app.save().unwrap();
            assert!(!app.dirty());
            let saved = defaults::read_file(file).unwrap();
            assert_eq!(title(&saved.array()[1].array()[1]), "New item");
            assert_eq!(title(&saved.array()[1].array()[2]), "Edit");
            assert_eq!(
                saved.array()[2].array()[2].string(),
                Some("appearance.menu")
            );
            assert_eq!(saved.array()[3].array()[2].string(), Some("| helper"));
            assert_eq!(saved.array()[4].array()[3].string(), Some("XTERM"));
            app.remove();
            assert!(!app.dirty());
            app.remove();
            app.save().unwrap();
            assert_eq!(defaults::read_file(file).unwrap().array().len(), 4);
        });
    }
    #[test]
    fn default_menu_can_be_customised_without_overwriting_another_editor() {
        sandbox("concurrent", |file| {
            let mut app = Editor::load(true, Some(file.into()), None);
            assert!(app.file.is_some());
            app.insert(1, app.palettes[0][2].clone());
            app.enter();
            assert_eq!(title(&app.items()[0]), "Submenu");
            app.save().unwrap();
            app.insert(1, app.palettes[0][0].clone());
            fs::write(file, "(Other)").unwrap();
            assert!(app.save().is_err());
            assert_eq!(fs::read_to_string(file).unwrap(), "(Other)");
        });
    }
    #[test]
    fn malformed_aliased_and_symlinked_files_stay_read_only() {
        sandbox("readonly", |file| {
            for value in ["plmenu", "(Apps,())", "(Unclosed", "{}", "\"| script\""] {
                fs::write(file, value).unwrap();
                let mut app = Editor::load(true, Some(file.into()), None);
                assert!(!app.handle(Event::Key(Keysym::Insert)));
                app.save().unwrap();
                assert_eq!(fs::read_to_string(file).unwrap(), value);
            }
            let link = file.with_extension("link");
            std::os::unix::fs::symlink(file, &link).unwrap();
            let app = Editor::load(false, Some(link), None);
            assert!(app.file.is_none());
        });
    }
}
