//! Layout and item pads of WPrefs.app/Menu.c, using a synchronized child
//! surface for the menu that WPrefs.app/editmenu.c places beside WPrefs.
use super::*;
use wmaker_wayland::widgets::text_width;
const DARK: [u8; 3] = [81, 85, 81];

fn frame(s: &mut Strip, (x, y, w, h): Rect) {
    for (n, c) in [(0, WHITE), (1, DARK)] {
        s.rect(x + n, y + n, w - 1, 1, c);
        s.rect(x + n, y + n, 1, h - 1, c);
        s.rect(x + n, y + h - 2 + n, w - 1, 1, c);
        s.rect(x + w - 2 + n, y + n, 1, h - 1, c);
    }
}
fn row(s: &mut Strip, font: &FontArc, (x, y, w, _): Rect, item: &Value, active: bool) {
    let header = item.string().is_some();
    let bg = if active {
        WHITE
    } else if header {
        BLACK
    } else {
        GREY
    };
    s.bevel(x, y, w, STEP, bg);
    s.label_px(
        font,
        title(item),
        (x + 6, y + 4),
        w - 22,
        if header && !active { WHITE } else { BLACK },
        false,
        11.,
    );
    if submenu(item) {
        for k in 0..6 {
            s.rect(x + w - 12 + k, y + 6 + k, 1, 1, DARK);
            s.rect(x + w - 12 + k, y + 15 - k, 1, 1, WHITE);
        }
        s.rect(x + w - 13, y + 6, 1, 10, BLACK);
    } else if Info::parse(item).is_some_and(|v| !matches!(v.kind, Kind::Internal(_) | Kind::Exec)) {
        s.rect(x + w - 13, y + 10, 7, 1, BLACK);
        s.rect(x + w - 10, y + 7, 1, 7, BLACK);
    }
}
impl Editor {
    pub fn auxiliary(
        &self,
        font: &FontArc,
        bold: &FontArc,
        w: i32,
        h: i32,
        density: i32,
        output_width: i32,
    ) -> Option<Auxiliary> {
        self.file.as_ref()?;
        if self.confirm {
            return None;
        }
        let items = self.items();
        let width = (items
            .iter()
            .map(|v| {
                text_width(
                    if v.string().is_some() { bold } else { font },
                    title(v),
                    11.,
                )
            })
            .max()
            .unwrap_or(0)
            + 32)
            .clamp(100, 200);
        let max_rows = ((h - 16) / STEP).max(2) as usize;
        let height = items.len().min(max_rows) as i32 * STEP;
        let side = ((output_width - w) / 2 - 48).max(0);
        let (x, y) = self.pos.unwrap_or(if side >= width + 10 {
            (-width - 10, 7)
        } else {
            (w - width - 12, 8)
        });
        let x = x.clamp(-side, w - width + side);
        let y = y.clamp(0, (h - height).max(0));
        self.side.set((x, y, width, height));
        let mut image = Strip::scaled(width, height, 0, BLACK, density);
        for (j, (i, item)) in items
            .iter()
            .enumerate()
            .take(1)
            .chain(items.iter().enumerate().skip(self.scroll + 1))
            .take(max_rows)
            .enumerate()
        {
            let dy = j as i32 * STEP;
            row(
                &mut image,
                if i == 0 { bold } else { font },
                (0, dy, width, STEP),
                item,
                i != 0 && i == self.selected,
            );
            if let Some(edit) = self
                .edit
                .as_ref()
                .filter(|e| e.slot == 0 && i == self.selected)
            {
                image.rect(1, dy + 1, width - 2, STEP - 2, WHITE);
                image.label_px(
                    font,
                    &edit.display(width - 10),
                    (5, dy + 4),
                    width - 10,
                    BLACK,
                    false,
                    11.,
                );
            }
        }
        if self
            .drag
            .as_ref()
            .is_some_and(|d| d.moved && !matches!(d.source, Source::Title(..)))
            && hit(self.side.get(), self.pointer)
        {
            let line = ((self.pointer.1 - y + STEP / 2) / STEP * STEP)
                .max(STEP)
                .min(height - 2);
            image.rect(0, line, width, 2, BLACK);
        }
        Some(Auxiliary {
            x,
            y,
            width,
            height,
            image,
        })
    }
    fn zone(&self, r: Rect, a: Action) {
        self.hits.borrow_mut().push((r, a));
    }
    pub fn draw(
        &self,
        s: &mut Strip,
        font: &FontArc,
        bold: &FontArc,
        w: i32,
        top: i32,
        height: i32,
    ) {
        self.hits.borrow_mut().clear();
        self.bounds.set((w, height));
        let tr = |en, pt| self.tr(en, pt);
        let text =
            |s: &mut Strip, t: &str, x, y, w| s.label_px(font, t, (x, y), w, BLACK, false, 11.);
        let btn = |s: &mut Strip, (x, y, w, h): Rect, t: &str, a: Action| {
            s.bevel(x, y, w, h, GREY);
            s.label_px(font, t, (x + 2, y + (h - 14) / 2), w - 4, BLACK, true, 11.);
            self.zone((x, y, w, h), a);
        };
        if self.file.is_none() {
            text(
                s,
                tr("Read-only menu", "Menu somente para leitura"),
                14,
                top + 20,
                w - 28,
            );
            text(
                s,
                tr(
                    "Check WMRootMenu for an external file or unsupported syntax.",
                    "Verifique se WMRootMenu usa arquivo externo ou formato incompatível.",
                ),
                14,
                top + 45,
                w - 28,
            );
            return;
        }
        let width = (w * 150 / 520).min(150);
        let names = [
            tr("New Items", "Novos itens"),
            tr("Sample Commands", "Exemplos de comandos"),
            tr("Sample Submenus", "Exemplos de submenus"),
        ];
        let y = top + 9;
        s.bevel(10, y, width, 20, GREY);
        text(s, names[self.pad], 16, y + 3, width - 23);
        s.rect(width - 4, y + 6, 9, 7, BLACK);
        s.rect(width - 4, y + 6, 8, 6, WHITE);
        s.rect(width - 3, y + 6, 7, 4, DARK);
        self.zone((10, y, width, 20), Action::Choose);
        let pad_y = top + 39;
        let pad_h = height - 32;
        let pad = &self.palettes[self.pad];
        let count = (pad_h / STEP).max(1) as usize;
        let mut left = 10;
        if self.pad != 0 {
            s.rect(left, pad_y, 18, pad_h - 12, DARK);
            btn(
                s,
                (left, pad_y + pad_h - 48, 18, 18),
                "▲",
                Action::Scroll(-1),
            );
            btn(
                s,
                (left, pad_y + pad_h - 30, 18, 18),
                "▼",
                Action::Scroll(1),
            );
            left += 20;
        }
        let offset = self.offset.min(pad.len().saturating_sub(count));
        for (j, item) in pad.iter().skip(offset).take(count).enumerate() {
            let r = (left, pad_y + j as i32 * STEP, width + 10 - left, STEP);
            row(s, font, r, item, false);
            self.zone(
                (r.0, r.1, r.2, r.3.min(top + height - r.1)),
                Action::Template(j + offset),
            );
        }
        // The fixed-height item pad is clipped by WPrefs' panel box.
        s.rect(10, top + height, width, 7, GREY);
        if self.choosing {
            for (i, name) in names.iter().enumerate() {
                btn(s, (10, y + i as i32 * 21, width, 21), name, Action::Pad(i));
            }
        }
        let x = width + 20;
        let fw = w - x - 8;
        let y = top + 4;
        let fh = height - 10;
        frame(s, (x, y, fw, fh));
        let Some(info) = self.info() else {
            let instructions=tr("Instructions:\n\n - drag items from the left to the menu to add new items\n - drag items out of the menu to remove items\n - drag items in menu to change their position\n - drag items with Control pressed to copy them\n - double click in a menu item to change the label\n - click on a menu item to change related information\n\nWhen saved, the menu will be written to the file",
            "Instruções:\n\n - arraste itens da esquerda para o menu para adicioná-los\n - arraste itens para fora do menu para removê-los\n - arraste itens no menu para mudar sua posição\n - arraste com Control pressionado para copiar\n - dê dois cliques em um item para mudar seu nome\n - clique em um item para alterar suas informações\n\nAo salvar, o menu será gravado no arquivo");
            let dy = ((fh - 20) / 12).clamp(10, 16);
            for (i, line) in instructions.lines().enumerate() {
                text(s, line, x + 11, y + fh - 12 - (11 - i as i32) * dy, fw - 20);
            }
            if let Some(f) = &self.file {
                text(
                    s,
                    &format!("\"{}\".", f.display()),
                    x + 11,
                    y + fh - 12 - dy,
                    fw - 20,
                );
            }
            self.draw_drag(s, font);
            return;
        };
        let heading = match info.kind {
            Kind::Exec => tr("Execute Program", "Executar programa"),
            Kind::External => tr("Open a Submenu", "Abrir submenu"),
            Kind::Pipe(false) => tr("Program Generated Submenu", "Submenu gerado por programa"),
            Kind::Pipe(true) => tr(
                "Program Generated Proplist Submenu",
                "Submenu PL gerado por programa",
            ),
            Kind::Directory => tr("Directory Contents Menu", "Menu de conteúdo da pasta"),
            Kind::Workspaces => tr("Open Workspaces Submenu", "Abrir áreas de trabalho"),
            Kind::Windows => tr("Open Window List Submenu", "Abrir lista de janelas"),
            Kind::Internal(_) => tr("Perform Internal Command", "Comando interno"),
        };
        let caption = format!("{}: {heading}", title(&self.items()[self.selected]));
        let cw = (text_width(font, &caption, 11.) + 8).min(fw - 10);
        s.rect(x + (fw - cw) / 2, y, cw, 2, GREY);
        s.label_px(
            font,
            &caption,
            (x + (fw - cw) / 2, y - 7),
            cw,
            BLACK,
            true,
            11.,
        );
        let compact = fh < 200;
        let inset = if compact { 4 } else { 10 };
        let left = x + inset;
        let iw = fw - inset * 2;
        let field = |s: &mut Strip, slot: usize, y: i32, width: i32, value: &str| {
            let edit = self.edit.as_ref().filter(|v| v.slot == slot);
            s.rect(left + inset, y, width, 20, BLACK);
            s.rect(
                left + inset + 1,
                y + 1,
                width - 2,
                18,
                if edit.is_some() { WHITE } else { [229; 3] },
            );
            text(
                s,
                &edit.map_or_else(|| value.to_owned(), |v| v.display(width - 7)),
                left + inset + 4,
                y + 3,
                width - 7,
            );
            self.zone((left + inset, y, width, 20), Action::Edit(slot));
        };
        let group = |s: &mut Strip, label: &str, y: i32, h: i32| {
            frame(s, (left, y, iw, h));
            let bw = (text_width(font, label, 11.) + 8).min(iw - 12);
            s.rect(left + (iw - bw) / 2, y, bw, 2, GREY);
            s.label_px(
                font,
                label,
                (left + (iw - bw) / 2, y - 7),
                bw,
                BLACK,
                true,
                11.,
            );
        };
        let check = |s: &mut Strip, t: &str, y: i32| {
            s.bevel(left + inset, y, 16, 16, GREY);
            if info.checked {
                text(s, "✓", left + inset + 2, y, 14);
            }
            text(s, t, left + inset + 22, y, iw - 30);
            self.zone((left + inset, y, iw - 12, 18), Action::Check);
        };
        let fy = if compact { 12 } else { 20 };
        match info.kind {
            Kind::Exec => {
                group(
                    s,
                    tr("Program to Run", "Programa a executar"),
                    y + fy,
                    fy + 30,
                );
                field(s, 2, y + fy * 2, iw - 2 * inset, &info.command);
            }
            Kind::Internal(i) => {
                let lines = if compact { 2 } else { 4 };
                for j in 0..lines {
                    let row = self.cmd_offset + j;
                    let (_, en, pt) = INTERNAL[row];
                    let yy = y + fy + j as i32 * 19;
                    s.rect(
                        left + 19,
                        yy,
                        iw - 19,
                        19,
                        if row == i { WHITE } else { GREY },
                    );
                    text(s, tr(en, pt), left + 23, yy + 3, iw - 25);
                    self.zone((left + 19, yy, iw - 19, 19), Action::Internal(row));
                }
                s.rect(left, y + fy, 18, lines as i32 * 19, DARK);
                for j in 0..=1 {
                    btn(
                        s,
                        (left, y + fy + (lines as i32 - 2 + j) * 19, 18, 19),
                        if j == 0 { "▲" } else { "▼" },
                        Action::Commands(2 * j - 1),
                    );
                }
                let y = y + fy + lines as i32 * 19 + 10;
                if matches!(i, 3 | 4) {
                    check(s, tr("Do not confirm action", "Não confirmar ação"), y);
                }
                if i == 6 {
                    if !compact {
                        group(
                            s,
                            tr("Window Manager to Start", "Gerenciador a iniciar"),
                            y,
                            50,
                        );
                    }
                    field(
                        s,
                        2,
                        y + if compact { 0 } else { 20 },
                        iw - 2 * inset,
                        &info.command,
                    );
                }
            }
            Kind::Pipe(_) | Kind::External => {
                let pipe = matches!(info.kind, Kind::Pipe(_));
                group(
                    s,
                    if pipe {
                        tr("Command", "Comando")
                    } else {
                        tr("Path for Menu", "Caminho do menu")
                    },
                    y + fy * 2,
                    (fh - fy * 3).min(150),
                );
                field(s, 2, y + fy * 3, iw - 2 * inset, &info.command);
                if !compact {
                    let msg = if pipe {
                        tr("Enter a command that outputs a menu\ndefinition to stdout when invoked.","Digite um comando que imprima a definição\nde um menu na saída padrão.")
                    } else {
                        tr("Enter the path for a file containing a menu\nor a list of directories with the programs you\nwant to have listed in the menu. Ex:\n~/GNUstep/Library/WindowMaker/menu\nor\n/usr/bin ~/xbin","Digite o caminho de um arquivo de menu\nou uma lista de pastas com programas.\nExemplo\n~/GNUstep/Library/WindowMaker/menu\nou\n/usr/bin ~/xbin")
                    };
                    for (j, line) in msg.lines().enumerate() {
                        text(s, line, left + inset, y + 90 + j as i32 * 15, iw - 20);
                    }
                }
                if pipe {
                    check(
                        s,
                        tr(
                            "Cache menu contents after first use",
                            "Guardar menu após o primeiro uso",
                        ),
                        y + fh - 55,
                    );
                }
            }
            Kind::Directory => {
                group(
                    s,
                    tr("Command to Open Files", "Comando para abrir arquivos"),
                    y + fy,
                    fh / 2 - fy - 6,
                );
                field(s, 2, y + fy * 2, iw - 2 * inset, &info.command);
                group(
                    s,
                    tr("Directories with Files", "Pastas com arquivos"),
                    y + fh / 2 + 8,
                    fh / 2 - 14,
                );
                field(s, 3, y + fh / 2 + 8 + fy, iw - 2 * inset, &info.directories);
                check(
                    s,
                    tr(
                        "Strip extensions from file names",
                        "Retirar extensões dos nomes",
                    ),
                    y + fh - 30,
                );
            }
            _ => {}
        }
        if matches!(info.kind, Kind::Exec | Kind::Internal(_)) {
            let cy = y + fh - 40;
            group(
                s,
                tr("Keyboard Shortcut", "Atalho de teclado"),
                cy - fy,
                fy + 31,
            );
            let bw = ((iw - 80) / 2).min(70);
            field(s, 1, cy, iw - inset * 2 - 2 * bw - 10, &info.shortcut);
            btn(
                s,
                (left + iw - inset - 2 * bw - 5, cy - 2, bw, 24),
                tr("Clear", "Limpar"),
                Action::Clear,
            );
            btn(
                s,
                (left + iw - inset - bw, cy - 2, bw, 24),
                if self.capturing {
                    "…"
                } else {
                    tr("Capture", "Capturar")
                },
                Action::Capture,
            );
        }
        self.draw_drag(s, bold);
    }
    fn draw_drag(&self, s: &mut Strip, font: &FontArc) {
        if let Some(d) = self.drag.as_ref().filter(|d| d.moved) {
            let item = match d.source {
                Source::Palette(i) => &self.palettes[self.pad][i],
                Source::Row(i) => &self.items()[i],
                Source::Title(..) => return,
            };
            row(
                s,
                font,
                (self.pointer.0 - 65, self.pointer.1 - 10, 130, STEP),
                item,
                false,
            );
        }
        if self.confirm {
            let (w, h) = self.bounds.get();
            let y = if h < 160 { 75 } else { 145 };
            let x = (w - 300) / 2;
            s.bevel(x, y, 300, 114, GREY);
            for (i,line) in self.tr("Remove Submenu\nRemoving this item will destroy all items inside\nthe submenu. Do you really want to do that?","Remover submenu\nTodos os itens deste submenu serão excluídos.\nDeseja continuar?").lines().enumerate(){
                s.label_px(font,line,(x+5,y+10+18*i as i32),290,BLACK,true,11.);
            }
            for (i, t) in [self.tr("Yes", "Sim"), self.tr("No", "Não")]
                .iter()
                .enumerate()
            {
                let left = x + 45 + i as i32 * 115;
                s.bevel(left, y + 76, 95, 24, GREY);
                s.label_px(font, t, (left, y + 81), 95, BLACK, true, 11.);
                self.zone((left, y + 76, 95, 24), Action::Confirm(i == 0));
            }
        }
    }
}
