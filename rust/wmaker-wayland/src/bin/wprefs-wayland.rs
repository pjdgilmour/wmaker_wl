//! Native WPrefs. Panel order, layout and art follow WPrefs.app.
use ab_glyph::FontArc;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
};
use wmaker_wayland::{
    client::{self, Application, Event, Keysym},
    defaults,
    plist::{self, Value},
    scale, shortcuts,
    widgets::{load_font, Strip},
};
#[path = "wprefs/appearance.rs"]
mod appearance;
#[path = "wprefs/fonts.rs"]
mod fonts;
#[path = "wprefs/keyboard.rs"]
mod keyboard;
#[path = "wprefs/menu.rs"]
mod menu;
#[path = "wprefs/panels.rs"]
mod panels;
#[path = "wprefs/texture_panel.rs"]
mod texture_panel;
#[path = "wprefs/view.rs"]
mod view;
use panels::*;

const W: i32 = 520;
const H: i32 = 390;
const VERSION: &str = match option_env!("WMAKER_VERSION") {
    Some(v) => v,
    None => "0.96.0",
};
type Rect = (i32, i32, i32, i32);
#[derive(Clone, Copy)]
enum Act {
    TestClick,
    Look(appearance::Action),
    Key(keyboard::Action),
    Page(usize),
    ScrollBar,
    Help,
    Revert,
    Reload,
    Save,
    Close,
    Choose(usize),
    Set(usize, usize),
    Edit(usize),
    Path(usize),
    Remove,
    Add,
    Shift(i32),
    Rows(i32),
    Adjust(usize, i32),
    Tab(usize),
}
struct Hit(Rect, Act);
struct Edit {
    row: usize,
    text: String,
    replace: bool,
    insert: bool,
}
struct Preferences {
    test_click: Option<std::time::Instant>,
    test_on: bool,
    capture: bool,
    modifiers: [bool; 4],
    slider: Option<usize>,
    origin_drag: Option<(bool, bool)>,
    pages: Vec<Page>,
    page: usize,
    row: usize,
    tab: usize,
    path: usize,
    keys: keyboard::Keys,
    appearance: appearance::Appearance,
    menu: menu::Editor,
    fonts: fonts::Fonts,
    font: FontArc,
    bold: FontArc,
    banner: FontArc,
    wm: Value,
    changes: BTreeMap<String, Value>,
    pt: bool,
    confirm: bool,
    help: bool,
    status: String,
    edit: Option<Edit>,
    popup: Option<(usize, Rect)>,
    bounds: Cell<(i32, i32)>,
    hits: RefCell<Vec<Hit>>,
    offset: i32,
    expert_offset: usize,
    drag: Option<(i32, i32)>,
    mouse: (i32, i32),
}
fn apply_settings(d: &mut plist::Dictionary, pending: BTreeMap<String, Value>) {
    for (key, value) in pending {
        let name = d.spelling(&key).unwrap_or(&key).to_owned();
        // Expert.c disables the switcher via "None". Re-enabling it
        // clears just that override and leaves custom image arrays alone.
        if key == "SwitchPanelImages" {
            if !yes(&value) {
                d.insert(name, Value::String("None".into()));
            } else if d
                .get(&name)
                .and_then(Value::string)
                .is_some_and(|s| s.eq_ignore_ascii_case("None"))
            {
                d.remove(&name);
            }
        } else {
            d.insert(name, value);
        }
    }
}
fn settings() -> Value {
    let mut wm = plist::domain("WindowMaker");
    let user = defaults::read("WindowMaker").unwrap_or_default();
    let bindings: Vec<_> = shortcuts::BINDINGS
        .iter()
        .map(|&(key, _, _)| (key, shortcuts::effective(&wm, &user, key)))
        .collect();
    let actions = wm.get("HotCornerActions").array().to_vec();
    let percent = scale::percent(wm.get(scale::KEY));
    let switch_panel = !wm
        .get("SwitchPanelImages")
        .string()
        .is_some_and(|s| s.eq_ignore_ascii_case("None"));
    let no_xset = defaults::read("WPrefs").is_ok_and(|v| yes(v.get("NoXSetStuff")));
    if let Value::Dict(d) = &mut wm {
        d.insert(
            "NoXSetStuff".into(),
            option(if no_xset { "YES" } else { "NO" }),
        );
        d.insert(
            "SwitchPanelImages".into(),
            option(if switch_panel { "YES" } else { "NO" }),
        );
        for key in ["PixmapPath", "IconPath"] {
            if let Some(Value::Array(paths)) = d.get_mut(key) {
                for path in paths {
                    if let Value::String(v) = path {
                        if v.starts_with("#pkgdatadir#") || v == "#pixmapdir#" {
                            *v = wmaker_wayland::background::expand(v)
                                .to_string_lossy()
                                .into_owned();
                        }
                    }
                }
            }
        }
        d.insert(scale::KEY.into(), Value::String(percent.into()));
        for (key, value) in bindings {
            d.insert(key.into(), Value::String(value));
        }
        for (key, value) in [
            ("AntialiasedText", "YES"),
            ("HotCorners", "NO"),
            ("HotCornerDelay", "250"),
            ("HotCornerEdge", "2"),
            ("MouseWheelFocus", "NO"),
        ] {
            if d.get(key).is_none() {
                d.insert(key.into(), Value::String(value.into()));
            }
        }
        for (i, k) in CORNER_KEYS.into_iter().enumerate() {
            d.insert(
                k.into(),
                actions
                    .get(i)
                    .cloned()
                    .unwrap_or(Value::String("None".into())),
            );
        }
    }
    wm
}
fn yes(v: &Value) -> bool {
    v.string()
        .is_some_and(|s| matches!(s.to_ascii_lowercase().as_str(), "1" | "yes" | "true"))
}
fn option(s: &str) -> Value {
    plist::parse(s).unwrap_or_else(|| Value::String(s.into()))
}
fn same(a: &Value, b: &Value) -> bool {
    defaults::description(a) == defaults::description(b)
}
impl Preferences {
    fn new() -> Result<Self, String> {
        let font = load_font("Sans").ok_or("no usable font, check fontconfig")?;
        let bold = load_font("Sans:bold").unwrap_or_else(|| font.clone());
        let banner = load_font("Lucida Sans,URW Gothic L,Times New Roman,serif:bold:pixelsize=26")
            .unwrap_or_else(|| bold.clone());
        let pt = wmaker_wayland::portuguese();
        let wm = settings();
        Ok(Self {
            test_click: None,
            test_on: false,
            capture: false,
            modifiers: [false; 4],
            slider: None,
            origin_drag: None,
            pages: pages(pt),
            page: START,
            row: 0,
            tab: 0,
            path: 0,
            menu: menu::Editor::new(pt),
            fonts: fonts::Fonts::new(pt),
            font,
            bold,
            banner,
            appearance: appearance::Appearance::load(&wm, pt),
            keys: Default::default(),
            wm,
            changes: BTreeMap::new(),
            pt,
            confirm: false,
            help: defaults::read("WPrefs").is_ok_and(|v| yes(v.get("BalloonHelp"))),
            status: String::new(),
            edit: None,
            popup: None,
            bounds: Cell::new((W, H)),
            hits: Default::default(),
            offset: 0,
            expert_offset: 0,
            drag: None,
            mouse: (0, 0),
        })
    }
    fn tr<'a>(&self, a: &'a str, b: &'a str) -> &'a str {
        if self.pt {
            b
        } else {
            a
        }
    }
    fn fields(&self) -> &[Field] {
        self.pages
            .get(self.page)
            .map_or(&[], |p| p.fields.as_slice())
    }
    fn current(&self, key: &str) -> &Value {
        self.changes.get(key).unwrap_or_else(|| self.wm.get(key))
    }
    fn value(&self, row: usize) -> &Value {
        self.current(self.fields()[row].key)
    }
    fn set(&mut self, row: usize, v: Value) {
        if self.page == 6 {
            if row == 0 && yes(&v) {
                self.set(2, option("YES"));
            }
            if row == 2 && !yes(&v) {
                self.set(0, option("NO"));
            }
        }
        let key = self.fields()[row].key;
        if same(&v, self.wm.get(key)) {
            self.changes.remove(key);
        } else {
            self.changes.insert(key.into(), v);
        }
        self.row = row;
        self.status.clear();
        self.confirm = false;
    }
    fn dirty(&self) -> bool {
        self.appearance.dirty()
            || !self.changes.is_empty()
            || self.menu.dirty()
            || self.edit.is_some()
    }
    fn revert(&mut self) {
        self.edit = None;
        self.popup = None;
        if self.page == LOOK {
            self.appearance = appearance::Appearance::load(&self.wm, self.pt);
        }
        if self.page == MENU {
            self.menu.revert();
        }
        if self.page == FONTS {
            for &k in fonts::KEYS {
                self.changes.remove(k);
            }
            self.fonts.reset();
        }
        if let Some(page) = self.pages.get(self.page) {
            for f in &page.fields {
                self.changes.remove(f.key);
            }
        }
        self.path = 0;
        self.status.clear();
        self.confirm = false;
    }
    fn reload(&mut self) {
        self.revert();
        self.wm = settings();
        self.appearance = appearance::Appearance::load(&self.wm, self.pt);
        self.changes.clear();
        self.menu.revert();
        self.fonts.reset();
    }
    fn pending(&self) -> BTreeMap<String, Value> {
        let mut map = self.changes.clone();
        if CORNER_KEYS.iter().any(|k| map.contains_key(*k)) {
            let commands = CORNER_KEYS
                .iter()
                .map(|k| map.remove(*k).unwrap_or_else(|| self.wm.get(k).clone()))
                .collect();
            map.insert("HotCornerActions".into(), Value::Array(commands));
        }
        map
    }
    fn save(&mut self) -> Result<(), String> {
        self.appearance.save_library()?;
        let mut pending = self.pending();
        if !pending.is_empty() {
            if let Some(value) = pending.remove("NoXSetStuff") {
                defaults::update("WPrefs", &[("NoXSetStuff".into(), value)])
                    .map_err(|e| e.to_string())?;
            }
            if !pending.is_empty() {
                defaults::edit_domain("WindowMaker", |d| apply_settings(d, pending))
                    .map_err(|e| e.to_string())?;
            }
            self.wm = settings();
            self.changes.clear();
        }
        if self.menu.dirty() {
            self.menu.save()?;
        }
        self.status = self.tr("Saved", "Salvo").into();
        self.confirm = false;
        Ok(())
    }
    fn close(&mut self) -> bool {
        if !self.dirty() || self.confirm {
            return false;
        }
        self.status = self
            .tr(
                "Close again to discard changes",
                "Feche de novo para descartar alterações",
            )
            .into();
        self.confirm = true;
        true
    }
    fn move_origin(&mut self, x: i32, y: i32) {
        if let Some((horizontal, vertical)) = self.origin_drag {
            let mut pair = self.value(10).array().to_vec();
            if pair.len() != 2 {
                pair = vec![option("0"), option("0")];
            }
            if horizontal {
                pair[0] = Value::String(((x - 55) * 9).clamp(0, 1024).to_string());
            }
            if vertical {
                pair[1] = Value::String(((y - 168) * 9).clamp(0, 660).to_string());
            }
            self.set(10, Value::Array(pair));
        }
    }
    fn page(&mut self, i: usize) {
        self.hits.get_mut().clear();
        self.origin_drag = None;
        self.slider = None;
        self.drag = None;
        self.capture = false;
        if i == KEYS {
            self.keys = Default::default();
        }
        self.appearance.close_popup();
        self.page = i;
        self.expert_offset = 0;
        self.row = 0;
        self.tab = 0;
        self.path = 0;
        self.popup = None;
        self.confirm = false;
        self.status.clear();
        let (w, h) = self.bounds.get();
        let d = view::tab_size(h);
        let x = i as i32 * d;
        self.offset = self
            .offset
            .min(x)
            .max(x + d - w + 24)
            .clamp(0, view::max_offset(w, h));
    }
    fn path_edit(&mut self, insert: bool) {
        let text = if insert {
            String::new()
        } else {
            self.value(self.row)
                .array()
                .get(self.path)
                .and_then(Value::string)
                .unwrap_or("")
                .into()
        };
        self.edit = Some(Edit {
            row: self.row,
            text,
            replace: false,
            insert,
        });
    }
    fn edit(&mut self, row: usize) {
        self.row = row;
        if self.page == PATHS {
            self.path_edit(false);
            return;
        }
        let v = self.value(row);
        let mut text = v
            .string()
            .map(str::to_owned)
            .unwrap_or_else(|| defaults::description(v));
        if text.eq_ignore_ascii_case("none") {
            text.clear();
        }
        self.edit = Some(Edit {
            row,
            text,
            insert: false,
            replace: true,
        });
    }
    fn accept(&mut self) -> Result<(), String> {
        let Some(edit) = &self.edit else {
            return Ok(());
        };
        let i = edit.row;
        let text = edit.text.trim();
        let f = &self.fields()[i];
        let value = match self.page {
            EXPERT => {
                let n = text
                    .parse::<i16>()
                    .ok()
                    .filter(|v| *v >= 0)
                    .ok_or_else(|| {
                        self.tr(
                            "Enter a distance from 0 to 32767",
                            "Informe uma distância entre 0 e 32767",
                        )
                        .to_owned()
                    })?;
                Value::String(n.to_string())
            }
            PATHS => {
                if text.is_empty() {
                    return Err(self.tr("Enter a directory", "Informe o diretório").into());
                }
                let mut dirs = self.value(i).array().to_vec();
                let path = Value::String(text.into());
                if edit.insert || dirs.is_empty() {
                    self.path = dirs.len();
                    dirs.push(path);
                } else {
                    dirs[self.path] = path;
                }
                Value::Array(dirs)
            }
            page if matches!((page, i), (0 | 11, 1) | (6, 3..) | (12, 0)) => {
                let ms = text
                    .parse::<u16>()
                    .ok()
                    .filter(|v| *v <= 10000 && (page != 12 || *v >= 1))
                    .ok_or(self.tr("Invalid delay in ms", "Atraso em ms inválido"))?;
                Value::String(ms.to_string())
            }
            KEYS => {
                let key = if text.is_empty() { "None" } else { text };
                if !shortcuts::valid(key) {
                    return Err(self
                        .tr(
                            "Invalid or reserved shortcut",
                            "Atalho inválido ou reservado",
                        )
                        .into());
                }
                if let Some(other) = self.fields().iter().find(|other| {
                    other.key != f.key
                        && self
                            .current(other.key)
                            .string()
                            .is_some_and(|s| shortcuts::same(key, s))
                }) {
                    return Err(format!(
                        "{} {}",
                        self.tr("Already used by", "Já usado por"),
                        other.title
                    ));
                }
                Value::String(key.into())
            }
            LOOK => {
                wmaker_wayland::background::parse_color(text)
                    .ok_or(self.tr("Invalid color", "Cor inválida"))?;
                Value::String(text.to_owned())
            }
            _ => Value::String(if text.is_empty() { "None" } else { text }.into()),
        };
        self.set(i, value);
        self.edit = None;
        Ok(())
    }
    fn cycle(&mut self, row: usize, forward: bool) {
        if self.fields().is_empty() {
            return;
        }
        let f = &self.fields()[row];
        if f.choices.is_empty() {
            self.edit(row);
            return;
        }
        let n = f.choices.len();
        let i = f
            .choices
            .iter()
            .position(|s| same(&option(s), self.value(row)))
            .map_or(if forward { 0 } else { n - 1 }, |i| {
                if forward {
                    (i + 1) % n
                } else {
                    (i + n - 1) % n
                }
            });
        self.set(row, option(f.choices[i]));
    }
    fn hit(&self, x: i32, y: i32) -> Option<(Act, Rect)> {
        self.hits
            .borrow()
            .iter()
            .rev()
            .find(|Hit((a, b, w, h), _)| (*a..a + w).contains(&x) && (*b..b + h).contains(&y))
            .map(|Hit(r, act)| (*act, *r))
    }
    fn activate(&mut self, a: Act, r: Rect, x: i32) -> bool {
        if !matches!(a, Act::Close) {
            self.status.clear();
            self.confirm = false;
        }
        self.popup = None;
        match a {
            Act::Key(action) => self.key_click(action, x),
            Act::TestClick => self.test_click(),
            Act::Look(action) => self.look_action(action),
            Act::Page(i) => self.page(i),
            Act::ScrollBar => {
                let (w, h) = self.bounds.get();
                let max = view::max_offset(w, h);
                let bar = view::knob(w, h, self.offset);
                if !(bar.0..bar.0 + bar.2).contains(&x) {
                    self.offset =
                        ((x - r.0 - bar.2 / 2) * max / (r.2 - bar.2).max(1)).clamp(0, max);
                }
                self.drag = Some((x, self.offset));
            }
            Act::Help => {
                self.help = !self.help;
                if let Err(e) = defaults::write_key(
                    "WPrefs",
                    "BalloonHelp".into(),
                    Value::String(if self.help { "YES" } else { "NO" }.into()),
                ) {
                    self.status = e.to_string();
                }
            }
            Act::Revert => self.revert(),
            Act::Reload => self.reload(),
            Act::Save => {
                if let Err(e) = self.save() {
                    self.status = e;
                }
            }
            Act::Close => return self.close(),
            Act::Choose(i) => {
                self.row = i;
                let f = &self.fields()[i];
                if f.choices.is_empty() {
                    self.edit(i);
                } else if f.choices == BOOL {
                    self.set(i, option(if yes(self.value(i)) { "NO" } else { "YES" }));
                } else {
                    self.popup = Some((i, r));
                }
            }
            Act::Edit(i) => self.edit(i),
            Act::Set(i, index) => self.set(i, option(self.fields()[i].choices[index])),
            Act::Path(i) => self.path = i,
            Act::Add => self.path_edit(true),
            Act::Remove | Act::Shift(_) => {
                let mut dirs = self.value(self.row).array().to_vec();
                if self.path < dirs.len() {
                    if let Act::Shift(d) = a {
                        let to = (self.path as i32 + d).clamp(0, dirs.len() as i32 - 1) as usize;
                        dirs.swap(self.path, to);
                        self.path = to;
                    } else {
                        dirs.remove(self.path);
                        self.path = self.path.min(dirs.len().saturating_sub(1));
                    }
                    self.set(self.row, Value::Array(dirs));
                }
            }
            Act::Tab(i) => {
                self.tab = i;
                self.row = if self.page == LOOK { 0 } else { i };
                self.path = 0;
            }
            Act::Adjust(i, d) => {
                let old = self
                    .value(i)
                    .string()
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or_default();
                self.set(
                    i,
                    Value::String(old.saturating_add(d).clamp(0, 32767).to_string()),
                );
            }
            Act::Rows(d) if self.page == EXPERT => self.scroll_expert(d),
            Act::Rows(d) => self.step(d),
        }
        true
    }
    fn expert_rows(&self) -> usize {
        let h = self.bounds.get().1;
        ((h - view::panel_top(h) - 61) / 25).max(1) as usize
    }
    fn scroll_expert(&mut self, d: i32) {
        let n = self.expert_rows();
        self.expert_offset = self
            .expert_offset
            .saturating_add_signed(d as isize)
            .min(self.fields().len().saturating_sub(n));
        self.row = self
            .row
            .clamp(self.expert_offset, self.expert_offset + n - 1);
    }
    fn step(&mut self, d: i32) {
        if self.page == LOOK {
            return;
        }
        if self.page == PATHS {
            let n = self.value(self.row).array().len().max(1);
            self.path = (self.path as i32 + d).rem_euclid(n as i32) as usize;
        } else if !self.fields().is_empty() {
            self.row = (self.row as i32 + d).rem_euclid(self.fields().len() as i32) as usize;
            if self.page == EXPERT {
                self.expert_offset = self
                    .expert_offset
                    .clamp((self.row + 1).saturating_sub(self.expert_rows()), self.row);
            }
        }
    }
}

#[path = "wprefs/first.rs"]
mod first;
#[path = "wprefs/inputs.rs"]
mod inputs;
#[path = "wprefs/other.rs"]
mod other;
impl Application for Preferences {
    fn modifiers(&mut self, ctrl: bool, alt: bool, shift: bool, logo: bool) {
        self.modifiers = [ctrl, alt, shift, logo];
        self.menu.modifiers(self.modifiers);
    }
    fn tick(&mut self) -> bool {
        self.keyboard_tick()
    }
    fn auxiliary(
        &self,
        w: i32,
        h: i32,
        density: i32,
        output_width: i32,
    ) -> Option<client::Auxiliary> {
        if self.page == MENU {
            self.menu
                .auxiliary(&self.font, &self.bold, w, h, density, output_width)
        } else {
            None
        }
    }
    fn tracks_pointer(&self) -> bool {
        true
    }
    fn title(&self) -> String {
        let name = self.pages.get(self.page).map_or(
            self.tr("Window Maker Preferences", "Preferências do Window Maker"),
            |p| p.title,
        );
        if !self.status.is_empty() {
            return self.status.clone();
        }
        format!("{name}{}", if self.dirty() { " *" } else { "" })
    }
    fn draw(&self, w: i32, h: i32, d: i32) -> Strip {
        self.paint(w, h, d)
    }
    fn handle(&mut self, event: Event) -> bool {
        if matches!(event, Event::Close) {
            return self.close();
        }
        let (w, h) = self.bounds.get();
        if self.page == LOOK
            && self.popup.is_none()
            && self.edit.is_none()
            && self.handle_look(event)
        {
            return true;
        }
        if let Event::Motion { x, y } = event {
            self.mouse = (x, y);
            self.move_origin(x, y);
            if let Some(i) = self.slider {
                if let Some((Act::Set(j, k), _)) = self.hit(x, y) {
                    if i == j {
                        self.set(j, option(self.fields()[j].choices[k]));
                    }
                }
                return true;
            }
            if let Some((start, offset)) = self.drag {
                let max = view::max_offset(w, h);
                self.offset = (offset
                    + (x - start) * max / (w - 24 - view::knob(w, h, 0).2).max(1))
                .clamp(0, max);
                return true;
            }
        }
        if matches!(event, Event::Release) {
            self.drag = None;
            self.slider = None;
            self.origin_drag = None;
            if self.page == KEYS {
                self.keys.drag = None;
            }
            if self.page == MENU {
                self.menu.handle(event);
            }
            if self.page == FONTS {
                self.fonts.handle(event, &self.wm, &mut self.changes);
            }
            return true;
        }
        if self.page == KEYS && self.handle_keyboard(event) {
            return true;
        }
        if let Some(edit) = &mut self.edit {
            match event {
                Event::Key(Keysym::Escape) => {
                    self.edit = None;
                    self.status.clear();
                }
                Event::Key(Keysym::Return | Keysym::KP_Enter) => {
                    if let Err(e) = self.accept() {
                        self.status = e
                    }
                }
                Event::Key(key) => {
                    if key == Keysym::BackSpace || key == Keysym::Delete {
                        if edit.replace {
                            edit.text.clear();
                        } else {
                            edit.text.pop();
                        }
                        edit.replace = false;
                    } else if let Some(ch) = key.key_char().filter(|c| !c.is_control()) {
                        if edit.replace {
                            edit.text.clear();
                            edit.replace = false;
                        }
                        if edit.text.len() < 4096 {
                            edit.text.push(ch);
                        }
                    }
                }
                Event::Click { x, y, .. } if (h / 2 + 13..h / 2 + 41).contains(&y) => {
                    if (w / 2..w / 2 + 85).contains(&x) {
                        self.edit = None;
                        self.status.clear();
                    }
                    if (w / 2 + 90..w / 2 + 150).contains(&x) {
                        if let Err(e) = self.accept() {
                            self.status = e;
                        }
                    }
                }
                _ => {}
            }
            return true;
        }
        if let Some((i, _)) = self.popup {
            match event {
                Event::Click { x, y, .. } => {
                    let hit = self.hit(x, y);
                    self.popup = None;
                    if let Some((act @ Act::Set(j, _), r)) = hit {
                        if i == j {
                            self.activate(act, r, x);
                        }
                    }
                }
                Event::Key(Keysym::Up | Keysym::Down) => {
                    self.cycle(i, matches!(event, Event::Key(Keysym::Down)))
                }
                Event::Key(_) => self.popup = None,
                _ => {}
            }
            return true;
        }
        if let Event::Scroll(delta) = event {
            if self.mouse.1 < view::panel_top(h) {
                self.offset = (self.offset + delta.signum() as i32 * view::tab_size(h))
                    .clamp(0, view::max_offset(w, h));
                return true;
            }
        }
        if self.page == MENU && self.menu.handle(event) {
            return true;
        }
        if self.page == FONTS && self.fonts.handle(event, &self.wm, &mut self.changes) {
            self.confirm = false;
            return true;
        }
        match event {
            Event::Click {
                x,
                y,
                button: 0x110,
            } => {
                if let Some((a, r)) = self.hit(x, y) {
                    if self.page == 1 && matches!(a, Act::Choose(10)) && r.1 == 158 {
                        self.origin_drag = Some((x < 181, y < 254));
                        self.move_origin(x, y);
                        return true;
                    }
                    if let Act::Set(i, _) = a {
                        if matches!(
                            (self.page, i),
                            (1, 1 | 9) | (3, 8) | (4, 1) | (8, 6) | (11, 2)
                        ) {
                            self.slider = Some(i);
                        }
                    }
                    return self.activate(a, r, x);
                }
            }
            Event::Key(Keysym::Escape) => return self.close(),
            Event::Key(Keysym::Return | Keysym::KP_Enter) => {
                if let Err(e) = self.save() {
                    self.status = e;
                }
            }
            Event::Key(Keysym::Tab | Keysym::Page_Down) => self.page(if self.page >= START - 1 {
                0
            } else {
                self.page + 1
            }),
            Event::Key(Keysym::ISO_Left_Tab | Keysym::Page_Up) => {
                self.page((self.page + START - 1) % START)
            }
            Event::Key(Keysym::Delete) if self.page == KEYS => self.set(self.row, option("None")),
            Event::Key(Keysym::Up) => self.step(-1),
            Event::Key(Keysym::Down) => self.step(1),
            Event::Key(Keysym::F2) if self.page == PATHS || self.page == KEYS => {
                self.edit(self.row)
            }
            Event::Key(Keysym::Insert) if self.page == PATHS => self.path_edit(true),
            Event::Key(Keysym::Delete) if self.page == PATHS => {
                return self.activate(Act::Remove, (0, 0, 0, 0), 0)
            }
            Event::Key(Keysym::Left | Keysym::Right) if self.page == PATHS => {
                self.row = 1 - self.row;
                self.path = 0;
            }
            Event::Key(Keysym::Left | Keysym::Right | Keysym::space)
                if self.page == LOOK && self.row != 0 => {}
            Event::Key(Keysym::Left) => self.cycle(self.row, false),
            Event::Key(Keysym::Right | Keysym::space) => self.cycle(self.row, true),
            Event::Scroll(delta) if self.page == EXPERT => {
                let n = self.expert_rows() as i32;
                let lines = if self.modifiers[0] {
                    n
                } else if self.modifiers[2] {
                    1
                } else {
                    (n / 3).max(1)
                };
                self.scroll_expert(delta.signum() as i32 * lines);
            }
            Event::Scroll(delta) => self.step(if delta > 0. { 1 } else { -1 }),
            _ => {}
        }
        true
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(arg) = std::env::args().nth(1) {
        match arg.as_str(){
            "--help"|"-h"=>println!("wprefs-wayland\nTab or Page Down switches panels. F2 edits a shortcut. Enter saves. Escape closes."),
            "--version"|"-v"=>println!("wprefs-wayland {VERSION}"),
            _=>return Err("unknown option".into()),
        }
        return Ok(());
    }
    client::run(Preferences::new()?, "org.windowmaker.WPrefs", (W, H), true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_sections_and_settings_are_unique() {
        let mut names = std::collections::HashSet::new();
        let mut strip = Strip::new(48, 48, 0, [0; 3]);
        let pages = pages(false);
        assert_eq!(pages.len(), START);
        assert_eq!(pages[15].fields.len(), 30);
        assert_eq!(pages[LOOK].fields[0].choices, ["100", "125", "150", "200"]);
        for page in &pages {
            assert!(
                strip.xpm(page.icon, 0, 0, (48, 48)).is_some(),
                "{}",
                page.title
            );
            for field in &page.fields {
                assert!(names.insert(field.key), "{}", field.key);
                for value in field.choices {
                    assert!(plist::parse(value).is_some(), "{value}");
                }
            }
        }
        assert!(names.len() >= 130);
        assert_eq!(shortcuts::BINDINGS.len(), 95);
        let mouse = include_str!("../../../../WPrefs.app/MouseSettings.c");
        for (table, indices) in [("button_actions", 2..7), ("wheel_actions", 7..9)] {
            let marker = format!("{table}[] = {{");
            let expected: Vec<_> = mouse
                .split_once(&marker)
                .unwrap()
                .1
                .split_once("};")
                .unwrap()
                .0
                .lines()
                .filter_map(|line| line.split('"').nth(1))
                .collect();
            assert!(!expected.is_empty());
            for field in &pages[12].fields[indices] {
                assert_eq!(field.choices, expected);
            }
        }
    }
    #[test]
    fn expert_distances_and_scrolling() {
        let Ok(mut app) = Preferences::new() else {
            return;
        };
        app.page(EXPERT);
        app.draw(W, H, 1);
        assert_eq!(app.expert_rows(), 8);
        app.scroll_expert(200);
        assert_eq!(app.expert_offset, 22);
        app.scroll_expert(-15);
        app.edit(11);
        app.edit.as_mut().unwrap().text = "-12".into();
        assert!(app.accept().is_err());
        app.edit.as_mut().unwrap().text = "13".into();
        app.accept().unwrap();
        app.activate(Act::Adjust(11, 1), (0, 0, 0, 0), 0);
        assert_eq!(app.value(11).string(), Some("14"));
    }
    #[test]
    fn expert_switch_panel_preserves_custom_image_lists() {
        let mut d = plist::Dictionary::default();
        let key = "SwitchPanelImages";
        d.insert(key.into(), option("(tile.png, background.png, 30, 40)"));
        let toggle = |d: &mut plist::Dictionary, v: &str| {
            apply_settings(d, BTreeMap::from([(key.to_owned(), option(v))]))
        };
        toggle(&mut d, "YES");
        assert_eq!(d.get(key).unwrap().array().len(), 4);
        toggle(&mut d, "NO");
        assert_eq!(d.get(key).unwrap().string(), Some("None"));
        toggle(&mut d, "YES");
        assert!(d.get(key).is_none());
    }

    #[test]
    fn toolbar_reaches_every_section_and_scale_selector() {
        let Ok(mut app) = Preferences::new() else {
            return;
        };
        for (w, h) in [(320, 240), (446, 290), (520, 390)] {
            app.page(0);
            for i in 0..START {
                assert_eq!(app.page, i);
                app.draw(w, h, 1);
                let hits = app.hits.borrow();
                assert!(hits.iter().any(
                    |Hit((x, _, width, _), act)| matches!(act,Act::Page(p) if *p==i)
                        && *x >= 10
                        && x + width <= w - 10
                ));
                assert!(hits.iter().any(|Hit(_, act)| matches!(act, Act::Save)));
                if i == LOOK {
                    assert!(hits.iter().any(|Hit(_, act)| matches!(act, Act::Tab(2))));
                }
                drop(hits);
                app.handle(Event::Key(Keysym::Tab));
            }
        }
    }
    #[test]
    fn revert_is_local_to_panel_and_corners_are_an_array() {
        let Ok(mut app) = Preferences::new() else {
            return;
        };
        app.page(LOOK);
        app.cycle(0, true);
        app.page(11);
        app.set(3, Value::String("example".into()));
        let pending = app.pending();
        assert!(!pending.contains_key("HotTL"));
        assert_eq!(pending["HotCornerActions"].array().len(), 4);
        assert_eq!(
            pending["HotCornerActions"].array()[0].string(),
            Some("example")
        );
        app.revert();
        assert_eq!(app.pending().len(), 1);
        assert!(app.pending().contains_key(scale::KEY));
    }
    #[test]
    fn capture_keeps_modifiers_and_rejects_conflicts() {
        let Ok(mut app) = Preferences::new() else {
            return;
        };
        app.page(KEYS);
        app.keys.selected = true;
        app.capture = true;
        app.modifiers(true, false, true, false);
        app.handle(Event::Key(Keysym::Shift_L));
        assert!(app.capture);
        app.handle(Event::Key(Keysym::F7));
        app.finish_capture();
        assert_eq!(app.value(0).string(), Some("Control+Shift+F7"));
        app.edit(1);
        app.edit.as_mut().unwrap().text = "Ctrl+Shift+F7".into();
        assert!(app.accept().is_err());
    }
}
