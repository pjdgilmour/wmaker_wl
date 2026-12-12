//! WPrefs.app/Docks.c, HotCornerShortcuts.c and MouseSettings.c.
use super::*;

const TIMERS: [[&str; 2]; 6] = [
    [panels::icon!("timer0"), panels::icon!("timer0s")],
    [panels::icon!("timer1"), panels::icon!("timer1s")],
    [panels::icon!("timer2"), panels::icon!("timer2s")],
    [panels::icon!("timer3"), panels::icon!("timer3s")],
    [panels::icon!("timer4"), panels::icon!("timer4s")],
    [panels::icon!("timer5"), panels::icon!("timer5s")],
];

impl Preferences {
    pub(super) fn input_panels(&self, s: &mut Strip) {
        match self.page {
            6 => self.dock_panel(s),
            11 => self.corner_panel(s),
            12 => self.mouse_panel(s),
            _ => {}
        }
    }

    /// Five image buttons plus a text field accepting a custom millisecond value.
    /// The double-click row uses clocks 1 through 5, other rows use 0 through 4.
    pub(super) fn timers(
        &self,
        s: &mut Strip,
        field: usize,
        (x, y, spacing): (i32, i32, i32),
        (left, top, width): (i32, i32, i32),
    ) {
        let value = self.value(field).string().unwrap_or("");
        let first = usize::from(self.page == 12);
        for (j, &choice) in self.fields()[field].choices.iter().take(5).enumerate() {
            let x = x + spacing * j as i32;
            s.xpm(
                TIMERS[first + j][usize::from(value == choice)],
                x,
                y,
                (24, 24),
            );
            self.zone((x, y, 25, 25), Act::Set(field, j));
        }
        s.rect(left, top, width, 20, [255; 3]);
        s.rect(left, top, width - 1, 19, [95; 3]);
        s.rect(left + 2, top + 2, width - 4, 16, [255; 3]);
        self.text(s, (left + 3, top, width - 6, 20), value, false);
        s.label_px(
            &self.font,
            "ms",
            (left + width + 6, top + 5),
            21,
            [81, 85, 81],
            false,
            10.,
        );
        self.zone((left, top, width, 20), Act::Edit(field));
    }

    fn dock_panel(&self, s: &mut Strip) {
        for (section, title) in [
            self.tr("Clip autocollapsing delays", "Atrasos ao recolher o Clip"),
            self.tr("Clip autoraising delays", "Atrasos ao elevar o Clip"),
        ]
        .into_iter()
        .enumerate()
        {
            let top = 125 + section as i32 * 110;
            self.frame(s, (11, top, 372, 92), title);
            for i in 0..2 {
                let row = 3 + 2 * section + i;
                let y = top + 19 + 40 * i as i32;
                self.text(s, (23, y, 148, 20), self.fields()[row].title, false);
                self.timers(s, row, (171, y - 2, 26), (304, y, 41));
            }
        }
        self.frame(
            s,
            (394, 125, 115, 202),
            self.tr("Dock/Clip/Drawer", "Dock/Clip/Gaveta"),
        );
        for (i, icon) in [
            panels::icon!("dock"),
            panels::icon!("clip"),
            panels::icon!("drawer"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 137 + 62 * i as i32;
            let enabled = !yes(self.value(i));
            self.button(s, (424, y, 56, 56), "", Act::Choose(i), enabled);
            s.rect(426, y + 2, 53, 53, [174, 170, 174]);
            s.xpm(icon, 428, y + 4, (48, 48));
            if !enabled {
                s.xpm(panels::icon!("xis"), 428, y + 4, (48, 48));
            }
            if self.fields()[i].classic {
                self.text(s, (484, y + 16, 22, 20), "†", true);
            }
        }
    }

    fn corner_panel(&self, s: &mut Strip) {
        self.frame(s, (15, 124, 240, 53), "");
        self.control(s, (30, 139, 216, 24), 0);
        self.frame(
            s,
            (265, 124, 245, 53),
            self.tr("Hot Corner Delay", "Atraso dos cantos"),
        );
        self.timers(s, 1, (277, 143, 30), (430, 145, 36));
        self.frame(
            s,
            (15, 192, 240, 32),
            self.tr("Hot Corner Edge", "Tamanho do canto"),
        );
        let edge = self.value(2).string().unwrap_or("2");
        let choices = self.fields()[2].choices;
        let index = choices.iter().position(|&v| v == edge).unwrap_or(0);
        s.rect(30, 202, 80, 15, [63; 3]);
        for y in 203..216 {
            for x in (31 + y % 2..109).step_by(2) {
                s.rect(x, y, 1, 1, [174, 170, 174]);
            }
        }
        for (j, _) in choices.iter().enumerate() {
            let x = 30 + 80 * j as i32 / choices.len() as i32;
            let end = 30 + 80 * (j + 1) as i32 / choices.len() as i32;
            self.zone((x, 200, end - x, 19), Act::Set(2, j));
        }
        let handle = 31 + 58 * index as i32 / (choices.len() as i32 - 1).max(1);
        s.bevel(handle, 203, 20, 13, [174, 170, 174]);
        s.rect(handle + 9, 204, 1, 10, [0; 3]);
        self.text(s, (124, 200, 125, 19), &format!("{edge} pixels"), false);
        self.zone((124, 200, 120, 19), Act::Choose(2));

        self.frame(s, (15, 237, 240, 94), "");
        for (i, line) in [
            self.tr("Instructions", "Instruções"),
            self.tr(
                "Assign a command to a corner",
                "Atribua um comando a cada canto",
            ),
            self.tr("or leave it empty.", "ou deixe o campo vazio."),
        ]
        .into_iter()
        .enumerate()
        {
            self.text(s, (34, [248, 279, 295][i], 215, 20), line, false);
        }

        self.frame(
            s,
            (265, 192, 245, 139),
            self.tr("Hot Corner Actions", "Ações dos cantos"),
        );
        // Like XCopyArea in HotCornerShortcuts.c, split the original panel
        // image into its four quadrants in TL, TR, BL, BR order.
        let mut icon = Strip::new(48, 48, 0, [80, 80, 117]);
        icon.xpm(panels::icon!("hotcorners"), 0, 0, (48, 48));
        let mut pixels = [0; 48 * 48 * 4];
        icon.copy_xrgb(&mut pixels);
        for (i, y) in [202, 232, 262, 292].into_iter().enumerate() {
            let start = (i % 2) * 24 + (i / 2) * 24 * 48;
            for v in 0..24 {
                for u in 0..24 {
                    let offset = (start + v * 48 + u) * 4;
                    let [_, r, g, b] =
                        u32::from_ne_bytes(pixels[offset..offset + 4].try_into().unwrap())
                            .to_be_bytes();
                    s.rect(275 + u as i32, y + v as i32, 1, 1, [r, g, b]);
                }
            }
            self.zone((275, y, 24, 24), Act::Edit(3 + i));
            self.control(s, (315, y + 2, 180, 20), 3 + i);
        }
    }

    fn mouse_panel(&self, s: &mut Strip) {
        self.frame(
            s,
            (9, 120, 219, 38),
            self.tr("Mouse Grab Modifier †", "Modificador do mouse †"),
        );
        self.control(s, (29, 129, 178, 20), 9);
        self.frame(
            s,
            (9, 169, 219, 77),
            self.tr("Mouse Speed", "Velocidade do mouse"),
        );
        s.xpm(panels::icon!("mousespeed"), 18, 183, (40, 44));
        // The X11 panel queries XGetPointerControl. Wayland nested mode
        // receives coordinates after the host has applied its acceleration.
        self.text(
            s,
            (63, 185, 160, 20),
            self.tr("Adjust acceleration in", "Ajuste a aceleração nas"),
            true,
        );
        self.text(
            s,
            (63, 205, 160, 20),
            self.tr("host mouse settings.", "preferências do sistema."),
            true,
        );
        self.frame(
            s,
            (9, 257, 219, 72),
            self.tr("Double-Click Delay", "Intervalo de duplo clique"),
        );
        self.timers(s, 0, (27, 267, 40), (139, 299, 40));
        self.button(
            s,
            (29, 297, 84, 24),
            self.tr("Test", "Testar"),
            Act::TestClick,
            self.test_on,
        );
        self.frame(
            s,
            (236, 120, 276, 209),
            self.tr("Workspace Mouse Actions", "Ações do mouse na área"),
        );
        self.control(s, (246, 126, 253, 21), 1);
        for i in 2..9 {
            let y = 149 + 25 * (i - 2) as i32;
            self.text(s, (243, y, 111, 20), self.fields()[i].title, true);
            self.control(s, (357, y, 145, 20), i);
        }
    }

    pub(super) fn test_click(&mut self) {
        let now = std::time::Instant::now();
        let delay = self
            .value(0)
            .string()
            .and_then(|s| s.parse().ok())
            .unwrap_or(250);
        if self
            .test_click
            .is_some_and(|at| now.duration_since(at) <= std::time::Duration::from_millis(delay))
        {
            self.test_on = !self.test_on;
            self.test_click = None;
        } else {
            self.test_click = Some(now);
        }
    }
}
