//! KeyboardShortcuts.c. List scrolling is independent of the selected
//! action. Capture waits for a whole chain, unlike normal text input.
use super::*;
use smithay::input::keyboard::xkb;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Keys {
    pub selected: bool,
    pub drag: Option<(i32, usize)>,
    offset: usize,
    editing: bool,
    text: String,
    chain: String,
    last: Option<Instant>,
}
#[derive(Clone, Copy)]
pub(super) enum Action {
    Select(usize),
    Scroll(i32),
    Drag,
    Clear,
    Capture,
    Type,
}

fn key_combo(sym: Keysym, [ctrl, alt, shift, logo]: [bool; 4]) -> String {
    let mut combo = String::new();
    for (enabled, prefix) in [
        (ctrl, "Control+"),
        (shift, "Shift+"),
        (alt, "Mod1+"),
        (logo, "Mod4+"),
    ] {
        if enabled {
            combo.push_str(prefix);
        }
    }
    // XConvertCase in capture_shortcut records uppercase letter names.
    let mut name = xkb::keysym_get_name(if sym == Keysym::ISO_Left_Tab {
        Keysym::Tab
    } else {
        sym
    });
    if let Some(c) = sym.key_char().filter(|c| c.is_alphabetic()) {
        let upper = c.to_uppercase().next().unwrap_or(c);
        if let Some(k) = Keysym::from_char(upper).key_char().filter(|x| *x == upper) {
            name = xkb::keysym_get_name(Keysym::from_char(k));
        }
    }
    combo.push_str(&name);
    combo
}
fn binding(v: &Value) -> &str {
    v.string()
        .map(str::trim)
        .filter(|s| !s.eq_ignore_ascii_case("None"))
        .unwrap_or_default()
}

impl Preferences {
    fn key_rows(&self) -> usize {
        let h = self.bounds.get().1;
        ((h - view::panel_top(h) - 95) / 17).max(1) as usize
    }
    fn key_max_scroll(&self) -> usize {
        self.fields().len().saturating_sub(self.key_rows())
    }
    fn key_scroll(&mut self, lines: i32) {
        self.keys.offset = self
            .keys
            .offset
            .saturating_add_signed(lines as isize)
            .min(self.key_max_scroll());
    }
    fn cancel_capture(&mut self) {
        self.capture = false;
        self.keys.last = None;
        self.keys.chain.clear();
    }
    pub(super) fn finish_capture(&mut self) {
        let text = std::mem::take(&mut self.keys.chain);
        self.cancel_capture();
        if !self.keys.selected || text.is_empty() {
            return;
        }
        self.edit = Some(Edit {
            row: self.row,
            text,
            insert: false,
            replace: true,
        });
        if let Err(e) = self.accept() {
            self.edit = None;
            self.status = e;
        }
    }
    pub(super) fn keyboard_tick(&mut self) -> bool {
        if !self.capture {
            return false;
        }
        let timeout = self
            .wm
            .get("KeychainTimeoutDelay")
            .string()
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|ms| *ms > 0)
            .unwrap_or(300);
        if self
            .keys
            .last
            .is_some_and(|last| last.elapsed() >= Duration::from_millis(timeout.into()))
        {
            self.finish_capture();
            return true;
        }
        false
    }
    pub(super) fn key_click(&mut self, a: Action, _x: i32) {
        self.keys.editing = false;
        self.status.clear();
        match a {
            Action::Select(i) => {
                self.cancel_capture();
                self.row = i;
                self.keys.selected = true;
            }
            Action::Scroll(d) => self.key_scroll(d),
            Action::Drag => self.keys.drag = Some((self.mouse.1, self.keys.offset)),
            Action::Clear => {
                self.cancel_capture();
                if self.keys.selected {
                    self.set(self.row, option("None"));
                }
            }
            Action::Capture => {
                if self.capture {
                    self.cancel_capture()
                } else {
                    self.capture = true;
                }
            }
            Action::Type => {
                self.cancel_capture();
                if self.keys.selected {
                    self.keys.text = binding(self.value(self.row)).into();
                    self.keys.editing = true;
                }
            }
        }
    }
    pub(super) fn handle_keyboard(&mut self, event: Event) -> bool {
        if self.edit.is_some() {
            return false;
        }
        self.keyboard_tick();
        let (_, h) = self.bounds.get();
        match event {
            Event::Scroll(delta) if self.mouse.1 >= view::panel_top(h) => {
                self.key_scroll(delta.signum() as i32);
                true
            }
            Event::Motion { y, .. } if self.keys.drag.is_some() => {
                let (start, offset) = self.keys.drag.unwrap();
                let max = self.key_max_scroll() as i32;
                let track = (h - view::panel_top(h) - 127).max(1);
                let knob = (track * self.key_rows() as i32 / self.fields().len() as i32).max(18);
                self.keys.offset = (offset as i32 + (y - start) * max / (track - knob).max(1))
                    .clamp(0, max) as usize;
                true
            }
            Event::Click {
                x,
                y,
                button: 0x110,
            } => {
                if let Some((Act::Key(action), _)) = self.hit(x, y) {
                    self.mouse = (x, y);
                    self.key_click(action, x);
                    true
                } else {
                    self.keys.editing = false;
                    self.cancel_capture();
                    false
                }
            }
            Event::Key(k) if self.capture => {
                if !k.is_modifier_key() {
                    let combo = key_combo(k, self.modifiers);
                    if self.keys.chain.len() + combo.len() < 511 {
                        if !self.keys.chain.is_empty() {
                            self.keys.chain.push(' ');
                        }
                        self.keys.chain.push_str(&combo);
                    }
                    self.keys.last = Some(Instant::now());
                }
                true
            }
            Event::Key(k) if self.keys.editing => {
                match k {
                    Keysym::Return | Keysym::KP_Enter | Keysym::Escape => {
                        self.keys.editing = false;
                        return true;
                    }
                    Keysym::BackSpace | Keysym::Delete => {
                        self.keys.text.pop();
                    }
                    _ => {
                        if let Some(c) = k.key_char().filter(|c| !c.is_control()) {
                            self.keys.text.push(c);
                        }
                    }
                }
                // typedKeys in WPrefs accepts text as entered. Trim for storeData.
                let text = self.keys.text.trim();
                self.set(
                    self.row,
                    Value::String(if text.is_empty() { "None" } else { text }.into()),
                );
                true
            }
            Event::Key(k @ (Keysym::Up | Keysym::Down)) => {
                if self.keys.selected {
                    self.row = self
                        .row
                        .saturating_add_signed(if k == Keysym::Down { 1 } else { -1 })
                        .min(self.fields().len() - 1)
                } else {
                    self.keys.selected = true;
                    self.row = self.keys.offset;
                }
                self.keys.offset = self
                    .keys
                    .offset
                    .clamp((self.row + 1).saturating_sub(self.key_rows()), self.row);
                true
            }
            Event::Key(Keysym::Delete) => {
                self.key_click(Action::Clear, 0);
                true
            }
            Event::Key(Keysym::F2 | Keysym::Left | Keysym::Right | Keysym::space) => {
                self.key_click(Action::Type, 0);
                true
            }
            _ => false,
        }
    }
    pub(super) fn keyboard(&self, s: &mut Strip, (x, y, w, h): Rect) {
        let (x, y, w, h) = (x - 3, y + 4, w + 6, h - 8);
        let right = (w * 36 / 100).clamp(119, 178);
        let left = w - right - 10;
        let rx = x + left + 10;
        let white = [255; 3];
        let black = [0; 3];
        let dark = [81, 85, 81];
        for (dy, height, fill) in [(0, 20, dark), (22, h - 22, [174, 170, 174])] {
            s.rect(x, y + dy, left, height, white);
            s.rect(x, y + dy, left - 1, height - 1, black);
            s.rect(x + 2, y + dy + 2, left - 3, height - 3, fill);
        }
        s.label_px(
            &self.bold,
            self.tr("Actions", "Ações"),
            (x + 2, y + 2),
            left - 4,
            white,
            true,
            12.,
        );
        let rows = self.key_rows();
        let first = self.keys.offset.min(self.key_max_scroll());
        let track = h - 58;
        s.rect(x + 2, y + 24, 18, track, dark);
        let knob = (track * rows as i32 / self.fields().len() as i32).max(18);
        let offset = first as i32 * (track - knob) / self.key_max_scroll().max(1) as i32;
        let top = y + 24 + offset;
        self.zone(
            (x + 2, y + 24, 18, offset),
            Act::Key(Action::Scroll(-(rows as i32))),
        );
        self.zone(
            (x + 2, top + knob, 18, track - knob - offset),
            Act::Key(Action::Scroll(rows as i32)),
        );
        s.bevel(x + 2, top, 18, knob, [174, 170, 174]);
        s.rect(x + 9, top + knob / 2 - 2, 4, 4, white);
        self.zone((x + 2, top, 18, knob), Act::Key(Action::Drag));
        for (dy, label, d) in [(36, "▲", -1), (19, "▼", 1)] {
            self.button(
                s,
                (x + 2, y + h - dy, 18, 17),
                label,
                Act::Key(Action::Scroll(d)),
                false,
            );
        }
        for (j, f) in self.fields().iter().enumerate().skip(first).take(rows) {
            let top = y + 24 + (j - first) as i32 * 17;
            let row = (x + 20, top, left - 21, 17);
            if self.keys.selected && self.row == j {
                s.rect(row.0, row.1, row.2, row.3, white);
            }
            if !binding(self.value(j)).is_empty() {
                for k in 0..8 {
                    s.rect(x + 25 + k, top + 11 - k, 1, 1, black);
                }
                s.rect(x + 25, top + 7, 1, 5, black);
            }
            s.label_px(
                &self.font,
                f.title,
                (x + 39, top + 1),
                left - 42,
                black,
                false,
                12.,
            );
            if f.classic {
                self.text(s, (x + left - 13, top, 12, 17), "†", true);
            }
            self.zone(row, Act::Key(Action::Select(j)));
        }
        self.frame(
            s,
            (rx, y + 7, right - 1, h - 8),
            self.tr("Shortcut", "Atalho"),
        );
        let field = y + ((h - 62) / 2).clamp(18, 64);
        let width = right - 18;
        s.rect(rx + 9, field, width, 20, white);
        s.rect(rx + 9, field, width - 1, 19, dark);
        s.rect(rx + 11, field + 2, width - 3, 17, white);
        let text = if self.keys.editing {
            format!("{}▏", self.keys.text)
        } else if self.keys.selected {
            binding(self.value(self.row)).to_owned()
        } else {
            String::new()
        };
        let start = text.char_indices().rev().nth(64).map_or(0, |(i, _)| i);
        let mut part = &text[start..];
        while !part.is_empty()
            && wmaker_wayland::widgets::text_width(&self.font, part, 11.) > width - 7
        {
            part = &part[part.chars().next().unwrap().len_utf8()..];
        }
        self.text(s, (rx + 13, field, width - 7, 20), part, false);
        self.zone((rx + 9, field, width, 20), Act::Key(Action::Type));
        let capture = if self.capture {
            self.tr("Cancel", "Cancelar")
        } else {
            self.tr("Capture", "Capturar")
        };
        let bw = (width - 10) / 2;
        self.button(
            s,
            (rx + 9, field + 30, bw, 24),
            self.tr("Clear", "Limpar"),
            Act::Key(Action::Clear),
            false,
        );
        self.button(
            s,
            (rx + right - bw - 9, field + 30, bw, 24),
            capture,
            Act::Key(Action::Capture),
            false,
        );
        let lines = if self.capture {
            [
                self.tr("Press the desired shortcut", "Pressione o atalho"),
                self.tr("key(s) or click Cancel to", "desejado ou clique em"),
                self.tr("stop capturing.", "Cancelar para parar."),
            ]
        } else {
            [
                self.tr("Click on Capture to", "Clique em Capturar"),
                self.tr("interactively define the", "para definir a tecla de"),
                self.tr("shortcut key.", "atalho interativamente."),
            ]
        };
        let available = y + h - field - 54;
        if available >= 46 {
            for (j, t) in lines.iter().enumerate() {
                self.text(
                    s,
                    (
                        rx + 5,
                        field + 54 + (available - 48) / 2 + j as i32 * 16,
                        right - 10,
                        16,
                    ),
                    t,
                    true,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn case_and_modifier_order() {
        assert_eq!(
            key_combo(Keysym::a, [true, true, true, true]),
            "Control+Shift+Mod1+Mod4+A"
        );
        assert_eq!(
            key_combo(Keysym::ISO_Left_Tab, [false, true, true, false]),
            "Shift+Mod1+Tab"
        );
    }
    #[test]
    fn capture_chain_scroll_and_cancel() {
        let Ok(mut p) = Preferences::new() else {
            return;
        };
        p.page(KEYS);
        p.draw(W, H, 1);
        p.key_click(Action::Scroll(5), 0);
        assert_eq!(p.keys.offset, 5);
        assert!(!p.keys.selected);
        p.key_click(Action::Select(7), 0);
        p.key_click(Action::Capture, 0);
        p.handle_keyboard(Event::Key(Keysym::F8));
        p.handle_keyboard(Event::Key(Keysym::g));
        p.finish_capture();
        assert_eq!(p.value(7).string(), Some("F8 G"));
        p.key_click(Action::Capture, 0);
        p.handle_keyboard(Event::Key(Keysym::F9));
        p.key_click(Action::Capture, 0);
        assert_eq!(p.value(7).string(), Some("F8 G"));
    }
}
