//! Full-size panels from Preferences.c, Workspace.c and Configurations.c.
use super::*;

const SPEEDS: [(&str, &str); 5] = [
    (panels::icon!("speed0"), panels::icon!("speed0s")),
    (panels::icon!("speed1"), panels::icon!("speed1s")),
    (panels::icon!("speed2"), panels::icon!("speed2s")),
    (panels::icon!("speed3"), panels::icon!("speed3s")),
    (panels::icon!("speed4"), panels::icon!("speed4s")),
];

// Configurations.c shows the two scaling algorithms on the same 24px image.
fn smooth_sample(s: &mut Strip, x: i32, y: i32, enabled: bool) {
    let source = panels::icon!("smooth");
    if !enabled {
        s.xpm(source, x, y, (61, 61));
        return;
    }
    static SCALED: std::sync::OnceLock<image::RgbImage> = std::sync::OnceLock::new();
    let scaled = SCALED.get_or_init(|| {
        let mut tile = Strip::new(24, 24, 0, [174, 170, 174]);
        tile.xpm(source, 0, 0, (24, 24));
        let mut bytes = [0; 24 * 24 * 4];
        tile.copy_xrgb(&mut bytes);
        let original = image::RgbImage::from_fn(24, 24, |x, y| {
            let i = ((y * 24 + x) * 4) as usize;
            let [_, r, g, b] =
                u32::from_ne_bytes(bytes[i..i + 4].try_into().unwrap()).to_be_bytes();
            image::Rgb([r, g, b])
        });
        image::imageops::resize(&original, 61, 61, image::imageops::FilterType::Triangle)
    });
    for (dx, dy, pixel) in scaled.enumerate_pixels() {
        s.rect(x + dx as i32, y + dy as i32, 1, 1, pixel.0);
    }
}

impl Preferences {
    pub(super) fn other_panels(&self, s: &mut Strip) {
        match self.page {
            4 => self.ergonomics(s),
            7 => self.workspaces(s),
            8 => self.configurations(s),
            _ => {}
        }
    }

    fn other_choice(&self, index: usize) -> usize {
        let options = self.fields()[index].choices;
        let name = self.value(index).string().unwrap_or_default();
        options
            .iter()
            .position(|opt| opt.eq_ignore_ascii_case(name))
            .unwrap_or(0)
    }

    fn value_scale(&self, s: &mut Strip, r: Rect, index: usize) {
        let (x, y, w, h) = r;
        let n = self.fields()[index].choices.len() as i32;
        s.rect(x, y, w, h, [255; 3]);
        s.rect(x, y, w - 1, h - 1, [0; 3]);
        for i in 1..h - 1 {
            for j in 1..w - 1 {
                let shade = if (i + j) % 2 == 0 { 42 } else { 121 };
                s.rect(x + j, y + i, 1, 1, [shade; 3]);
            }
        }
        let thumb = x + 1 + self.other_choice(index) as i32 * (w - 20) / (n - 1);
        s.bevel(thumb, y + 1, 18, h - 2, [174, 170, 174]);
        s.rect(thumb + 8, y + 2, 1, h - 4, [255; 3]);
        s.rect(thumb + 9, y + 2, 1, h - 4, [85; 3]);
        for i in 0..n {
            let start = i * w / n;
            self.zone(
                (x + start, y, (i + 1) * w / n - start, h),
                Act::Set(index, i as usize),
            );
        }
    }

    fn ergonomics(&self, s: &mut Strip) {
        for (i, y, title) in [
            (3, 116, self.tr("Size Display †", "Exibição do tamanho †")),
            (
                2,
                175,
                self.tr("Position Display †", "Exibição da posição †"),
            ),
        ] {
            self.frame(s, (15, y, 255, 49), title);
            self.control(s, (29, y + 18, 227, 20), i);
        }
        self.frame(
            s,
            (285, 116, 220, 128),
            self.tr("Show balloon for… †", "Mostrar dicas para… †"),
        );
        for (i, label) in [
            self.tr("incomplete window titles", "títulos de janela incompletos"),
            self.tr("miniwindow titles", "títulos de miniaturas"),
            self.tr("application/dock icons", "ícones de aplicativos e Dock"),
            self.tr("internal help", "ajuda interna"),
        ]
        .iter()
        .enumerate()
        {
            self.check(
                s,
                (296, 134 + i as i32 * 26, 202, 20),
                label,
                yes(self.value(i + 4)),
                Act::Choose(i + 4),
            );
        }
        self.frame(
            s,
            (15, 234, 255, 94),
            self.tr("AppIcon bouncing †", "Saltos dos ícones †"),
        );
        for (i, label) in [
            self.tr("Disable AppIcon bounce", "Desativar saltos dos ícones"),
            self.tr(
                "Bounce when attention is needed",
                "Saltar quando houver um alerta",
            ),
            self.tr("Raise AppIcon when bouncing", "Elevar ícone ao saltar"),
        ]
        .iter()
        .enumerate()
        {
            self.check(
                s,
                (24, 248 + i as i32 * 26, 237, 26),
                label,
                yes(self.value(i + 8)),
                Act::Choose(i + 8),
            );
        }
        self.frame(
            s,
            (285, 253, 220, 75),
            self.tr("Workspace border", "Margem da área de trabalho"),
        );
        self.value_scale(s, (296, 273, 80, 15), 1);
        let size = self.other_choice(1);
        let caption = match size {
            0 => self.tr("OFF", "Desligada").to_owned(),
            1 => "1 pixel".into(),
            _ => format!("{size} pixels"),
        };
        self.text(s, (390, 270, 110, 21), &caption, false);
        // WM stores the two independent checkboxes in one four-way enum.
        let border = self.other_choice(0);
        for (bit, x, title) in [
            (1, 296, self.tr("Left/Right", "Laterais")),
            (2, 395, self.tr("Top/Bottom", "Topo e base")),
        ] {
            self.check(
                s,
                (x, 291, 98, 30),
                title,
                border & bit != 0,
                Act::Set(0, border ^ bit),
            );
        }
    }

    fn workspaces(&self, s: &mut Strip) {
        self.frame(
            s,
            (15, 116, 490, 215),
            self.tr("Workspace Navigation", "Navegação entre áreas de trabalho"),
        );
        for (i, y, icon, label) in [
            (
                0,
                148,
                panels::icon!("cycleworkspaces"),
                self.tr(
                    "Wrap to the first workspace from the last workspace",
                    "Voltar à primeira área de trabalho depois da última",
                ),
            ),
            (
                2,
                191,
                panels::icon!("dontlinkworkspaces"),
                self.tr(
                    "Switch workspaces while dragging windows †",
                    "Trocar de área ao arrastar janelas †",
                ),
            ),
            (
                1,
                233,
                panels::icon!("advancetonewworkspace"),
                self.tr(
                    "Automatically create new workspaces †",
                    "Criar novas áreas de trabalho automaticamente †",
                ),
            ),
        ] {
            s.xpm(icon, 32, y - 22, (44, 44));
            let active = yes(self.value(i)) ^ (i == 2);
            self.check(s, (90, y - 16, 406, 32), label, active, Act::Choose(i));
            self.zone((32, y - 20, 44, 40), Act::Choose(i));
        }
        s.xpm(panels::icon!("workspacename"), 30, 255, (50, 40));
        self.text(
            s,
            (90, 260, 269, 30),
            self.tr(
                "Position of workspace name display †",
                "Posição do nome da área de trabalho †",
            ),
            false,
        );
        self.control(s, (365, 265, 125, 20), 3);
    }

    fn configurations(&self, s: &mut Strip) {
        for (i, y, title) in [
            (
                3,
                116,
                self.tr("Icon Slide Speed †", "Deslizamento dos ícones †"),
            ),
            (
                4,
                170,
                self.tr("Shade Animation Speed †", "Velocidade ao enrolar †"),
            ),
        ] {
            self.frame(s, (13, y, 212, 45), title);
            let selected = self.other_choice(i);
            for (k, (normal, pressed)) in SPEEDS.iter().enumerate() {
                let x = 19 + k as i32 * 40;
                let active = selected == k;
                self.button(s, (x, y + 15, 40, 24), "", Act::Set(i, k), active);
                s.xpm(
                    if active { pressed } else { normal },
                    x + 8,
                    y + 16,
                    (22, 22),
                );
            }
        }
        self.frame(
            s,
            (235, 116, 173, 100),
            self.tr("Animations †", "Animações †"),
        );
        for (i, x, icon, label) in [
            (
                1,
                250,
                panels::icon!("animations"),
                self.tr("Animations", "Animações"),
            ),
            (
                2,
                329,
                panels::icon!("moreanim"),
                self.tr("Superfluous", "Efeitos"),
            ),
        ] {
            let active = yes(self.value(i)) ^ (i == 1);
            self.button(s, (x, 138, 64, 64), "", Act::Choose(i), active);
            s.xpm(icon, x + 10, 140, (44, 44));
            if !active {
                s.xpm(panels::icon!("xis"), x + 10, 140, (44, 44));
            }
            s.label_px(&self.font, label, (x + 1, 186), 61, [0; 3], true, 9.);
        }
        self.frame(
            s,
            (416, 116, 94, 100),
            self.tr("Smooth Scaling", "Suavização"),
        );
        let active = yes(self.value(0));
        self.button(s, (431, 138, 64, 64), "", Act::Choose(0), active);
        smooth_sample(s, 432, 139, active);

        self.frame(
            s,
            (13, 225, 212, 97),
            self.tr("Titlebar Style †", "Estilo da barra de título †"),
        );
        let style = self.other_choice(7);
        for (i, icon) in [
            panels::icon!("oldstyle"),
            panels::icon!("newstyle"),
            panels::icon!("nextstyle"),
        ]
        .iter()
        .enumerate()
        {
            let x = 29 + 60 * i as i32;
            self.button(s, (x, 257, 60, 40), "", Act::Set(7, i), style == i);
            s.xpm(icon, x + 11, 260, (38, 33));
        }
        self.frame(
            s,
            (235, 225, 275, 97),
            self.tr("Dithering colormap for 8bpp †", "Mapa de cores de 8 bits †"),
        );
        self.check(
            s,
            (250, 240, 253, 32),
            self.tr(
                "Disable dithering in any visual/depth",
                "Desativar pontilhado em todas as cores",
            ),
            yes(self.value(5)),
            Act::Choose(5),
        );
        let size = self.other_choice(6) + 2;
        self.text(s, (333, 273, 75, 16), &size.pow(3).to_string(), true);
        self.value_scale(s, (325, 290, 95, 16), 6);
        for (x, first, last) in [
            (
                240,
                self.tr("More colors", "Mais cores"),
                self.tr("for apps", "para aplicativos"),
            ),
            (
                425,
                self.tr("More colors", "Mais cores"),
                self.tr("for Window Maker", "para Window Maker"),
            ),
        ] {
            s.label_px(&self.font, first, (x, 278), 81, [0; 3], true, 9.);
            s.label_px(&self.font, last, (x, 290), 81, [0; 3], true, 8.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_and_configuration_artwork_decodes() {
        let mut strip = Strip::new(64, 64, 0, [174, 170, 174]);
        for source in [
            panels::icon!("cycleworkspaces"),
            panels::icon!("dontlinkworkspaces"),
            panels::icon!("advancetonewworkspace"),
            panels::icon!("workspacename"),
            panels::icon!("animations"),
            panels::icon!("moreanim"),
            panels::icon!("smooth"),
            panels::icon!("xis"),
            panels::icon!("oldstyle"),
            panels::icon!("newstyle"),
            panels::icon!("nextstyle"),
        ]
        .into_iter()
        .chain(SPEEDS.into_iter().flat_map(|(a, b)| [a, b]))
        {
            assert!(strip.xpm(source, 0, 0, (48, 48)).is_some());
        }
        let mut bytes = [[0; 64 * 64 * 4]; 2];
        for (i, dst) in bytes.iter_mut().enumerate() {
            smooth_sample(&mut strip, 1, 1, i != 0);
            strip.copy_xrgb(dst);
        }
        assert!(bytes[0] != bytes[1]);
    }
}
