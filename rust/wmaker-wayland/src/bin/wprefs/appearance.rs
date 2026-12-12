//! WPrefs.app/Appearance.c. The list selection is independent of the
//! texture assigned to each part of the preview.
use super::*;
use std::time::Instant;
use wmaker_wayland::background::{parse_color, Background};
#[path = "appearance_art.rs"]
mod art;

const GRAY: [u8; 3] = [174, 170, 174];
const BLACK: [u8; 3] = [0; 3];
const WHITE: [u8; 3] = [255; 3];
pub(super) const COLOR: usize = 9;
const STYLE: usize = 24;
const ALIGN: usize = 25;
const SAMPLES: [&str; 24] = [
    "black", "#292929", "#525252", "#848484", "#adadad", "#d6d6d6", "white", "#d6d68c", "#d6a57b",
    "#8cd68c", "#8cd6ce", "#d68c8c", "#8c9cd6", "#bd86d6", "#d68cbd", "#d64a4a", "#4a5ad6",
    "#4ad6ce", "#4ad65a", "#ced64a", "#d6844a", "#8ad631", "#ce29c6", "#ce2973",
];
const AREAS: [Rect; 7] = [
    (30, 10, 190, 20),
    (30, 40, 190, 20),
    (30, 70, 190, 20),
    (30, 100, 190, 9),
    (30, 120, 90, 20),
    (30, 140, 90, 80),
    (155, 130, 64, 64),
];
const DEFAULTS: [&str; 8] = [
    "black", "gray", "#616161", "gray", "black", "gray", "gray", "black",
];
const INK: [&str; 15] = [
    "white", "black", "white", "white", "black", "#616161", "white", "black", "black", "black",
    "white", "white", "black", "black", "#454045",
];
const NAMES: [&str; 8] = [
    "Focused",
    "Unfocused",
    "Owner of Focused",
    "Resizebar",
    "Menu Title",
    "Menu Item",
    "Icon",
    "Background",
];
const NOMES: [&str; 8] = [
    "Ativa",
    "Inativa",
    "Janela mãe",
    "Barra inferior",
    "Título do menu",
    "Item de menu",
    "Ícone",
    "Fundo",
];
struct Entry {
    title: String,
    value: Value,
    path: String,
}
#[derive(Clone, Copy)]
pub(super) enum Action {
    Popup,
    Target(usize),
    Row(usize),
    Scroll(isize),
    New,
    Edit,
    Delete,
    Well(usize),
    Dialog(texture_panel::Action),
}
pub(super) struct Appearance {
    entries: Vec<Entry>,
    assigned: [usize; 8],
    selected: usize,
    first: usize,
    visible: Cell<usize>,
    target: [usize; 2],
    popup: bool,
    last: Option<(usize, Instant)>,
    samples: [String; 24],
    well: Option<usize>,
    library_dirty: bool,
    colors_dirty: bool,
    pub(super) panel: Option<texture_panel::Panel>,
}
impl Appearance {
    pub(super) fn load(wm: &Value, pt: bool) -> Self {
        let ud = defaults::read("WPrefs").unwrap_or_default();
        let mut entries = Vec::new();
        for (i, key) in [
            "FTitleBack",
            "UTitleBack",
            "PTitleBack",
            "ResizebarBack",
            "MenuTitleBack",
            "MenuTextBack",
            "IconBack",
            "WorkspaceBack",
        ]
        .iter()
        .enumerate()
        {
            let value = wm.get(key);
            entries.push(Entry {
                title: format!("[{}]", if pt { NOMES[i] } else { NAMES[i] }),
                value: if value.array().is_empty() {
                    Value::Array(vec![option("solid"), Value::String(DEFAULTS[i].into())])
                } else {
                    value.clone()
                },
                path: String::new(),
            });
        }
        for item in ud.get("TextureList").array() {
            if let [Value::String(title), value @ Value::Array(_), Value::String(path)] =
                item.array()
            {
                entries.push(Entry {
                    title: title.clone(),
                    value: value.clone(),
                    path: path.clone(),
                });
            }
        }
        let samples = std::array::from_fn(|i| {
            ud.get("ColorList")
                .array()
                .get(i)
                .and_then(Value::string)
                .filter(|c| parse_color(c).is_some())
                .unwrap_or(SAMPLES[i])
                .to_owned()
        });
        Self {
            entries,
            assigned: std::array::from_fn(|i| i),
            selected: 0,
            first: 0,
            visible: Cell::new(4),
            target: [0; 2],
            popup: false,
            last: None,
            samples,
            well: None,
            library_dirty: false,
            colors_dirty: false,
            panel: None,
        }
    }
    pub(super) fn close_popup(&mut self) {
        self.popup = false;
        self.last = None;
        self.well = None;
    }
    pub(super) fn dirty(&self) -> bool {
        self.library_dirty || self.colors_dirty || self.panel.is_some()
    }
    pub(super) fn save_library(&mut self) -> Result<(), String> {
        let mut updates = vec![];
        if self.library_dirty {
            let values = self.entries[8..]
                .iter()
                .map(|e| {
                    Value::Array(vec![
                        Value::String(e.title.clone()),
                        e.value.clone(),
                        Value::String(e.path.clone()),
                    ])
                })
                .collect();
            updates.push(("TextureList".into(), Value::Array(values)));
        }
        if self.colors_dirty {
            updates.push((
                "ColorList".into(),
                Value::Array(self.samples.iter().cloned().map(Value::String).collect()),
            ));
        }
        if !updates.is_empty() {
            defaults::update("WPrefs", &updates).map_err(|e| e.to_string())?;
            self.library_dirty = false;
            self.colors_dirty = false;
        }
        Ok(())
    }
    fn reposition(&mut self) {
        self.selected = self.assigned[self.target[0]];
        self.first = self
            .selected
            .saturating_sub(2)
            .min(self.entries.len().saturating_sub(self.visible.get()));
    }
    fn texture(&self, i: usize) -> &Value {
        &self.entries[self.assigned[i]].value
    }
}
impl Preferences {
    pub(super) fn look_action(&mut self, a: Action) {
        use Action::*;
        let state = &mut self.appearance;
        state.popup = false;
        match a {
            Popup => state.popup = true,
            Target(i) => {
                state.target[self.tab] = i;
                state.last = None;
                if self.tab == 0 {
                    state.reposition();
                }
            }
            Scroll(d) => {
                state.first = state
                    .first
                    .saturating_add_signed(d)
                    .min(state.entries.len().saturating_sub(state.visible.get()))
            }
            Row(i) => {
                let double = state.last.take().is_some_and(|(j, t)| {
                    i == j
                        && t.elapsed().as_millis()
                            <= self
                                .wm
                                .get("DoubleClickTime")
                                .string()
                                .and_then(|s| s.parse().ok())
                                .unwrap_or(250)
                });
                state.selected = i;
                if double {
                    let part = state.target[0];
                    state.assigned[part] = i;
                    let value = state.texture(part).clone();
                    self.set(1 + part, value);
                } else {
                    state.last = Some((i, Instant::now()));
                }
            }
            New | Edit => {
                let entry = &state.entries[state.selected];
                let editing = matches!(a, Edit);
                state.panel = Some(texture_panel::Panel::new(
                    editing.then_some((state.selected, entry.title.as_str(), &entry.value)),
                    self.pt,
                ));
            }
            Delete if state.selected >= 8 => {
                let index = state.selected;
                state.entries.remove(index);
                state.library_dirty = true;
                let mut restore = Vec::new();
                for (i, j) in state.assigned.iter_mut().enumerate() {
                    if *j == index {
                        *j = i;
                        restore.push((1 + i, state.entries[i].value.clone()));
                    } else if *j > index {
                        *j -= 1;
                    }
                }
                state.last = None;
                state.reposition();
                for (i, v) in restore {
                    self.set(i, v);
                }
            }
            Delete => {}
            Well(i) => state.well = Some(i),
            Dialog(act) => self.dialog_action(act),
        }
    }
    pub(super) fn finish_texture(&mut self, index: Option<usize>, title: String, value: Value) {
        let state = &mut self.appearance;
        state.panel = None;
        if let Some(index) = index {
            state.entries[index] = Entry {
                title,
                value: value.clone(),
                path: String::new(),
            };
            state.library_dirty |= index >= 8;
            state.reposition();
            let assigned = state.assigned;
            for (i, j) in assigned.into_iter().enumerate() {
                if j == index {
                    self.set(i + 1, value.clone());
                }
            }
        } else {
            state.entries.push(Entry {
                title,
                value,
                path: String::new(),
            });
            state.library_dirty = true;
            state.first = state.entries.len().saturating_sub(state.visible.get());
        }
    }
    fn ink(&self, i: usize) -> [u8; 3] {
        self.value(COLOR + i)
            .string()
            .and_then(parse_color)
            .or_else(|| parse_color(INK[i]))
            .unwrap_or(BLACK)
    }
    fn well_color(&self, i: usize) -> String {
        if i == 0 {
            let j = self.appearance.target[1];
            self.value(COLOR + j).string().unwrap_or(INK[j]).into()
        } else {
            self.appearance.samples[i - 1].clone()
        }
    }
    pub(super) fn handle_look(&mut self, event: Event) -> bool {
        if self.appearance.panel.is_some() {
            return self.handle_dialog(event);
        }
        if self.appearance.popup {
            match event {
                Event::Click { x, y, .. } => {
                    self.appearance.popup = false;
                    if let Some((Act::Look(Action::Target(i)), _)) = self.hit(x, y) {
                        self.look_action(Action::Target(i));
                    }
                }
                Event::Key(k) if k == Keysym::Up || k == Keysym::Down => {
                    let len = [8, 15][self.tab];
                    let i = self.appearance.target[self.tab];
                    self.look_action(Action::Target(
                        (i + if k == Keysym::Up { len - 1 } else { 1 }) % len,
                    ));
                    self.appearance.popup = true;
                }
                Event::Key(_) => self.appearance.popup = false,
                _ => {}
            }
            return true;
        }
        // The generic list's arrow keys must never change the hidden scale
        // field on Texture or Color, nor bypass double-click assignment.
        if matches!(
            event,
            Event::Key(Keysym::Left | Keysym::Right | Keysym::space)
        ) && self.tab != 2
        {
            return true;
        }
        if let Event::Scroll(d) = event {
            if self.tab == 0 && self.mouse.1 >= view::panel_top(self.bounds.get().1) {
                self.look_action(Action::Scroll(d.signum() as isize));
                return true;
            }
        }
        if matches!(event, Event::Release) {
            if let Some(src) = self.appearance.well.take() {
                if let Some((Act::Look(Action::Well(dst)), _)) =
                    self.hit(self.mouse.0, self.mouse.1)
                {
                    if src == dst {
                        self.appearance.panel =
                            Some(texture_panel::Panel::color(dst, self.well_color(dst)));
                    } else {
                        self.set_well(dst, self.well_color(src));
                    }
                }
                return true;
            }
        }
        if let Event::Click { x, y, .. } = event {
            self.mouse = (x, y);
        }
        false
    }
    pub(super) fn set_well(&mut self, i: usize, color: String) {
        if i == 0 {
            self.set(COLOR + self.appearance.target[1], Value::String(color));
        } else {
            self.appearance.samples[i - 1] = color;
            self.appearance.colors_dirty = true;
        }
    }

    fn preview(&self, canvas: &mut Strip, x: i32, y: i32, h: i32) {
        let a = &self.appearance;
        let texture = |i, w, h, relief| {
            Background::preview_with_defaults(a.texture(i), w, h, relief, &self.wm)
        };
        let mut s = texture(7, 240, h, 0).unwrap_or_else(|| Strip::new(240, h, 0, BLACK));
        let style = self
            .value(STYLE)
            .string()
            .unwrap_or("normal")
            .to_lowercase();
        let align = self
            .value(ALIGN)
            .string()
            .unwrap_or("center")
            .to_lowercase();
        for (i, (l, t, w, height)) in AREAS.into_iter().enumerate() {
            let (relief, count) = match i {
                3 => (-1, 1),
                5 if style == "singletexture" => (-2, 1),
                5 if style == "flat" => (2, 1),
                5 => (2, 4),
                6 if a
                    .texture(i)
                    .array()
                    .first()
                    .and_then(Value::string)
                    .is_some_and(|k| k.to_ascii_lowercase().ends_with("pixmap")) =>
                {
                    (0, 1)
                }
                6 => (3, 1),
                _ => (2, 1),
            };
            if let Some(sample) = texture(i, w, height / count, relief) {
                for j in 0..count {
                    s.sample_at(&sample, l, t + j * height / count);
                }
            }
            if self.tab == 0 {
                self.zone(
                    (x + l, y + t, w, height.min(h - t)),
                    Act::Look(Action::Target(i)),
                );
            }
        }
        for (i, label) in [
            self.tr("Focused Window", "Janela ativa"),
            self.tr("Unfocused Window", "Janela inativa"),
            self.tr("Owner of Focused Window", "Janela mãe da janela ativa"),
            self.tr("Menu Title", "Título do menu"),
            self.tr("Normal Item", "Item normal"),
            self.tr("Disabled Item", "Desativado"),
            self.tr("Highlighted", "Selecionado"),
            self.tr("Normal Item", "Item normal"),
        ]
        .into_iter()
        .enumerate()
        {
            let (top, width, ink) = match i {
                0..=2 => (10 + 30 * i as i32, 190, i),
                3..=5 => (120 + 20 * (i - 3) as i32, 90, i),
                6 => (180, 90, 7),
                _ => (200, 90, 4),
            };
            if i == 6 {
                s.rect(31, top + 1, 88, 17, self.ink(6));
            }
            let font = if i < 4 { &self.bold } else { &self.font };
            let dx = if i < 3 && align == "right" {
                (width - 5 - wmaker_wayland::widgets::text_width(font, label, 11.)).max(4)
            } else {
                4
            };
            s.label_px(
                font,
                label,
                (30 + dx, top + 3),
                width - dx - 4,
                self.ink(ink),
                i < 3 && align == "center",
                if i == 3 && self.pt { 10. } else { 11. },
            );
            if self.tab == 1 {
                self.zone(
                    (x + 30, y + top, width, 20.min(h - top)),
                    Act::Look(Action::Target(if i == 7 { 4 } else { i })),
                );
            }
        }
        if self.tab == 1 {
            let dest = a.target[1];
            self.zone((x + 155, y + 130, 64, 64), Act::Look(Action::Target(11)));
            if (11..=12).contains(&dest) {
                s.rect(156, 131, 62, 15, self.ink(12));
                s.label_px(
                    &self.bold,
                    "Window",
                    (157, 131),
                    60,
                    self.ink(11),
                    true,
                    10.,
                );
            } else if dest >= 13 {
                s.label_px(&self.bold, "1", (159, 134), 52, self.ink(dest), false, 16.);
                s.label_px(
                    &self.bold,
                    "Clip",
                    (158, 174),
                    58,
                    self.ink(dest),
                    false,
                    12.,
                );
            }
        }
        let hand = match self.tab {
            0 => [
                (5, 10),
                (5, 40),
                (5, 70),
                (5, 100),
                (5, 120),
                (5, 160),
                (130, 150),
                (-22, -21),
            ][a.target[0]],
            1 => match a.target[1] {
                i @ 0..=2 => (5, 10 + i as i32 * 30),
                i @ 3..=6 => (5, 120 + (i as i32 - 3) * 20),
                7 => (5, 180),
                11..=14 => (130, 132),
                _ => (-22, -21),
            },
            _ => (-22, -21),
        };
        s.xpm(art::HAND, hand.0, hand.1, (22, 21));
        canvas.sample_at(&s, x, y);
        self.frame(canvas, (x - 1, y - 1, 241, h + 1), "");
    }
    pub(super) fn look(&self, s: &mut Strip, (x, y, w, h): Rect) {
        let a = &self.appearance;
        if w >= 495 && h >= 205 {
            self.preview(s, x + 4, y + 6, 213);
        }
        let left = x + w - 243;
        let top = y + 25;
        let height = h - 25;
        self.frame(s, (left, top, 242, height), "");
        for (i, (dx, width, label)) in [
            (10, 62, self.tr("Texture", "Textura")),
            (72, 48, self.tr("Color", "Cor")),
            (120, 64, self.tr("Options", "Opções")),
        ]
        .into_iter()
        .enumerate()
        {
            let l = left + dx;
            s.bevel(
                l,
                top - 19,
                width,
                20,
                if i == self.tab { GRAY } else { [145; 3] },
            );
            if i == self.tab {
                s.rect(l + 2, top - 2, width - 4, 4, GRAY);
            }
            self.text(s, (l + 2, top - 19, width - 4, 20), label, true);
            self.zone((l, top - 19, width, 20), Act::Tab(i));
        }
        if self.tab == 2 {
            let compact = height < 181;
            let by = top + if compact { 3 } else { 12 };
            let ty = by + if compact { 63 } else { 90 };
            if !compact {
                self.frame(s, (left + 14, by, 215, 80), self.fields()[STYLE].title);
            }
            for (i, icon) in [
                panels::icon!("msty1"),
                panels::icon!("msty2"),
                panels::icon!("msty3"),
            ]
            .into_iter()
            .enumerate()
            {
                let l = left + 29 + i as i32 * 65;
                let t = by + if compact { 1 } else { 15 };
                let selected = self
                    .value(STYLE)
                    .string()
                    .unwrap_or("normal")
                    .eq_ignore_ascii_case(self.fields()[STYLE].choices[i]);
                self.button(s, (l, t, 54, 54), "", Act::Set(STYLE, i), selected);
                s.xpm(icon, l + 7, t + 7, (40, 40));
            }
            if !compact {
                self.frame(s, (left + 14, ty, 110, 75), self.fields()[ALIGN].title);
            }
            for (i, title) in [
                self.tr("Left", "Esquerda"),
                self.tr("Center", "Centro"),
                self.tr("Right", "Direita"),
            ]
            .into_iter()
            .enumerate()
            {
                self.radio(
                    s,
                    (
                        left + 24,
                        ty + if compact { 0 } else { 12 } + i as i32 * 19,
                        92,
                        18,
                    ),
                    ALIGN,
                    i,
                    title,
                );
            }
            self.frame(s, (left + 133, ty, 97, 55), self.tr("Scale", "Escala"));
            self.control(s, (left + 141, ty + 18, 81, 21), 0);
            return;
        }
        let target = if self.tab == 0 {
            1 + a.target[0]
        } else {
            COLOR + a.target[1]
        };
        self.button(
            s,
            (left + 7, top + 7, 228, 20),
            "",
            Act::Look(Action::Popup),
            false,
        );
        self.text(
            s,
            (left + 11, top + 7, 205, 20),
            self.fields()[target].title,
            false,
        );
        s.bevel(left + 218, top + 13, 11, 7, GRAY);
        if self.tab == 1 {
            let size = 22.min((height - 34) / 6);
            for i in 0..=24 {
                let r = if i == 0 {
                    (left + 30, top + (height - 15) / 2, 65, 50)
                } else {
                    (
                        left + 134 + (i - 1) % 4 * size,
                        top + 32 + (height - 32 - 6 * size) / 2 + (i - 1) / 4 * size,
                        size,
                        size,
                    )
                };
                let (x, y, w, h) = r;
                let v = parse_color(&self.well_color(i as usize)).unwrap_or(BLACK);
                s.bevel(x, y, w, h, GRAY);
                let b = if i == 0 { 5 } else { 2 };
                s.rect(x + b, y + b, w - b * 2, h - b * 2, v);
                self.zone(r, Act::Look(Action::Well(i as usize)));
            }
            return;
        }
        let step = ((height - 35) / 4).min(39);
        for (i, (icon, name, action)) in [
            (
                panels::icon!("tnew"),
                self.tr("New", "Nova"),
                Some(Action::New),
            ),
            (
                panels::icon!("textr"),
                self.tr("Extract...", "Extrair..."),
                None,
            ),
            (
                panels::icon!("tedit"),
                self.tr("Edit", "Editar"),
                Some(Action::Edit),
            ),
            (
                panels::icon!("tdel"),
                self.tr("Delete", "Apagar"),
                (a.selected >= 8).then_some(Action::Delete),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let t = top + 33 + i as i32 * step;
            let l = left + 7;
            s.bevel(l, t, 57, step, GRAY);
            if let Some(action) = action {
                self.zone((l, t, 57, step), Act::Look(action));
            }
            if step >= 34 {
                s.xpm(icon, l + 15, t + 1, (27, 23));
            }
            s.label_px(
                &self.font,
                name,
                (l + 2, t + step - 15),
                53,
                if action.is_some() { BLACK } else { [100; 3] },
                true,
                10.,
            );
        }
        let (x, y, height) = (left + 70, top + 33, step * 4 - 1);
        let n = (height / 35) as usize;
        a.visible.set(n);
        let first = a.first.min(a.entries.len().saturating_sub(n));
        self.frame(s, (x, y, 165, height), "");
        for (dy, dir, title) in [(height - 35, -1, "▲"), (height - 18, 1, "▼")] {
            self.button(
                s,
                (x + 2, y + dy, 17, 17),
                title,
                Act::Look(Action::Scroll(dir)),
                false,
            );
        }
        s.rect(x + 2, y + 2, 17, height - 37, [81; 3]);
        let track = height - 37;
        let thumb = (track * n as i32 / a.entries.len() as i32).max(8);
        s.bevel(
            x + 2,
            y + 2 + (track - thumb) * first as i32 / (a.entries.len() - n) as i32,
            17,
            thumb,
            GRAY,
        );
        for (j, e) in a.entries.iter().enumerate().skip(first).take(n) {
            let (l, t) = (x + 20, y + 2 + 35 * (j - first) as i32);
            if j == a.selected {
                s.rect(l, t, 144, 35, WHITE);
            }
            self.zone((l, t, 144, 35), Act::Look(Action::Row(j)));
            if let Some(sample) = Background::preview_with_defaults(&e.value, 40, 24, 0, &self.wm) {
                s.sample_at(&sample, l + 5, t + 5);
            }
            if a.assigned.contains(&j) {
                s.xpm(
                    if a.assigned[a.target[0]] == j {
                        art::BLUELED
                    } else {
                        art::BLUELED2
                    },
                    l + 50,
                    t + 6,
                    (8, 8),
                );
            }
            s.label_px(&self.bold, &e.title, (l + 62, t + 2), 81, BLACK, false, 11.);
            s.label_px(
                &self.font,
                &defaults::description(&e.value),
                (l + 54, t + 18),
                89,
                BLACK,
                false,
                10.,
            );
        }
    }
    pub(super) fn look_overlay(&self, s: &mut Strip, w: i32, h: i32) {
        if let Some(panel) = &self.appearance.panel {
            self.hits.borrow_mut().clear();
            self.draw_dialog(panel, s, w, h);
        } else if self.appearance.popup {
            let (first, n) = if self.tab == 0 { (1, 8) } else { (COLOR, 15) };
            let step = ((h - 2) / n).min(21);
            let y = (view::panel_top(h) + 36).min(h - step * n - 1);
            for i in 0..n {
                self.button(
                    s,
                    (w - 248, y + i * step, 232, step),
                    self.fields()[first + i as usize].title,
                    Act::Look(Action::Target(i as usize)),
                    self.appearance.target[self.tab] == i as usize,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_c_targets_and_double_click_assignment() {
        let Ok(mut p) = Preferences::new() else {
            return;
        };
        p.page(LOOK);
        assert_eq!(p.fields().len(), 26);
        for tab in [0, 1] {
            p.tab = tab;
            p.handle(Event::Key(Keysym::Right));
            assert!(!p.pending().contains_key(scale::KEY));
        }
        p.tab = 0;
        let mut strip = Strip::new(32, 32, 0, BLACK);
        for icon in [art::BLUELED, art::BLUELED2, art::HAND] {
            assert!(strip.xpm(icon, 0, 0, (22, 21)).is_some());
        }
        p.draw(W, H, 1);
        for (i, (x, y, _, _)) in AREAS.iter().enumerate() {
            assert!(matches!(p.hit(16+x+2,118+y+2),Some((Act::Look(Action::Target(j)),_)) if i==j));
        }
        p.look_action(Action::Target(2));
        let original = p.value(3).clone();
        p.look_action(Action::Row(0));
        assert!(same(p.value(3), &original));
        p.look_action(Action::Row(0));
        assert!(same(p.value(3), p.value(1)));
        p.revert();
        assert!(same(p.value(3), &original));
        p.tab = 1;
        p.draw(W, H, 1);
        // The last normal menu item also selects MenuTextColor.
        assert!(matches!(
            p.hit(50, 320),
            Some((Act::Look(Action::Target(4)), _))
        ));
    }
    #[test]
    fn custom_textures_keep_shared_assignments_when_deleting() {
        let Ok(mut p) = Preferences::new() else {
            return;
        };
        p.page(LOOK);
        let base = p.appearance.entries.len();
        let a = option("(solid,purple)");
        let b = option("(vgradient,white,black)");
        p.finish_texture(None, "one".into(), a.clone());
        p.finish_texture(None, "two".into(), b.clone());
        for (part, i) in [(0, base), (1, base + 1), (2, base)] {
            p.look_action(Action::Target(part));
            p.look_action(Action::Row(i));
            p.look_action(Action::Row(i));
        }
        p.look_action(Action::Delete);
        assert_eq!(&p.appearance.assigned[..3], &[0, base, 2]);
        assert!(same(p.value(2), &b));
        assert!(!p.pending().contains_key("FTitleBack"));
        p.revert();
        assert!(!p.dirty());
    }

    #[test]
    fn options_and_color_controls_fit_compact_and_normal_windows() {
        let Ok(mut p) = Preferences::new() else {
            return;
        };
        p.page(LOOK);
        for (w, h) in [(320, 240), (446, 290), (520, 390)] {
            for i in 0..3 {
                p.tab = i;
                p.draw(w, h, 1);
                let hits = p.hits.borrow();
                if i == 2 {
                    assert!(hits.iter().any(|Hit(_, a)| matches!(a, Act::Choose(0))));
                } else if i == 1 {
                    assert_eq!(
                        hits.iter()
                            .filter(|Hit(_, a)| matches!(a, Act::Look(Action::Well(_))))
                            .count(),
                        25
                    );
                }
                for Hit((l, t, width, height), act) in hits.iter() {
                    if matches!(act, Act::Look(_) | Act::Choose(0)) {
                        assert!(*l >= 0 && *t >= 0 && *l + width <= w && *t + height <= h);
                    }
                }
            }
        }
    }
}
