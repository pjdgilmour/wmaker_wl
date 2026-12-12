//! WPrefs font chooser, following the layout of WPrefs.app/FontSimple.c.
use ab_glyph::FontArc;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    process::Command,
};
use wmaker_wayland::{
    client::{Event, Keysym},
    plist::Value,
    widgets::{font_size, load_font, Strip},
};

pub const KEYS: &[&str] = &[
    "WindowTitleFont",
    "MenuTitleFont",
    "MenuTextFont",
    "IconTitleFont",
    "ClipTitleFont",
];
const SIZES: &[&str] = &[
    "6", "8", "9", "10", "11", "12", "13", "14", "15", "16", "18", "20", "22", "24", "28", "32",
    "36", "48", "64",
];
const SAMPLE: &str = "The Lazy Fox Jumped Ipsum Foobar 1234 - 56789";
const GRAY: [u8; 3] = [174, 170, 174];
const BLACK: [u8; 3] = [0; 3];
const WHITE: [u8; 3] = [255; 3];

struct Family {
    name: String,
    styles: Vec<String>,
}
fn families() -> Vec<Family> {
    let mut list: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if let Ok(output) = Command::new("fc-list")
        .args(["-f", "%{fontformat}\t%{family[0]}\t%{style[0]}\n"])
        .output()
    {
        for row in String::from_utf8_lossy(&output.stdout).lines() {
            // The compositor reads sfnt faces, so do not offer Type 1 or bitmap fonts.
            let Some(("TrueType" | "CFF", info)) = row.split_once('\t') else {
                continue;
            };
            let Some((name, style)) = info.split_once('\t') else {
                continue;
            };
            if name.is_empty()
                || name.contains([':', ',', '\\'])
                || style.contains([':', ',', '\\'])
            {
                continue;
            }
            list.entry(name.into())
                .or_default()
                .push(if style.is_empty() { "Regular" } else { style }.into());
        }
    }
    for name in ["Sans", "Serif", "Monospace"] {
        list.entry(name.into())
            .or_insert_with(|| vec!["Regular".into(), "Bold".into()]);
    }
    list.into_iter()
        .map(|(name, mut styles)| {
            styles.sort_by_cached_key(|s| {
                (
                    !matches!(s.as_str(), "Regular" | "Normal" | "Book" | "Roman"),
                    s.to_lowercase(),
                )
            });
            styles.dedup();
            Family { name, styles }
        })
        .collect()
}
fn requested_style(pattern: &str) -> &str {
    if let Some(style) = pattern.split(':').find_map(|t| t.strip_prefix("style=")) {
        return style;
    }
    if pattern
        .split(':')
        .any(|t| t.eq_ignore_ascii_case("bold") || t.eq_ignore_ascii_case("weight=bold"))
    {
        "Bold"
    } else {
        "Regular"
    }
}
fn set_size(pattern: &str, px: &str) -> String {
    let mut parts: Vec<_> = pattern
        .split(':')
        .filter(|p| !p.starts_with("size=") && !p.starts_with("pixelsize="))
        .collect();
    let param = format!("pixelsize={px}");
    parts.push(&param);
    parts.join(":")
}

#[derive(Clone, Copy, Default)]
struct Layout {
    w: i32,
    top: i32,
    height: i32,
}
impl Layout {
    fn compact(self) -> bool {
        self.height < 197 || self.w < 460
    }
    fn button(self) -> i32 {
        self.top + if self.compact() { 4 } else { 19 }
    }
    fn sample(self) -> i32 {
        if self.w < 460 {
            150
        } else {
            233
        }
    }
    fn header(self) -> i32 {
        self.top + if self.compact() { 34 } else { 55 }
    }
    fn list(self) -> i32 {
        self.header() + 22
    }
    fn list_h(self) -> i32 {
        (self.top + self.height - self.list() - 10).max(42)
    }
    fn rows(self) -> usize {
        (self.list_h() / 17).max(1) as usize
    }
    fn column(self, col: usize) -> (i32, i32) {
        let x = (self.w - 20) * 12 / 25 + 11;
        let size = self.w - 70;
        match col {
            0 => (11, x - 11),
            1 => (x + 4, size - x - 8),
            _ => (size, 60),
        }
    }
}

pub struct Fonts {
    pt: bool,
    families: Vec<Family>,
    layout: Cell<Layout>,
    first: Cell<Option<[usize; 3]>>,
    cache: RefCell<Option<(String, Option<FontArc>)>>,
    option: usize,
    column: usize,
    popup: bool,
    sample: String,
    typing: bool,
    drag: Option<usize>,
}
type Changes = BTreeMap<String, Value>;
impl Fonts {
    pub fn new(pt: bool) -> Self {
        Self {
            pt,
            families: families(),
            layout: Cell::default(),
            first: Cell::default(),
            cache: RefCell::default(),
            option: 0,
            column: 0,
            popup: false,
            sample: SAMPLE.into(),
            typing: false,
            drag: None,
        }
    }
    pub fn reset(&mut self) {
        self.first.set(None);
        self.popup = false;
        self.typing = false;
        self.drag = None;
    }
    fn pattern<'a>(&self, wm: &'a Value, changes: &'a Changes) -> &'a str {
        let key = KEYS[self.option];
        changes
            .get(key)
            .unwrap_or_else(|| wm.get(key))
            .string()
            .unwrap_or("Sans:pixelsize=12")
    }
    fn selected(&self, pattern: &str) -> [usize; 3] {
        let name = pattern
            .split([':', ','])
            .next()
            .unwrap_or_default()
            .replace(r"\-", "-");
        let family = self
            .families
            .iter()
            .position(|f| f.name.eq_ignore_ascii_case(&name))
            .or_else(|| self.families.iter().position(|f| f.name == "Sans"))
            .unwrap_or(0);
        let style = self.families[family]
            .styles
            .iter()
            .position(|s| s.eq_ignore_ascii_case(requested_style(pattern)))
            .unwrap_or(0);
        let px = font_size(pattern, 12.) as i32;
        let size = SIZES
            .iter()
            .enumerate()
            .min_by_key(|(_, s)| (s.parse::<i32>().unwrap() - px).abs())
            .unwrap()
            .0;
        [family, style, size]
    }
    fn counts(&self, selected: [usize; 3]) -> [usize; 3] {
        [
            self.families.len(),
            self.families[selected[0]].styles.len(),
            SIZES.len(),
        ]
    }
    fn offsets(&self, selected: [usize; 3]) -> [usize; 3] {
        let mut first = self.first.get().unwrap_or(selected);
        let counts = self.counts(selected);
        for col in 0..3 {
            first[col] = first[col].min(counts[col].saturating_sub(self.layout.get().rows()));
        }
        self.first.set(Some(first));
        first
    }
    fn choose(&mut self, col: usize, index: usize, wm: &Value, changes: &mut Changes) {
        let pattern = self.pattern(wm, changes);
        let mut selected = self.selected(pattern);
        if index >= self.counts(selected)[col] {
            return;
        }
        let mut first = self.offsets(selected);
        selected[col] = index;
        let next = if col == 2 {
            set_size(pattern, SIZES[index])
        } else {
            let family = &self.families[selected[0]];
            if col == 0 {
                selected[1] = family
                    .styles
                    .iter()
                    .position(|s| s.eq_ignore_ascii_case(requested_style(pattern)))
                    .unwrap_or(0);
                first[1] = selected[1];
            }
            let name = family.name.replace('-', r"\-");
            let style = &family.styles[selected[1]];
            let attr = if matches!(name.as_str(), "Monospace" | "Serif" | "Sans") && style == "Bold"
            {
                "bold".into()
            } else {
                format!("style={style}")
            };
            format!("{name}:{attr}:pixelsize={}", font_size(pattern, 12.))
        };
        first[col] = first[col]
            .min(index)
            .max((index + 1).saturating_sub(self.layout.get().rows()));
        self.first.set(Some(first));
        let key = KEYS[self.option];
        if wm.get(key).string() == Some(next.as_str()) {
            changes.remove(key);
        } else {
            changes.insert(key.into(), Value::String(next));
        }
    }
    fn scroll(&mut self, col: usize, y: i32, wm: &Value, changes: &Changes) {
        let l = self.layout.get();
        let selected = self.selected(self.pattern(wm, changes));
        let count = self.counts(selected)[col];
        let mut first = self.offsets(selected);
        let range = count.saturating_sub(l.rows());
        let track = (l.list_h() - 36).max(1);
        first[col] = ((y - l.list()).clamp(0, track) as usize * range) / (track as usize);
        self.first.set(Some(first));
    }
    pub fn handle(&mut self, event: Event, wm: &Value, changes: &mut Changes) -> bool {
        let l = self.layout.get();
        match event {
            Event::Motion { x, y } => {
                if let Some(col) = self.drag {
                    self.scroll(col, y, wm, changes);
                } else if (l.list()..l.list() + l.list_h()).contains(&y) {
                    for c in 0..3 {
                        let (left, width) = l.column(c);
                        if (left..left + width).contains(&x) {
                            self.column = c;
                        }
                    }
                }
            }
            Event::Release => self.drag = None,
            Event::Scroll(delta) => {
                let sel = self.selected(self.pattern(wm, changes));
                let mut first = self.offsets(sel);
                first[self.column] =
                    first[self.column].saturating_add_signed(if delta > 0. { 2 } else { -2 });
                self.first.set(Some(first));
            }
            Event::Click {
                x,
                y,
                button: 0x110,
            } => {
                self.typing = false;
                if self.popup {
                    self.popup = false;
                    if (11..141).contains(&x) && y >= l.button() {
                        let i = ((y - l.button()) / 20) as usize;
                        if i < KEYS.len() {
                            self.option = i;
                            self.reset();
                            return true;
                        }
                    }
                }
                if !(l.top..l.top + l.height).contains(&y) {
                    return false;
                }
                if (l.button()..l.button() + 20).contains(&y) && (11..141).contains(&x) {
                    self.popup = true;
                    return true;
                }
                if y < l.header() && x >= l.sample() {
                    self.typing = true;
                    return true;
                }
                if !(l.list()..l.list() + l.list_h()).contains(&y) {
                    return true;
                }
                let sel = self.selected(self.pattern(wm, changes));
                let mut first = self.offsets(sel);
                for col in 0..3 {
                    let (left, width) = l.column(col);
                    if !(left..left + width).contains(&x) {
                        continue;
                    }
                    self.column = col;
                    if x - left < 20 {
                        let bottom = l.list() + l.list_h();
                        if y >= bottom - 36 {
                            first[col] = first[col].saturating_add_signed(if y < bottom - 18 {
                                -1
                            } else {
                                1
                            });
                            self.first.set(Some(first));
                        } else {
                            self.drag = Some(col);
                            self.scroll(col, y, wm, changes);
                        }
                    } else {
                        let row = ((y - l.list()) / 17) as usize;
                        if row < l.rows() {
                            self.choose(col, first[col] + row, wm, changes);
                        }
                    }
                    break;
                }
            }
            Event::Key(k) if self.typing => match k {
                Keysym::Return | Keysym::Escape | Keysym::KP_Enter => self.typing = false,
                Keysym::BackSpace => {
                    self.sample.pop();
                }
                Keysym::Delete => self.sample.clear(),
                _ => {
                    if let Some(c) = k
                        .key_char()
                        .filter(|c| !c.is_control() && self.sample.len() < 512)
                    {
                        self.sample.push(c);
                    }
                }
            },
            Event::Key(k) if self.popup => {
                match k {
                    Keysym::Up => self.option = (self.option + KEYS.len() - 1) % KEYS.len(),
                    Keysym::Down => self.option = (self.option + 1) % KEYS.len(),
                    _ => self.popup = false,
                }
                self.first.set(None);
            }
            Event::Key(Keysym::Left) => self.column = self.column.saturating_sub(1),
            Event::Key(Keysym::Right) => self.column = (self.column + 1).min(2),
            Event::Key(k @ (Keysym::Up | Keysym::Down)) => {
                let index = self.selected(self.pattern(wm, changes))[self.column];
                self.choose(
                    self.column,
                    index.saturating_add_signed(if k == Keysym::Down { 1 } else { -1 }),
                    wm,
                    changes,
                );
            }
            _ => return false,
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        s: &mut Strip,
        font: &FontArc,
        bold: &FontArc,
        w: i32,
        top: i32,
        height: i32,
        wm: &Value,
        changes: &Changes,
    ) {
        let l = Layout { w, top, height };
        self.layout.set(l);
        let labels = if self.pt {
            [
                "Título da janela",
                "Título do menu",
                "Texto do menu",
                "Título do ícone",
                "Título do Clip",
            ]
        } else {
            [
                "Window Title",
                "Menu Title",
                "Menu Text",
                "Icon Title",
                "Clip Title",
            ]
        };
        let headers = if self.pt {
            ["Família", "Estilo", "Tam."]
        } else {
            ["Family", "Style", "Size"]
        };
        s.bevel(11, l.button(), 130, 20, GRAY);
        s.label(
            font,
            labels[self.option],
            (16, l.button() - 1),
            107,
            BLACK,
            false,
        );
        s.bevel(126, l.button() + 6, 10, 7, GRAY);
        if l.sample() > 150 {
            s.label(
                font,
                if self.pt { "Amostra" } else { "Sample Text" },
                (152, l.button() - 1),
                77,
                BLACK,
                true,
            );
        }
        let x = l.sample();
        let y = top + if l.compact() { 1 } else { 7 };
        let h = if l.compact() { 28 } else { 40 };
        s.rect(x, y, w - 11 - x, h, [80; 3]);
        s.rect(x + 2, y + 2, w - 13 - x, h - 2, WHITE);
        let pattern = self.pattern(wm, changes);
        let mut cache = self.cache.borrow_mut();
        if !cache.as_ref().is_some_and(|(p, _)| p == pattern) {
            *cache = Some((pattern.into(), load_font(pattern)));
        }
        let preview = cache.as_ref().and_then(|(_, f)| f.as_ref()).unwrap_or(font);
        let px = font_size(pattern, 12.).min((h - 6) as f32 / 1.3);
        let sample = if self.typing {
            let i = self
                .sample
                .char_indices()
                .rev()
                .nth(((w - x - 18) as f32 / px) as usize)
                .map_or(0, |(i, _)| i);
            format!("{}▏", &self.sample[i..])
        } else {
            self.sample.clone()
        };
        s.label_px(
            preview,
            &sample,
            (x + 9, y + h / 2 - (px * 0.6) as i32),
            w - x - 23,
            BLACK,
            false,
            px,
        );
        let sel = self.selected(pattern);
        let first = self.offsets(sel);
        let counts = self.counts(sel);
        for col in 0..3 {
            let (left, width) = l.column(col);
            let y = l.list();
            let h = l.list_h();
            s.rect(left, l.header(), width, 20, WHITE);
            s.rect(left, l.header(), width - 1, 19, BLACK);
            s.rect(left + 2, l.header() + 2, width - 3, 16, [84, 86, 84]);
            s.label_px(
                bold,
                headers[col],
                (left, l.header() + 2),
                width,
                WHITE,
                true,
                12.,
            );
            s.rect(left, y, width, h, WHITE);
            s.rect(left, y, width - 1, h - 1, BLACK);
            s.rect(left + 2, y + 2, width - 3, h - 3, GRAY);
            let track = h - 36;
            s.rect(left + 1, y + 1, 19, h - 2, [81; 3]);
            if counts[col] > l.rows() {
                let thumb = (track * l.rows() as i32 / counts[col] as i32).clamp(6, track);
                let offset = (track - thumb) * first[col] as i32 / (counts[col] - l.rows()) as i32;
                s.bevel(left + 2, y + 1 + offset, 17, thumb, GRAY);
                for (i, dir) in [(0, 1), (1, -1)] {
                    let base = y + h - 35 + i * 17;
                    s.bevel(left + 2, base, 17, 17, GRAY);
                    for j in 0..5 {
                        s.rect(left + 10 - j, base + 8 + dir * (j - 2), j * 2 + 1, 1, BLACK);
                    }
                }
            }
            for visible in 0..l.rows().min(counts[col] - first[col]) {
                let i = first[col] + visible;
                let row = y + 1 + 17 * visible as i32;
                let label = match col {
                    0 => &self.families[i].name,
                    1 => &self.families[sel[0]].styles[i],
                    _ => SIZES[i],
                };
                if i == sel[col] {
                    s.rect(left + 20, row, width - 21, 17, WHITE);
                }
                s.label_px(
                    font,
                    label,
                    (left + 23, row + 2),
                    width - 25,
                    BLACK,
                    false,
                    11.,
                );
            }
        }
        if self.popup {
            for (i, label) in labels.iter().enumerate() {
                let y = l.button() + 20 * i as i32;
                s.bevel(11, y, 130, 20, if i == self.option { WHITE } else { GRAY });
                s.label(font, label, (16, y - 1), 120, BLACK, false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn size_edit_keeps_family_style_and_unrelated_font_properties() {
        assert_eq!(
            set_size("Sans:bold:antialias=true:pixelsize=14", "11"),
            "Sans:bold:antialias=true:pixelsize=11"
        );
        assert_eq!(requested_style("Sans:bold:pixelsize=12"), "Bold");
        assert_eq!(
            requested_style("Sans:style=Bold Italic:size=11"),
            "Bold Italic"
        );
    }

    #[test]
    fn selector_and_scrollbar_use_logical_coordinates() {
        let mut app = Fonts::new(true);
        let wm = wmaker_wayland::plist::parse(include_str!(
            "../../../../../WindowMaker/Defaults/WindowMaker.in"
        ))
        .unwrap();
        let mut changes = BTreeMap::new();
        let click = |x, y| Event::Click {
            x,
            y,
            button: 0x110,
        };
        for (w, top, height) in [(520, 108, 230), (320, 55, 133)] {
            let l = Layout { w, top, height };
            app.layout.set(l);
            app.reset();
            app.handle(click(30, l.button() + 2), &wm, &mut changes);
            app.handle(click(30, l.button() + 81), &wm, &mut changes);
            assert_eq!(app.option, 4);
            let (x, _) = l.column(2);
            app.handle(Event::Motion { x, y: l.list() + 5 }, &wm, &mut changes);
            app.handle(Event::Scroll(-1.), &wm, &mut changes);
            assert!(changes.is_empty());
            app.handle(click(x + 34, l.list() + 5), &wm, &mut changes);
            assert_eq!(changes[KEYS[4]].string(), Some("Sans:bold:pixelsize=8"));
            changes.clear();
        }
    }

    #[test]
    fn selecting_font_size_affects_only_the_current_target() {
        let mut app = Fonts::new(false);
        let wm = wmaker_wayland::plist::parse(include_str!(
            "../../../../../WindowMaker/Defaults/WindowMaker.in"
        ))
        .unwrap();
        let mut changes = BTreeMap::new();
        app.layout.set(Layout {
            w: 520,
            top: 108,
            height: 230,
        });
        app.choose(2, 9, &wm, &mut changes);
        assert_eq!(changes[KEYS[0]].string(), Some("Sans:bold:pixelsize=16"));
        app.choose(2, 5, &wm, &mut changes);
        assert!(changes.is_empty());
        app.option = 4;
        app.reset();
        app.choose(2, 4, &wm, &mut changes);
        assert_eq!(changes[KEYS[4]].string(), Some("Sans:bold:pixelsize=11"));
        assert_eq!(changes.len(), 1);
    }
}
