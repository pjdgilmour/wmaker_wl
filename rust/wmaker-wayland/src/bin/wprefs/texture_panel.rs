//! WPrefs.app/TexturePanel.c, with the WINGs color well and RGB controls.
use super::*;
use appearance::Action::Dialog;
use color_rs::port::{wr_hsv_to_rgb, wr_rgb_to_hsv};
use wmaker_wayland::background::{parse_color, Background};
const GRAY: [u8; 3] = [174, 170, 174];
const TYPES: [&str; 5] = [
    "Solid Color",
    "Gradient Texture",
    "Simple Gradient Texture",
    "Textured Gradient",
    "Image Texture",
];
const TIPOS: [&str; 5] = [
    "Cor sólida",
    "Gradiente",
    "Gradiente simples",
    "Gradiente com textura",
    "Imagem",
];
const ARRANGE: [&str; 5] = ["Tile", "Scale", "Center", "Maximize", "Fill"];
const ARRANJO: [&str; 5] = ["Lado a lado", "Escalar", "Centro", "Maximizar", "Preencher"];
const PIXMAP: [&str; 5] = ["tpixmap", "spixmap", "cpixmap", "mpixmap", "fpixmap"];
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Action {
    Name,
    Image,
    Type,
    Arrange,
    Select(usize),
    Color(usize),
    Stop(usize),
    Add,
    Delete,
    Direction(usize),
    Slider(usize),
    Ok,
    Cancel,
    Browse,
    File(usize),
}
pub(super) struct Panel {
    index: Option<usize>,
    title: String,
    kind: usize,
    direction: usize,
    arrange: usize,
    colors: [String; 3],
    stops: Vec<String>,
    stop: usize,
    image: String,
    opacity: u8,
    popup: Option<Action>,
    field: Option<Action>,
    replace: bool,
    drag: Option<(usize, i32, i32)>,
    well: Option<usize>,
    picker: Option<usize>,
    rgb: [u8; 3],
    hsv: [i32; 3],
    files: Option<(std::path::PathBuf, Vec<std::path::PathBuf>, usize)>,
    error: String,
    scroll: i32,
}
fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}
fn rgb([h, s, v]: [i32; 3]) -> [u8; 3] {
    let [_, r, g, b] = wr_hsv_to_rgb(((h << 16) | (s << 8) | v) as u32).to_be_bytes();
    [r, g, b]
}
impl Panel {
    pub(super) fn new(entry: Option<(usize, &str, &Value)>, pt: bool) -> Self {
        let (index, title, value) = entry.map(|(i, t, v)| (Some(i), t, v)).unwrap_or((
            None,
            if pt { "Nova textura" } else { "New Texture" },
            &Value::Empty,
        ));
        let a = value.array();
        let get = |i: usize, default: &str| {
            a.get(i)
                .and_then(Value::string)
                .unwrap_or(default)
                .to_owned()
        };
        let name = get(0, "solid").to_ascii_lowercase();
        let kind = if PIXMAP.contains(&name.as_str()) {
            4
        } else if name.ends_with("gradient") {
            match name.as_bytes()[0] {
                b'm' => 1,
                b't' => 3,
                _ => 2,
            }
        } else {
            0
        };
        let base = if kind == 3 { 3 } else { 1 };
        let mut p = Self {
            index,
            title: title.into(),
            kind,
            direction: match name.strip_suffix("gradient").and_then(|s| s.chars().last()) {
                Some('v') => 0,
                Some('d') => 2,
                _ => 1,
            },
            arrange: PIXMAP.iter().position(|&n| n == name).unwrap_or_default(),
            colors: [
                if kind == 4 {
                    get(2, "black")
                } else if kind <= 1 {
                    get(1, "black")
                } else {
                    "black".into()
                },
                if matches!(kind, 2 | 3) {
                    get(base, "black")
                } else {
                    "black".into()
                },
                if matches!(kind, 2 | 3) {
                    get(base + 1, "white")
                } else {
                    "white".into()
                },
            ],
            stops: if kind == 1 {
                a.iter()
                    .skip(2)
                    .filter_map(Value::string)
                    .map(str::to_owned)
                    .collect()
            } else {
                vec![]
            },
            stop: 0,
            image: if kind >= 3 { get(1, "") } else { String::new() },
            opacity: if kind == 3 {
                get(2, "128").parse().unwrap_or(128)
            } else {
                128
            },
            popup: None,
            field: None,
            replace: true,
            drag: None,
            well: None,
            picker: None,
            rgb: [0; 3],
            hsv: [0; 3],
            files: None,
            error: String::new(),
            scroll: 0,
        };
        p.select_stop(0);
        p
    }
    pub(super) fn color(dst: usize, text: String) -> Self {
        let mut p = Self::new(None, false);
        p.well = Some(dst);
        p.picker = Some(0);
        p.rgb = parse_color(&text).unwrap_or_default();
        p
    }
    fn select_stop(&mut self, i: usize) {
        self.stop = i;
        let [r, g, b] = self
            .stops
            .get(i)
            .and_then(|s| parse_color(s))
            .unwrap_or_default();
        let hsv = wr_rgb_to_hsv(u32::from_be_bytes([0, r, g, b])) as i32;
        self.hsv = [hsv >> 16, (hsv >> 8) & 255, hsv & 255];
    }
    fn value(&self, direction: usize) -> Value {
        let axis = ["v", "h", "d"][direction];
        let mut args = match self.kind {
            0 => vec!["solid".into(), self.colors[0].clone()],
            1 => vec![format!("m{axis}gradient"), self.colors[0].clone()],
            2 => vec![
                format!("{axis}gradient"),
                self.colors[1].clone(),
                self.colors[2].clone(),
            ],
            3 => vec![
                format!("t{axis}gradient"),
                self.image.clone(),
                self.opacity.to_string(),
                self.colors[1].clone(),
                self.colors[2].clone(),
            ],
            _ => vec![
                PIXMAP[self.arrange].into(),
                self.image.clone(),
                self.colors[0].clone(),
            ],
        };
        if self.kind == 1 {
            args.extend(self.stops.iter().cloned());
        }
        Value::Array(args.into_iter().map(Value::String).collect())
    }
    fn slide(&mut self, x: i32) {
        let Some((i, left, width)) = self.drag else {
            return;
        };
        let max = if i == 0 && self.picker.is_none() {
            359
        } else {
            255
        };
        let value = (x - left).clamp(0, width - 1) * max / (width - 1);
        if self.picker.is_some() {
            self.rgb[i] = value as u8;
        } else if i == 3 {
            self.opacity = value as u8;
        } else {
            self.hsv[i] = value;
            if let Some(c) = self.stops.get_mut(self.stop) {
                *c = hex(rgb(self.hsv));
            }
        }
    }
    fn browse(&mut self, dir: std::path::PathBuf) {
        match std::fs::read_dir(&dir) {
            Ok(items) => {
                let mut list = items
                    .flatten()
                    .filter(|f| !f.file_name().to_string_lossy().starts_with('.'))
                    .map(|f| f.path())
                    .collect::<Vec<_>>();
                list.sort();
                if let Some(parent) = dir.parent() {
                    list.insert(0, parent.to_owned());
                }
                self.files = Some((dir, list, 0));
                self.error.clear();
            }
            Err(e) => self.error = e.to_string(),
        }
    }
}
impl Preferences {
    pub(super) fn dialog_action(&mut self, action: Action) {
        use Action::*;
        let Some(p) = self.appearance.panel.as_mut() else {
            return;
        };
        let popup = p.popup.take();
        p.field = None;
        p.error.clear();
        match action {
            Name | Image => {
                p.field = Some(action);
                p.replace = true;
            }
            Type | Arrange => p.popup = Some(action),
            Select(i) => {
                if popup == Some(Type) {
                    p.kind = i
                } else {
                    p.arrange = i
                }
            }
            Stop(i) => p.select_stop(i),
            Color(i) => {
                p.picker = Some(i);
                p.rgb = parse_color(&p.colors[i]).unwrap_or_default();
            }
            Add => {
                let i = (p.stop + 1).min(p.stops.len());
                p.stops.insert(i, hex(rgb(p.hsv)));
                p.select_stop(i);
            }
            Delete => {
                if !p.stops.is_empty() {
                    p.stops.remove(p.stop);
                    p.select_stop(p.stop.min(p.stops.len().saturating_sub(1)));
                }
            }
            Direction(i) => p.direction = i,
            Slider(_) => {}
            Browse => p.browse(
                std::env::var_os("HOME")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_default(),
            ),
            File(i) => {
                let Some(path) = p.files.as_ref().and_then(|(_, xs, _)| xs.get(i)).cloned() else {
                    return;
                };
                if path.is_dir() {
                    p.browse(path);
                } else if path.is_file() {
                    p.image = path.to_string_lossy().into_owned();
                    p.files = None;
                }
            }
            Cancel if p.files.is_some() => p.files = None,
            Cancel if p.well.is_none() && p.picker.is_some() => p.picker = None,
            Cancel => self.appearance.panel = None,
            Ok => {
                if let Some(i) = p.picker.take() {
                    let color = hex(p.rgb);
                    if let Some(dst) = p.well {
                        self.appearance.panel = None;
                        self.set_well(dst, color);
                    } else {
                        p.colors[i] = color;
                    }
                    return;
                }
                let value = p.value(p.direction);
                if Background::preview_with_defaults(&value, 40, 24, 0, &self.wm).is_none() {
                    p.error = if self.pt {
                        "Textura inválida"
                    } else {
                        "Invalid texture"
                    }
                    .into();
                    return;
                }
                let index = p.index;
                let title = p.title.clone();
                self.finish_texture(index, title, value);
            }
        }
    }
    pub(super) fn handle_dialog(&mut self, event: Event) -> bool {
        use Action::*;
        let hit = if let Event::Click { x, y, .. } = event {
            self.hit(x, y)
        } else {
            None
        };
        let h = self.bounds.get().1;
        let Some(p) = self.appearance.panel.as_mut() else {
            return false;
        };
        match event {
            Event::Click { x, .. } => {
                if let Some((Act::Look(Dialog(action)), (left, _, width, _))) = hit {
                    if p.popup.is_some() && !matches!(action, Select(_)) {
                        p.popup = None;
                    } else if let Slider(i) = action {
                        p.drag = Some((i, left, width));
                        p.slide(x);
                    } else {
                        self.dialog_action(action);
                    }
                } else {
                    p.popup = None;
                }
            }
            Event::Motion { x, .. } => p.slide(x),
            Event::Release => p.drag = None,
            Event::Key(Keysym::Escape) => {
                if p.popup.take().is_none() {
                    self.dialog_action(Cancel);
                }
            }
            Event::Key(Keysym::Return | Keysym::KP_Enter) => {
                if p.files.is_none() {
                    self.dialog_action(Ok);
                }
            }
            Event::Scroll(d) => {
                let delta = d.signum() as isize;
                if let Some((_, list, first)) = &mut p.files {
                    *first = first
                        .saturating_add_signed(delta)
                        .min(list.len().saturating_sub(8));
                } else if p.picker.is_none() {
                    p.scroll = (p.scroll + delta as i32 * 34).clamp(0, (423 - h).max(0));
                }
            }
            Event::Key(k) if p.field.is_some() => {
                let text = if p.field == Some(Name) {
                    &mut p.title
                } else {
                    &mut p.image
                };
                if matches!(k, Keysym::BackSpace | Keysym::Delete) {
                    if p.replace {
                        text.clear()
                    } else {
                        text.pop();
                    }
                    p.replace = false;
                } else if let Some(c) = k.key_char().filter(|c| !c.is_control()) {
                    if p.replace {
                        text.clear();
                        p.replace = false;
                    }
                    if text.len() < 4096 {
                        text.push(c);
                    }
                }
            }
            _ => {}
        }
        true
    }

    pub(super) fn draw_dialog(&self, p: &Panel, s: &mut Strip, w: i32, h: i32) {
        use Action::*;
        let act = |a| Act::Look(Dialog(a));
        let x = (w - 325) / 2;
        let y = if h >= 380 { 0 } else { -p.scroll };
        let dy = if h >= 380 { h - 423 } else { 0 };
        let (types, arrange) = if self.pt {
            (&TIPOS, &ARRANJO)
        } else {
            (&TYPES, &ARRANGE)
        };
        let slider = |s: &mut Strip, r: Rect, i: usize, v: i32, max: i32, title: &str| {
            let (l, t, width, height) = r;
            for j in 0..width {
                let n = j * max / (width - 1);
                let c = if p.picker.is_some() {
                    let mut c = p.rgb;
                    c[i] = n as u8;
                    c
                } else if i == 3 {
                    [n as u8; 3]
                } else {
                    let mut hsv = p.hsv;
                    hsv[i] = n;
                    rgb(hsv)
                };
                s.rect(l + j, t, 1, height, c);
            }
            s.label_px(
                &self.font,
                title,
                (l + 2, t + 1),
                width - 4,
                if v < 128 { [255; 3] } else { [0; 3] },
                false,
                10.,
            );
            s.bevel(l + v * (width - 8) / max, t, 8, height, GRAY);
            self.zone(r, act(Slider(i)));
        };
        let cancel = self.tr("Cancel", "Cancelar");
        if let Some((dir, files, first)) = &p.files {
            let y = (h - 236) / 2;
            s.bevel(x, y, 325, 236, GRAY);
            self.text(s, (x + 10, y + 5, 305, 20), &dir.to_string_lossy(), false);
            s.rect(x + 10, y + 27, 305, 168, [255; 3]);
            for (i, path) in files.iter().enumerate().skip(*first).take(8) {
                let name = if dir.parent() == Some(path) {
                    String::from("..")
                } else {
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                };
                let r = (x + 15, y + 27 + (i - first) as i32 * 21, 295, 21);
                self.text(
                    s,
                    r,
                    &format!("{name}{}", if path.is_dir() { "/" } else { "" }),
                    false,
                );
                self.zone(r, act(File(i)));
            }
            self.button(s, (x + 224, y + 201, 85, 26), cancel, act(Cancel), false);
            self.text(s, (x + 9, y + 201, 208, 26), &p.error, false);
            return;
        }
        if p.picker.is_some() {
            let y = (h - 210) / 2;
            s.bevel(x, y, 325, 210, GRAY);
            s.rect(x + 16, y + 15, 292, 45, p.rgb);
            for (i, name) in [
                self.tr("Red", "Vermelho"),
                self.tr("Green", "Verde"),
                self.tr("Blue", "Azul"),
            ]
            .into_iter()
            .enumerate()
            {
                let t = y + 75 + i as i32 * 30;
                self.text(s, (x + 14, t, 61, 20), name, false);
                slider(s, (x + 78, t, 186, 20), i, p.rgb[i] as i32, 255, "");
                self.text(s, (x + 267, t, 42, 20), &p.rgb[i].to_string(), true);
            }
            self.text(s, (x + 15, y + 171, 105, 25), &hex(p.rgb), false);
            self.button(s, (x + 130, y + 171, 84, 25), cancel, act(Cancel), false);
            self.button(s, (x + 225, y + 171, 84, 25), "OK", act(Ok), false);
            return;
        }
        s.bevel(x, y, 325, 423 + dy, GRAY);
        self.frame(
            s,
            (x + 15, y + 10, 185, 50),
            self.tr("Texture Name", "Nome da textura"),
        );
        for (r, field, text) in [
            ((x + 27, y + 28, 160, 20), Name, &p.title),
            ((x + 205, y + 175, 90, 20), Image, &p.image),
        ] {
            if field == Image && p.kind < 3 {
                continue;
            }
            let (l, t, width, height) = r;
            s.rect(l, t, width, height, [255; 3]);
            s.rect(l, t, width, 1, [70; 3]);
            let active = p.field == Some(field);
            let start = if active {
                text.char_indices()
                    .rev()
                    .nth((width / 7) as usize)
                    .map_or(0, |(i, _)| i)
            } else {
                0
            };
            if active && p.replace {
                s.rect(l + 1, t + 1, width - 2, height - 2, [175, 195, 231]);
            }
            self.text(
                s,
                (l + 2, t, width - 4, height),
                &format!("{}{}", &text[start..], if active { "▏" } else { "" }),
                false,
            );
            self.zone(r, act(field));
        }
        self.button(
            s,
            (x + 15, y + 65, 185, 20),
            types[p.kind],
            act(Type),
            false,
        );
        if matches!(p.kind, 2 | 3) {
            self.frame(
                s,
                (x + 210, y + 10, 100, 135),
                self.tr("Gradient", "Gradiente"),
            );
        } else {
            self.frame(
                s,
                (x + 210, y + 10, 100, 75),
                self.tr("Default Color", "Cor padrão"),
            );
        }
        for (i, t) in [30, 35, 85].into_iter().enumerate() {
            if (i != 0) != matches!(p.kind, 2 | 3) {
                continue;
            }
            s.bevel(x + 230, y + t, 60, 45, GRAY);
            s.rect(
                x + 234,
                y + t + 4,
                52,
                37,
                parse_color(&p.colors[i]).unwrap_or_default(),
            );
            self.zone((x + 230, y + t, 60, 45), act(Color(i)));
        }
        let shift = dy.max(-40);
        if p.kind == 1 {
            self.frame(
                s,
                (x + 15, y + 95, 295, 205 + shift),
                self.tr("Gradient Colors", "Cores do gradiente"),
            );
            let n = ((140 + shift) / 20) as usize;
            let first = (p.stop + 1).saturating_sub(n);
            s.rect(x + 25, y + 120, 130, 140 + shift, [255; 3]);
            for (i, color) in p.stops.iter().enumerate().skip(first).take(n) {
                let t = y + 120 + (i - first) as i32 * 20;
                if p.stop == i {
                    s.rect(x + 25, t, 130, 20, [195; 3]);
                }
                s.rect(
                    x + 28,
                    t + 2,
                    30,
                    16,
                    parse_color(color).unwrap_or_default(),
                );
                self.text(s, (x + 63, t, 90, 20), color, false);
                self.zone((x + 25, t, 130, 20), act(Stop(i)));
            }
            for (i, name) in [
                self.tr("Hue", "Matiz"),
                self.tr("Saturation", "Saturação"),
                self.tr("Value", "Valor"),
            ]
            .into_iter()
            .enumerate()
            {
                slider(
                    s,
                    (x + 165, y + 195 + shift + 25 * i as i32, 130, 16),
                    i,
                    p.hsv[i],
                    if i == 0 { 359 } else { 255 },
                    name,
                );
            }
            self.button(
                s,
                (x + 25, y + 265 + shift, 64, 24),
                self.tr("Add", "Adicionar"),
                act(Add),
                false,
            );
            self.button(
                s,
                (x + 90, y + 265 + shift, 64, 24),
                self.tr("Delete", "Apagar"),
                act(Delete),
                false,
            );
        }
        if p.kind == 3 {
            self.frame(
                s,
                (x + 15, y + 95, 185, 50),
                self.tr("Gradient Opacity", "Opacidade do gradiente"),
            );
            slider(s, (x + 30, y + 115, 155, 18), 3, p.opacity as i32, 255, "");
        }
        if p.kind >= 3 {
            self.frame(
                s,
                (x + 15, y + 150, 295, 150 + shift),
                self.tr("Image", "Imagem"),
            );
            if let Some(img) = Background::preview_with_defaults(
                &p.value(p.direction),
                165,
                115 + shift,
                0,
                &self.wm,
            ) {
                s.sample_at(&img, x + 30, y + 170);
            }
            self.button(
                s,
                (x + 205, y + 200, 90, 24),
                self.tr("Browse...", "Procurar..."),
                act(Browse),
                false,
            );
            self.button(
                s,
                (x + 205, y + 270 + shift, 90, 20),
                arrange[p.arrange],
                act(Arrange),
                false,
            );
        }
        if (1..=3).contains(&p.kind) {
            self.frame(
                s,
                (x + 15, y + 305 + shift, 295, 75),
                self.tr("Direction", "Direção"),
            );
            for i in 0..3 {
                let l = x + 25 + 92 * i as i32;
                let t = y + 325 + shift;
                self.button(s, (l, t, 90, 40), "", act(Direction(i)), p.direction == i);
                if let Some(img) =
                    Background::preview_with_defaults(&p.value(i), 80, 30, 0, &self.wm)
                {
                    s.sample_at(&img, l + 5, t + 5);
                }
            }
        }
        self.text(s, (x + 6, y + 390 + dy, 121, 24), &p.error, false);
        self.button(
            s,
            (x + 130, y + 390 + dy, 84, 24),
            cancel,
            act(Cancel),
            false,
        );
        self.button(s, (x + 225, y + 390 + dy, 84, 24), "OK", act(Ok), false);
        if let Some(popup) = p.popup {
            let (l, t, opts) = if popup == Type {
                (x + 15, y + 65, types)
            } else {
                (x + 120, y + 200 + shift, arrange)
            };
            for (i, msg) in opts.iter().enumerate() {
                self.button(
                    s,
                    (l, t + 20 * i as i32, 185, 20),
                    msg,
                    act(Select(i)),
                    false,
                );
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_texture_formats_round_trip() {
        for s in [
            "(solid,black)",
            "(mdgradient,gray,red,green,blue)",
            "(vgradient,red,black)",
            "(thgradient,a.png,127,red,green)",
            "(fpixmap,image.png,black)",
            "(mpixmap,file,white)",
        ] {
            let v = option(s);
            let p = Panel::new(Some((0, "", &v)), false);
            assert!(same(&v, &p.value(p.direction)), "{s}");
        }
    }
}
