// SPDX-License-Identifier: GPL-2.0-or-later
//! Fixed-size layouts from Focus.c, WindowHandling.c, MenuPreferences.c and Icons.c.
use super::*;

const BG: [u8; 3] = [174, 170, 174];
const SCREEN: [u8; 3] = [81, 81, 113];
const SPEEDS: [[&str; 2]; 5] = [
    [icon!("speed0"), icon!("speed0s")],
    [icon!("speed1"), icon!("speed1s")],
    [icon!("speed2"), icon!("speed2s")],
    [icon!("speed3"), icon!("speed3s")],
    [icon!("speed4"), icon!("speed4s")],
];

impl Preferences {
    pub(super) fn first_panels(&self, s: &mut Strip) {
        match self.page {
            0 => self.focus_panel(s),
            1 => self.window_panel(s),
            2 => self.menu_options_panel(s),
            3 => self.icons_panel(s),
            _ => {}
        }
    }

    pub(super) fn radio(&self, s: &mut Strip, r: Rect, i: usize, choice: usize, text: &str) {
        let (x, y, w, h) = r;
        let selected = self
            .value(i)
            .string()
            .is_some_and(|v| v.eq_ignore_ascii_case(self.fields()[i].choices[choice]));
        let cy = y + h / 2;
        for dy in -7i32..=7 {
            for dx in -7i32..=7 {
                let d = dx * dx + dy * dy;
                if d > 54 {
                    continue;
                }
                let color = if d < 34 {
                    if selected {
                        [255; 3]
                    } else {
                        BG
                    }
                } else if dx + dy < 0 {
                    [50; 3]
                } else {
                    [255; 3]
                };
                s.rect(x + 7 + dx, cy + dy, 1, 1, color);
            }
        }
        let mut top = cy - text.lines().count() as i32 * 8;
        for line in text.lines() {
            self.text(s, (x + 22, top, w - 22, 16), line, false);
            top += 16;
        }
        self.zone(r, Act::Set(i, choice));
    }

    fn focus_panel(&self, s: &mut Strip) {
        self.frame(s, (15, 125, 240, 117), self.fields()[0].title);
        self.radio(
            s,
            (25, 137, 225, 39),
            0,
            0,
            self.tr(
                "Manual:  Click on the window to set\nkeyboard input focus",
                "Manual: clique na janela para\ndar foco ao teclado",
            ),
        );
        self.radio(
            s,
            (25, 177, 225, 57),
            0,
            1,
            self.tr(
                "Auto:  Set keyboard input focus to\nthe window under the mouse\npointer",
                "Automático: o teclado segue a\njanela sob o ponteiro do mouse",
            ),
        );
        self.frame(
            s,
            (15, 258, 240, 69),
            self.tr(
                "Install colormap from window †",
                "Mapa de cores da janela †",
            ),
        );
        self.radio(
            s,
            (25, 267, 220, 25),
            4,
            0,
            self.tr(
                "...that has the input focus",
                "...que tem o foco do teclado",
            ),
        );
        self.radio(
            s,
            (25, 292, 220, 25),
            4,
            1,
            self.tr("...under the mouse pointer", "...sob o ponteiro do mouse"),
        );
        self.frame(
            s,
            (265, 125, 245, 60),
            self.tr(
                "Automatic Window Raise Delay",
                "Atraso para elevar a janela",
            ),
        );
        self.timers(s, 1, (276, 143, 30), (430, 145, 42));
        if self.value(1).string() == Some("0") {
            s.rect(432, 147, 38, 16, [255; 3]);
            self.text(s, (432, 147, 38, 16), self.tr("OFF", "Não"), true);
        }
        self.frame(s, (265, 195, 245, 131), "");
        self.check(
            s,
            (275, 204, 230, 23),
            self.tr(
                "Do not let applications receive the",
                "Não enviar ao aplicativo o clique",
            ),
            yes(self.value(2)),
            Act::Choose(2),
        );
        self.text(
            s,
            (298, 222, 205, 18),
            self.tr("click used to focus windows", "usado para focar a janela"),
            false,
        );
        self.zone((298, 222, 205, 18), Act::Choose(2));
        self.control(s, (275, 252, 230, 23), 3);
        self.check(
            s,
            (275, 280, 231, 23),
            self.tr(
                "Raise window when switching focus",
                "Elevar a janela ao mudar o foco",
            ),
            yes(self.value(5)),
            Act::Choose(5),
        );
        self.text(
            s,
            (298, 298, 205, 18),
            self.tr("with keyboard", "pelo teclado"),
            false,
        );
        self.zone((298, 298, 205, 18), Act::Choose(5));
    }

    fn choice_slider(&self, s: &mut Strip, (x, y, w, h): Rect, i: usize) {
        let value = self.value(i).string().unwrap_or("0");
        let choices = self.fields()[i].choices;
        let n = choices.len() as i32;
        s.rect(x, y, w, h, [65; 3]);
        for dy in 1..h - 1 {
            for dx in (1 + dy % 2..w - 1).step_by(2) {
                s.rect(x + dx, y + dy, 1, 1, BG);
            }
        }
        for (index, choice) in choices.iter().enumerate() {
            let j = index as i32;
            if *choice == value {
                s.bevel(x + (w - 15) * j / (n - 1), y, 15, h, BG);
            }
            let start = w * j / n;
            self.zone(
                (x + start, y - 2, w * (j + 1) / n - start, h + 4),
                Act::Set(i, index),
            );
        }
        self.text(
            s,
            (x + w + 3, y - 2, 28, h + 4),
            if value == "0" {
                self.tr("OFF", "Não")
            } else {
                value
            },
            false,
        );
        self.zone((x + w + 3, y - 2, 28, h + 4), Act::Choose(i));
    }

    fn window_panel(&self, s: &mut Strip) {
        self.frame(s, (8, 121, 221, 155), self.fields()[0].title);
        self.control(s, (17, 132, 90, 20), 0);
        let origin = self.value(10).array();
        let component = |i: usize| {
            origin
                .get(i)
                .and_then(Value::string)
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0)
        };
        let (ox, oy) = (component(0), component(1));
        self.text(
            s,
            (112, 132, 113, 20),
            &format!("{} ({ox},{oy})", self.fields()[10].title),
            true,
        );
        self.zone((112, 132, 113, 20), Act::Choose(10));
        s.rect(44, 158, 136, 96, [0; 3]);
        s.rect(46, 160, 133, 93, SCREEN);
        s.xpm(
            icon!("smallwindow"),
            46 + ox.clamp(0, 1024) / 10,
            160 + oy.clamp(0, 660) / 10,
            (31, 27),
        );
        s.bevel(44, 254, 136, 12, [64; 3]);
        s.bevel(45 + ox.clamp(0, 1024) / 9, 254, 21, 12, BG);
        s.bevel(181, 158, 12, 96, [64; 3]);
        s.bevel(181, 159 + oy.clamp(0, 660) / 9, 12, 19, BG);
        self.zone((44, 158, 149, 109), Act::Choose(10));
        self.frame(s, (238, 121, 127, 84), self.fields()[1].title);
        self.choice_slider(s, (247, 133, 80, 15), 1);
        self.radio(s, (246, 153, 112, 22), 2, 0, self.tr("Resist", "Resistir"));
        self.radio(s, (246, 176, 112, 22), 2, 1, self.tr("Attract", "Atrair"));
        self.frame(
            s,
            (372, 121, 140, 84),
            self.tr("When maximizing…", "Ao maximizar…"),
        );
        self.text(
            s,
            (384, 131, 119, 18),
            self.tr("…do not cover", "…não cobrir"),
            false,
        );
        self.check(
            s,
            (382, 150, 124, 22),
            self.tr("Icons †", "Ícones †"),
            yes(self.value(3)),
            Act::Choose(3),
        );
        self.control(s, (382, 174, 124, 22), 7);
        self.frame(s, (238, 218, 127, 58), self.tr("Mod+Wheel †", "Mod+Roda †"));
        self.text(s, (247, 228, 112, 16), self.fields()[9].title, false);
        self.choice_slider(s, (247, 250, 80, 15), 9);
        self.frame(
            s,
            (372, 218, 140, 110),
            self.tr("Opaque move/size †", "Opacidade †"),
        );
        for (i, x, data) in [
            (4, 383, [icon!("nonopaque"), icon!("opaque")]),
            (5, 447, [icon!("noopaqueresize"), icon!("opaqueresize")]),
        ] {
            let on = yes(self.value(i));
            self.button(s, (x, 232, 54, 54), "", Act::Choose(i), on);
            s.xpm(data[usize::from(on)], x + 3, 235, (48, 48));
        }
        self.control(s, (383, 295, 123, 23), 8);
        self.frame(s, (8, 287, 357, 41), self.fields()[6].title);
        self.control(s, (23, 297, 328, 20), 6);
    }

    fn menu_options_panel(&self, s: &mut Strip) {
        self.frame(s, (25, 135, 235, 82), self.fields()[0].title);
        for (i, icons) in SPEEDS.iter().enumerate() {
            let selected = self
                .value(0)
                .string()
                .is_some_and(|v| v.eq_ignore_ascii_case(self.fields()[0].choices[i]));
            let x = 48 + i as i32 * 40;
            let d = if selected { 26 } else { 24 };
            s.xpm(icons[usize::from(selected)], x, 177 - d / 2, (d, d));
            self.zone((x - 6, 157, 38, 40), Act::Set(0, i));
        }
        self.frame(s, (280, 135, 220, 82), self.fields()[1].title);
        for (i, icon) in [icon!("menualign1"), icon!("menualign2")]
            .into_iter()
            .enumerate()
        {
            let x = 336 + i as i32 * 64;
            self.button(
                s,
                (x, 152, 48, 48),
                "",
                Act::Set(1, i),
                yes(self.value(1)) == (i == 1),
            );
            s.xpm(icon, x + 8, 160, (32, 32));
        }
        self.frame(s, (25, 227, 475, 96), "");
        self.check(
            s,
            (50, 239, 436, 23),
            self.tr(
                "Always open submenus inside the screen, instead of scrolling †",
                "Sempre abrir submenus dentro da tela, sem rolar †",
            ),
            yes(self.value(2)),
            Act::Choose(2),
        );
        self.check(
            s,
            (50, 265, 436, 23),
            self.tr(
                "Scroll off-screen menus when pointer is moved over them †",
                "Rolar menus fora da tela ao passar o ponteiro sobre eles †",
            ),
            yes(self.value(3)),
            Act::Choose(3),
        );
        self.control(s, (50, 290, 436, 23), 4);
    }

    fn icons_panel(&self, s: &mut Strip) {
        self.frame(s, (12, 121, 268, 147), self.fields()[0].title);
        s.rect(81, 148, 130, 92, [0; 3]);
        s.rect(83, 150, 126, 88, SCREEN);
        for (i, code) in self.fields()[0].choices.iter().enumerate() {
            let [v, h, axis] = code.as_bytes() else {
                continue;
            };
            let (right, bottom, vertical) = (*h == b'r', *v == b'b', *axis == b'v');
            let r = if vertical {
                (
                    if right { 211 } else { 66 },
                    if bottom { 194 } else { 148 },
                    14,
                    46,
                )
            } else {
                (
                    if right { 146 } else { 81 },
                    if bottom { 240 } else { 133 },
                    65,
                    14,
                )
            };
            let active = self
                .value(0)
                .string()
                .is_some_and(|v| v.eq_ignore_ascii_case(code));
            self.button(s, r, "", Act::Set(0, i), active);
            if active {
                let (w, h) = if vertical { (8, 32) } else { (32, 8) };
                s.bevel(
                    if right { 209 - w } else { 83 },
                    if bottom { 238 - h } else { 150 },
                    w,
                    h,
                    BG,
                );
            }
        }
        self.frame(s, (292, 121, 215, 44), self.fields()[5].title);
        self.control(s, (302, 132, 195, 20), 5);
        self.frame(s, (292, 179, 215, 148), "");
        for (i, y) in [(2, 202), (4, 228), (3, 254), (6, 280)] {
            self.control(s, (304, y, 197, 23), i);
        }
        self.frame(s, (12, 283, 100, 44), self.fields()[1].title);
        self.control(s, (22, 294, 80, 20), 1);
        self.frame(s, (124, 283, 156, 44), self.fields()[7].title);
        self.check(
            s,
            (134, 294, 20, 20),
            "",
            yes(self.value(7)),
            Act::Choose(7),
        );
        self.choice_slider(s, (159, 297, 85, 14), 8);
    }
}
