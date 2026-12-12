use super::*;
use wmaker_wayland::widgets::text_width;
const GRAY: [u8; 3] = [174, 170, 174];
const DARK: [u8; 3] = [81, 85, 81];
const BLACK: [u8; 3] = [0; 3];
const WHITE: [u8; 3] = [255; 3];
const BLUE: [u8; 3] = [80, 80, 117];
pub fn tab_size(h: i32) -> i32 {
    if h >= 380 {
        64
    } else {
        32
    }
}
pub fn panel_top(h: i32) -> i32 {
    if h >= 380 {
        108
    } else {
        55
    }
}
pub fn max_offset(w: i32, h: i32) -> i32 {
    (START as i32 * tab_size(h) - w + 24).max(0)
}
pub fn knob(w: i32, h: i32, offset: i32) -> Rect {
    let track = w - 24;
    let len = (track * track / (START as i32 * tab_size(h))).min(track);
    (
        12 + offset * (track - len) / max_offset(w, h).max(1),
        if h >= 380 { 77 } else { 38 },
        len,
        if h >= 380 { 17 } else { 12 },
    )
}
fn label(v: &Value) -> String {
    if let Some(s) = v.string() {
        return s.to_owned();
    }
    let args = v
        .array()
        .iter()
        .filter_map(Value::string)
        .collect::<Vec<_>>();
    args.join(", ")
}
impl Preferences {
    pub(super) fn zone(&self, r: Rect, a: Act) {
        self.hits.borrow_mut().push(Hit(r, a));
    }
    pub(super) fn text(&self, s: &mut Strip, (x, y, w, h): Rect, title: &str, center: bool) {
        s.label_px(
            &self.font,
            title,
            (x, y + (h - 14) / 2),
            w,
            BLACK,
            center,
            11.,
        );
    }
    pub(super) fn button(&self, s: &mut Strip, r: Rect, text: &str, act: Act, selected: bool) {
        let (x, y, w, h) = r;
        if selected {
            s.rect(x, y, w, h, WHITE);
            s.rect(x, y, w - 1, h - 1, BLACK);
            s.rect(x + 2, y + 2, w - 3, h - 3, WHITE);
        } else {
            s.bevel(x, y, w, h, GRAY);
        }
        if matches!(text, "▲" | "▼" | "↑" | "↓") {
            for j in 0..5 {
                let dy = if matches!(text, "▲" | "↑") {
                    j - 2
                } else {
                    2 - j
                };
                s.rect(x + w / 2 - j, y + h / 2 + dy, j * 2 + 1, 1, BLACK);
            }
        } else {
            self.text(s, (x + 2, y, w - 5, h), text, true);
        }
        self.zone(r, act);
    }
    pub(super) fn check(&self, s: &mut Strip, r: Rect, caption: &str, active: bool, act: Act) {
        let (x, y, w, h) = r;
        let top = y + (h - 16) / 2;
        s.bevel(x, top, 16, 16, GRAY);
        if active {
            for j in 0..8 {
                s.rect(x + 4 + j, top + 11 - j, 1, 2, BLACK);
            }
            s.rect(x + 4, top + 5, 2, 6, BLACK);
        }
        self.text(s, (x + 23, y, w - 23, h), caption, false);
        self.zone(r, act);
    }
    pub(super) fn frame(&self, s: &mut Strip, r: Rect, title: &str) {
        let (x, y, w, h) = r;
        for (i, col) in [(1, WHITE), (0, DARK)] {
            s.rect(x + i, y + i, w, 1, col);
            s.rect(x + i, y + i, 1, h, col);
            s.rect(x + w + i - 1, y + i, 1, h, col);
            s.rect(x + i, y + h + i - 1, w, 1, col);
        }
        if !title.is_empty() {
            let n = (text_width(&self.font, title, 11.) + 5).min(w - 4);
            let left = x + (w - n) / 2;
            s.rect(left, y - 1, n, 4, GRAY);
            self.text(s, (left, y - 8, n, 16), title, true);
        }
    }
    fn name(&self, key: Key, v: &Value) -> String {
        let text = label(v);
        if key == scale::KEY {
            return format!("{text}%");
        }
        if key == "IconSize" {
            return format!("{text}×{text}");
        }
        let en = match text.as_str() {
            "auto" => "Automatic",
            "random" => "Random",
            "cascade" => "Cascade",
            "manual" => "Manual",
            "sloppy" => "Follow pointer",
            "OpenApplicationsMenu" => "Applications Menu",
            "OpenWindowListMenu" => "Window List Menu",
            "SelectWindows" => "Select Windows",
            "MoveToPrevWorkspace" => "Previous Workspace",
            "MoveToNextWorkspace" => "Next Workspace",
            "MoveToPrevWindow" => "Previous Window",
            "MoveToNextWindow" => "Next Window",
            "SwitchWorkspaces" => "Switch Workspaces",
            "SwitchWindows" => "Switch Windows",
            "floating" => "Centre of window",
            "center" => "Centre",
            "corner" => "Corner of screen",
            "line" => "Technical drawing",
            "none" => "None",
            other => other,
        };
        self.tr(
            en,
            match en {
                "Automatic" => "Automática",
                "Cascade" => "Cascata",
                "Random" => "Aleatória",
                "Follow pointer" => "Seguir o cursor",
                "Centre" => "Centro",
                "None" => "Nenhum",
                "Window List Menu" => "Lista de janelas",
                "Applications Menu" => "Aplicativos",
                "Select Windows" => "Selecionar janelas",
                "Previous Workspace" => "Área anterior",
                "Next Workspace" => "Próxima área",
                "Previous Window" => "Janela anterior",
                "Next Window" => "Próxima janela",
                "Switch Workspaces" => "Alternar áreas",
                "Switch Windows" => "Alternar janelas",
                "Centre of window" => "Centro da janela",
                "Corner of screen" => "Canto da tela",
                "Technical drawing" => "Desenho técnico",
                "LeftRight" => "Laterais",
                "TopBottom" => "Topo e base",
                "AllDirections" => "Todos os lados",
                "left" => "Esquerda",
                "right" => "Direita",
                "flat" => "Plano",
                "Move" => "Mover",
                "Unmaximize" => "Desmaximizar",
                "RestoreGeometry" => "Restaurar tamanho",
                "NoMove" => "Não mover",
                v => v,
            },
        )
        .to_owned()
    }
    pub(super) fn control(&self, s: &mut Strip, r: Rect, i: usize) {
        let (x, y, w, h) = r;
        let f = &self.fields()[i];
        let value = self.value(i);
        if f.choices == BOOL {
            self.check(s, r, f.title, yes(value), Act::Choose(i));
            return;
        }
        let edit = f.choices.is_empty();
        if edit {
            s.rect(x, y, w, h, WHITE);
            s.rect(x, y, w - 1, h - 1, DARK);
            s.rect(x + 2, y + 2, w - 3, h - 3, WHITE);
        } else {
            s.bevel(x, y, w, h, GRAY);
            let mid = y + h / 2 - 3;
            s.rect(x + w - 16, mid, 10, 7, BLACK);
            s.rect(x + w - 16, mid, 9, 6, WHITE);
            s.rect(x + w - 15, mid + 1, 8, 5, GRAY);
        }
        let text = if edit && self.page != KEYS && value.string() == Some("None") {
            String::new()
        } else {
            self.name(f.key, value)
        };
        self.text(
            s,
            (x + 5, y, w - if edit { 10 } else { 24 }, h),
            &text,
            false,
        );
        self.zone(r, Act::Choose(i));
    }
    fn toolbar(&self, s: &mut Strip, w: i32, h: i32) {
        let d = tab_size(h);
        let top = if d == 64 { 12 } else { 5 };
        let mut edge = 12 - self.offset.min(max_offset(w, h));
        for (i, p) in self.pages.iter().enumerate() {
            if edge < w - 12 && edge + d > 12 {
                let r = (edge, top, d, d);
                self.button(s, r, "", Act::Page(i), self.page == i);
                let side = if d == 64 { 48 } else { 26 };
                let inset = (d - side) / 2;
                s.xpm(p.icon, edge + inset, top + inset, (side, side));
            }
            edge += d;
        }
        let (kn, y, len, hh) = knob(w, h, self.offset.min(max_offset(w, h)));
        s.rect(0, 0, 11, y, GRAY);
        s.rect(w - 11, 0, 11, y, GRAY);
        s.rect(10, top - 2, w - 20, 1, DARK);
        s.rect(10, top - 1, w - 20, 1, BLACK);
        s.rect(10, top, 2, y + hh - top, DARK);
        s.rect(w - 12, top, 2, y + hh - top, WHITE);
        s.rect(11, y - 1, w - 22, hh + 1, DARK);
        for j in 0..hh {
            for x in (12 + j % 2..w - 12).step_by(2) {
                s.rect(x, y + j, 1, 1, GRAY);
            }
        }
        s.bevel(kn, y, len, hh, GRAY);
        s.rect(kn + len / 2 - 2, y + hh / 2 - 2, 5, 5, DARK);
        s.rect(kn + len / 2, y + hh / 2, 3, 3, WHITE);
        s.rect(10, y + hh, w - 20, 1, WHITE);
        self.zone((12, y, w - 24, hh), Act::ScrollBar);
    }
    fn footer(&self, s: &mut Strip, w: i32, h: i32) {
        let dirty = self.dirty();
        let compact = w < 480;
        if self.page != START {
            for y in [panel_top(h) - 4, h - 52] {
                s.rect(0, y, w, 1, DARK);
                s.rect(0, y + 1, w, 1, WHITE);
            }
        }
        if !compact || !dirty {
            self.check(
                s,
                (15, h - 40, 118, 28),
                self.tr("Balloon Help", "Dicas"),
                self.help,
                Act::Help,
            );
        }
        let buttons = [
            (Act::Revert, self.tr("Revert Page", "Reverter painel")),
            (Act::Reload, self.tr("Revert All", "Reverter tudo")),
            (Act::Save, self.tr("Save", "Salvar")),
            (Act::Close, self.tr("Close", "Fechar")),
        ];
        for (i, (act, title)) in buttons.into_iter().enumerate() {
            if (i < 2 && !dirty) || (i == 2 && self.page == START) {
                continue;
            }
            let r = if compact {
                let unit = (w - 8) / 4;
                (4 + i as i32 * unit, h - 40, unit - 3, 28)
            } else {
                let (x, width) = [(135, 90), (235, 90), (335, 80), (425, 80)][i];
                (x + w - W, h - 40, width, 28)
            };
            self.button(s, r, title, act, false);
        }
    }
    fn list(&self, s: &mut Strip, (x, y, w, h): Rect, range: std::ops::Range<usize>) {
        let n = (h / 24).max(1) as usize;
        let count = range.len();
        let first = self
            .row
            .saturating_sub(range.start)
            .saturating_sub(n - 1)
            .min(count.saturating_sub(n));
        let margin = if count > n { 22 } else { 0 };
        if count > n {
            self.button(s, (x, y, 19, 21), "▲", Act::Rows(-1), false);
            self.button(s, (x, y + h - 21, 19, 21), "▼", Act::Rows(1), false);
            s.rect(x, y + 21, 18, h - 42, DARK);
            s.bevel(
                x,
                y + 21 + (h - 56) * first as i32 / (count - n) as i32,
                18,
                14,
                GRAY,
            );
        }
        let x = x + margin;
        let w = w - margin;
        for (j, i) in range.skip(first).take(n).enumerate() {
            let y = y + 24 * j as i32;
            let field = &self.fields()[i];
            if i == self.row {
                s.rect(x - 3, y + 3, 2, 17, DARK);
            }
            if field.choices == BOOL {
                self.control(s, (x + 3, y, w - 6, 23), i);
            } else {
                let left = (w / 2).min(238);
                self.text(s, (x + 4, y, left - 7, 23), field.title, false);
                self.control(s, (x + left, y + 1, w - left - 3, 21), i);
            }
        }
    }
    fn expert(&self, s: &mut Strip, (x, y, w, h): Rect) {
        let n = self.expert_rows();
        let count = self.fields().len();
        let first = self.expert_offset.min(count.saturating_sub(n));
        self.frame(s, (x, y, w, h), "");
        let track = h - 38;
        s.rect(x + 2, y + 2, 17, track, DARK);
        let knob = (track * n as i32 / count as i32).clamp(10, track);
        let top = y + 2 + (track - knob) * first as i32 / (count.saturating_sub(n).max(1) as i32);
        s.bevel(x + 2, top, 17, knob, GRAY);
        s.rect(x + 9, top + knob / 2 - 1, 3, 3, WHITE);
        self.button(s, (x + 2, y + h - 36, 17, 17), "▲", Act::Rows(-1), false);
        self.button(s, (x + 2, y + h - 19, 17, 17), "▼", Act::Rows(1), false);
        for (j, field) in self.fields().iter().skip(first).take(n).enumerate() {
            let i = first + j;
            let y = y + 5 + j as i32 * 25;
            if self.row == i {
                s.rect(x + 22, y + 4, 1, 14, DARK);
            }
            if field.choices == BOOL {
                self.check(
                    s,
                    (x + 27, y, w - 31, 23),
                    field.title,
                    yes(self.value(i)),
                    Act::Choose(i),
                );
            } else {
                self.control(s, (x + 27, y + 1, 50, 21), i);
                self.button(s, (x + 79, y + 1, 22, 21), "▼", Act::Adjust(i, -1), false);
                self.button(s, (x + 102, y + 1, 22, 21), "▲", Act::Adjust(i, 1), false);
                self.text(s, (x + 130, y, w - 135, 23), field.title, false);
            }
        }
    }
    fn paths(&self, s: &mut Strip, (x, y, w, h): Rect) {
        for i in 0..2 {
            self.button(
                s,
                (x + i as i32 * 138, y, 138, 22),
                self.fields()[i].title,
                Act::Tab(i),
                self.row == i,
            );
        }
        let dirs = self.value(self.row).array();
        let n = ((h - 56) / 18).max(1) as usize;
        let first = self.path.saturating_sub(n - 1);
        self.frame(s, (x, y + 23, w, h - 23), "");
        for (j, v) in dirs.iter().skip(first).take(n).enumerate() {
            let i = first + j;
            let y = y + 28 + j as i32 * 18;
            if i == self.path {
                s.rect(x + 5, y, w - 10, 18, WHITE);
            }
            self.text(
                s,
                (x + 8, y, w - 16, 18),
                v.string().unwrap_or_default(),
                false,
            );
            self.zone((x + 4, y, w - 8, 18), Act::Path(i));
        }
        let width = (w - 10) / 5;
        for (i, (title, a)) in [
            ("↑", Act::Shift(-1)),
            ("↓", Act::Shift(1)),
            (self.tr("Edit", "Editar"), Act::Edit(self.row)),
            (self.tr("Add", "Adicionar"), Act::Add),
            (self.tr("Remove", "Remover"), Act::Remove),
        ]
        .into_iter()
        .enumerate()
        {
            self.button(
                s,
                (x + 5 + width * i as i32, y + h - 27, width - 2, 22),
                title,
                a,
                false,
            );
        }
    }

    fn overlay(&self, s: &mut Strip, w: i32, h: i32) {
        if let Some(edit) = &self.edit {
            let title = match self.page {
                KEYS => self.tr(
                    "Shortcut (e.g. Mod1+F6, None)",
                    "Atalho (ex. Mod1+F6, None)",
                ),
                11 if edit.row >= 3 => self.tr(
                    "Shell command · trusted commands only",
                    "Comando do shell · use apenas comandos confiáveis",
                ),
                LOOK => self.tr("Color", "Cor"),
                _ => self.fields()[edit.row].title,
            };
            let x = w / 2 - 155;
            let y = h / 2 - 52;
            s.bevel(x, y, 310, 100, GRAY);
            self.text(s, (x + 6, y + 4, 298, 23), title, true);
            s.rect(
                x + 9,
                y + 30,
                292,
                25,
                if edit.replace { BLUE } else { WHITE },
            );
            let start = edit.text.char_indices().rev().nth(39).map_or(0, |(i, _)| i);
            s.label_px(
                &self.font,
                &format!("{}▏", &edit.text[start..]),
                (x + 12, y + 35),
                286,
                if edit.replace { WHITE } else { BLACK },
                false,
                11.,
            );
            for (dx, width, msg) in [(155, 85, self.tr("Cancel", "Cancelar")), (245, 60, "OK")] {
                s.bevel(x + dx, y + 65, width, 28, GRAY);
                self.text(s, (x + dx, y + 65, width, 28), msg, true);
            }
        } else if let Some((i, (x, y, width, _))) = self.popup {
            let f = &self.fields()[i];
            let n = f.choices.len() as i32;
            let stride = ((h - 4) / n).min(21);
            let width = width.max(128).min(w);
            let x = x.min(w - width);
            let y = y.min(h - n * stride - 2);
            s.rect(x, y, width, n * stride + 2, BLACK);
            for (j, text) in f.choices.iter().enumerate() {
                let value = option(text);
                let r = (x + 1, y + 1 + j as i32 * stride, width - 2, stride);
                self.button(
                    s,
                    r,
                    &self.name(f.key, &value),
                    Act::Set(i, j),
                    same(self.value(i), &value),
                );
            }
        } else if let Some((act, (x, y, _, height))) = self.hit(self.mouse.0, self.mouse.1) {
            let tip = match act {
                Act::Page(i) if self.help => self.pages[i].title,
                Act::Set(i, _) | Act::Choose(i) | Act::Edit(i) if self.fields()[i].classic => self
                    .tr(
                        "† Classic X11 session only",
                        "† Somente na sessão clássica X11",
                    ),
                Act::Set(i, _) | Act::Choose(i) | Act::Edit(i) if self.help => {
                    self.fields()[i].title
                }
                _ => return,
            };
            let width = (text_width(&self.font, tip, 11.) + 12).min(w);
            let x = x.min(w - width);
            let y = (y + height + 1).min(h - 22);
            s.rect(x, y, width, 21, BLACK);
            s.rect(x + 1, y + 1, width - 2, 19, [255, 255, 215]);
            self.text(s, (x + 4, y, width - 8, 21), tip, true);
        }
    }
    pub(super) fn paint(&self, w: i32, h: i32, d: i32) -> Strip {
        self.bounds.set((w, h));
        self.hits.borrow_mut().clear();
        let mut canvas = Strip::scaled(w, h, 0, GRAY, d);
        let s = &mut canvas;
        self.toolbar(s, w, h);
        let top = panel_top(h);
        let height = h - top - 52;
        let standard = w >= W && h >= H;
        let r = (12, top + 4, w - 24, height - 9);
        match self.page {
            START => {
                let name = self.tr("Window Maker Preferences", "Preferências do Window Maker");
                let px = (26. * (w - 40) as f32
                    / text_width(&self.banner, name, 26.).max(1) as f32)
                    .min(26.);
                s.label_px(
                    &self.banner,
                    name,
                    (10, top + height / 3 - 14),
                    w - 20,
                    BLACK,
                    true,
                    px,
                );
                self.text(
                    s,
                    (10, top + height / 2, w - 20, 26),
                    &format!("{} {VERSION}", self.tr("Version", "Versão")),
                    true,
                );
            }
            MENU => self.menu.draw(s, &self.font, &self.bold, w, top, height),
            FONTS => self.fonts.draw(
                s,
                &self.font,
                &self.bold,
                w,
                top,
                height,
                &self.wm,
                &self.changes,
            ),
            EXPERT => self.expert(s, r),
            KEYS => self.keyboard(s, r),
            PATHS => self.paths(s, r),
            LOOK => self.look(s, r),
            0..=3 if standard => self.first_panels(s),
            4 | 7 | 8 if standard => self.other_panels(s),
            6 | 11 | 12 if standard => self.input_panels(s),
            _ => self.list(s, r, 0..self.fields().len()),
        }
        self.footer(s, w, h);
        self.overlay(s, w, h);
        if self.page == LOOK {
            self.look_overlay(s, w, h);
        }
        canvas
    }
}
