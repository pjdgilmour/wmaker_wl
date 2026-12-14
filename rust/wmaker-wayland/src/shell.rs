//! Window Maker desktop controls, composited directly with Wayland surfaces.
use crate::rootmenu::{Contents, Entry, Pending, Source};
use crate::{
    desktop::mapped,
    frame::{FrameElement, Strip, Target},
    plist::Value,
    WindowMaker,
};
use clip_rs::port::{
    wm_clip_button, wm_clip_size, wm_clip_triangle, CLIP_FORWARD, CLIP_IDLE, CLIP_REWIND,
};
use smithay::{
    backend::renderer::{
        element::{
            memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
            Kind,
        },
        ImportAll, ImportMem,
    },
    desktop::Window,
    input::keyboard::Keysym,
    reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State,
    utils::{Logical, Point, Rectangle, Serial},
    wayland::{compositor::with_states, shell::xdg::XdgToplevelSurfaceData},
};
use std::{cell::RefCell, collections::HashMap, process::Child};
use wmaker_wayland::shortcuts::{Shortcut, WindowOption};

type Pos = Point<i32, Logical>;
type Rect = Rectangle<i32, Logical>;
const HEADER: i32 = 26;
const ROW: i32 = 23;
#[cfg(test)]
const GREY: [u8; 3] = [170; 3];

use wmaker_wayland::session::{self, Edit};

use crate::menu_command::{self, Expansion, Selection, Step};
#[derive(Clone)]
enum Prompt {
    Argument(Expansion),
    Run,
    Add,
    Rename,
}

#[derive(Clone)]
pub enum Action {
    Disabled,
    Dynamic(Source),
    Expand(Expansion, String),
    SelectWindow(Window),
    WindowOptions(Window),
    OtherMax(Window),
    Geometry(Window, Shortcut),
    Toggle(Window, WindowOption),
    Assign(Window, usize),
    NewWorkspace,
    DeleteLast,
    Refresh,
    SaveSession,
    ClearSession,
    ConfirmClear,
    ClipMenu,
    DockMenu(Option<usize>),
    AddLauncher,
    Rename,
    EditState(Edit),
    Applications,
    Terminal,
    Run,
    Dismiss,
    Windows,
    Workspaces,
    Workspace(usize),
    Focus(Window),
    WindowMenu(Window),
    Mini(Window),
    Maximize(Window),
    NextMonitor(Window),
    Close(Window),
    Shade(Window),
    MoveTo(Window),
    Send(Window, usize),
    Launch(Vec<String>),
    Submenu(Value, bool),
    Arrange,
    Exit,
    ConfirmExit,
}

type Items = Vec<(String, Action)>;

impl Action {
    fn cascade(&self) -> bool {
        matches!(
            self,
            Self::Dynamic(_)
                | Self::WindowOptions(_)
                | Self::OtherMax(_)
                | Self::Windows
                | Self::Workspaces
                | Self::Submenu(..)
                | Self::MoveTo(_)
        )
    }
}

pub struct Menu {
    pending: Option<Pending>,
    parent: Option<Box<Menu>>,
    title: String,
    command: Option<(Prompt, String)>,
    items: Items,
    bounds: Rect,
    selected: Option<usize>,
    first: usize,
    image: RefCell<Option<MemoryRenderBuffer>>,
}

impl Menu {
    fn key(&self) -> Vec<usize> {
        let mut path: Vec<_> = self.chain().filter_map(|m| m.selected).collect();
        path.reverse();
        path
    }
    fn row(&self, pos: Pos) -> Option<usize> {
        let y = pos.y - self.bounds.loc.y;
        if !self.bounds.contains(pos) || y < HEADER {
            return None;
        }
        let i = self.first + ((y - HEADER) / ROW) as usize;
        (i < self.items.len()).then_some(i)
    }
    fn select(&mut self, selected: Option<usize>) {
        if self.selected == selected {
            return;
        }
        self.pending = None;
        self.selected = selected;
        if let Some(i) = selected {
            let rows = ((self.bounds.size.h - HEADER) / ROW).max(1) as usize;
            self.first = self.first.min(i).max((i + 1).saturating_sub(rows));
        }
        *self.image.get_mut() = None;
    }
    fn chain(&self) -> impl Iterator<Item = &Menu> {
        std::iter::successors(Some(self), |m| m.parent.as_deref())
    }
    pub fn step(&mut self, down: bool) {
        let n = self.items.len();
        if n == 0 {
            return;
        }
        let i = match (self.selected, down) {
            (None, true) => 0,
            (None, false) => n - 1,
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
        };
        self.select(Some(i));
    }
    fn draw(&self, wm: &WindowMaker) -> MemoryRenderBuffer {
        let w = self.bounds.size.w;
        let h = self.bounds.size.h;
        let style = &wm.preferences.menu_theme;
        let mut canvas = Strip::scaled(w, h, 0, [0; 3], wm.preferences.scale.ceil() as i32);
        if let Some(title) = wm
            .preferences
            .frame
            .texture("MenuTitleBack", w - 2, HEADER - 1)
        {
            let mut title = title;
            title.texture_bevel(bevel_rs::port::RBEV_RAISED2);
            canvas.sample_at(&title, 1, 1);
        } else {
            canvas.bevel(1, 1, w - 2, HEADER - 1, style.heading);
        }
        if let Some(font) = &style.title.font {
            canvas.label_px(
                font,
                &self.title,
                (7, 6),
                w - 12,
                style.title.color,
                false,
                style.title.px,
            );
        }
        if let Some((_, command)) = &self.command {
            let line = if let Some((caption, _)) = self.items.get(1) {
                canvas.rect(1, HEADER, w - 2, ROW, style.back);
                if let Some(font) = &style.text.font {
                    canvas.label_px(
                        font,
                        caption,
                        (6, HEADER + 3),
                        w - 10,
                        style.text.color,
                        false,
                        style.text.px,
                    );
                }
                HEADER + ROW
            } else {
                HEADER
            };
            canvas.rect(1, line, w - 2, ROW, style.highlight);
            if let Some(font) = &style.text.font {
                let start = command
                    .char_indices()
                    .rev()
                    .nth(23)
                    .map(|(i, _)| i)
                    .unwrap_or(0);
                canvas.label_px(
                    font,
                    &format!("{}▏", &command[start..]),
                    (6, line + 4),
                    w - 10,
                    style.selected,
                    false,
                    style.text.px,
                );
            }
            return canvas.buffer();
        }
        let (light, dim) = wmaker_wayland::widgets::relief_colors(style.back);
        let continuous = wm.preferences.flat_menu || wm.preferences.single_texture_menu;
        let texture_height = if continuous { h - HEADER + 1 } else { ROW };
        let texture = wm
            .preferences
            .frame
            .texture("MenuTextBack", w - 2, texture_height);
        for (i, (label, action)) in self.items.iter().enumerate().skip(self.first) {
            let y = HEADER + ROW * (i - self.first) as i32;
            if y >= h {
                break;
            }
            let selected = self.selected == Some(i);
            if let Some(texture) = &texture {
                // src/texture.c WREL_MENUENTRY and src/menu.c renderTexture.
                for t in 0..ROW {
                    let row = if continuous { y - HEADER + t } else { t };
                    for x in 0..w - 2 {
                        let mut c = texture.rgb(x, row).unwrap_or(style.back);
                        let inner = x > 0 && x < w - 3;
                        if x == 0 || (row == 0 && inner) {
                            c = c.map(|v| v.saturating_add(80));
                        }
                        if x == w - 3 || (row == texture_height - 2 && inner) {
                            c = c.map(|v| v.saturating_sub(40));
                        }
                        if row == texture_height - 1 {
                            c = [0; 3];
                        }
                        if wm.preferences.single_texture_menu {
                            if y + ROW < h && t == ROW - 2 {
                                c = c.map(|v| v.saturating_sub(40));
                            }
                            if y + ROW < h && t == ROW - 1 {
                                c = [0; 3];
                            }
                            if y > HEADER && t == 0 {
                                c = c.map(|v| v.saturating_add(80));
                            }
                        }
                        canvas.rect(1 + x, y + t, 1, 1, c);
                    }
                }
                if selected {
                    canvas.rect(2, y + 1, w - 4, ROW - 3, style.highlight);
                }
            } else {
                // drawFrame and paintEntry in src/menu.c
                canvas.rect(
                    1,
                    y,
                    w - 2,
                    ROW - 1,
                    if selected {
                        style.highlight
                    } else {
                        style.back
                    },
                );
                canvas.rect(w - 2, y, 1, ROW - 1, dim);
                if !wm.preferences.flat_menu || y + ROW >= h {
                    canvas.rect(2, y + ROW - 2, w - 3, 1, dim);
                } else {
                    canvas.rect(1, y + ROW - 1, w - 2, 1, style.back);
                }
                canvas.rect(1, y, 1, ROW - 1, light);
                if !wm.preferences.flat_menu || y == HEADER {
                    canvas.rect(1, y, w - 2, 1, light);
                }
            }
            if let Some(font) = &style.text.font {
                let (label, right) = label.rsplit_once('\t').unwrap_or((label, ""));
                let color = if matches!(action, Action::Disabled) {
                    style.disabled
                } else if selected {
                    style.selected
                } else {
                    style.text.color
                };
                let right_width = if right.is_empty() {
                    0
                } else {
                    wmaker_wayland::widgets::text_width(font, right, style.text.px) + 12
                };
                if right_width > 0 {
                    canvas.label_px(
                        font,
                        right,
                        ((w - right_width + 6).max(6), y + 3),
                        right_width - 6,
                        color,
                        false,
                        style.text.px,
                    );
                }
                canvas.label_px(
                    font,
                    label,
                    (6, y + 3),
                    (w - right_width - if action.cascade() { 22 } else { 10 }).max(0),
                    color,
                    false,
                    style.text.px,
                );
            }
            if action.cascade() {
                canvas.rect(w - 13, y + 6, 1, 10, [0; 3]);
                for j in 0..6 {
                    canvas.rect(w - 12 + j, y + 6 + (j * 4 + 2) / 5, 1, 1, dim);
                    canvas.rect(w - 12 + j, y + 15 - j, 1, 1, light);
                }
            }
        }
        canvas.buffer()
    }
}

#[derive(Default)]
pub struct Shell {
    pub menu: Option<Menu>,
    pub tile_stack: crate::stacking::TileStack,
    selection: Option<Selection>,
    generated: std::collections::BTreeMap<Vec<usize>, (Source, Value)>,
    pub(crate) catalog: wmaker_wayland::catalog::Catalog,
    scanning: Option<std::thread::JoinHandle<wmaker_wayland::catalog::Catalog>>,
    pub(crate) children: Vec<(Child, Option<String>)>,
    images: RefCell<HashMap<Tile, MemoryRenderBuffer>>,
    pub ignored_click: Option<u32>,
    pub captured: Option<u32>,
    clip_button: i32,
    last_tile: Option<(Tile, u32)>,
    last_title: Option<(Window, Pos, u32, u32)>,
}

fn double_title_click<W: PartialEq>(
    previous: Option<(W, Pos, u32, u32)>,
    window: &W,
    pos: Pos,
    button: u32,
    time: u32,
    delay: u32,
) -> bool {
    previous.is_some_and(|(w, p, b, t)| {
        w == *window
            && b == button
            && time.wrapping_sub(t) <= delay
            && p.x.abs_diff(pos.x) <= 4
            && p.y.abs_diff(pos.y) <= 4
    })
}

impl Shell {
    pub fn scan_applications(&mut self) {
        if self.scanning.as_ref().is_none_or(|job| job.is_finished()) {
            self.scanning = std::thread::Builder::new()
                .name("desktop-files".into())
                .spawn(wmaker_wayland::catalog::applications)
                .ok();
        }
    }

    pub(crate) fn collect_catalog(&mut self, wait: bool) {
        if wait || self.scanning.as_ref().is_some_and(|job| job.is_finished()) {
            if let Some(Ok(catalog)) = self.scanning.take().map(|j| j.join()) {
                self.catalog = catalog;
            }
        }
    }
    #[cfg(feature = "drm")]
    pub fn cancel_pointer_actions(&mut self) {
        self.last_title = None;
        self.captured = None;
        self.ignored_click = None;
        self.last_tile = None;
        self.clip_button = CLIP_IDLE;
    }

    pub fn reap(&mut self) {
        self.children
            .retain_mut(|(child, _)| matches!(child.try_wait(), Ok(None)));
    }
}

#[derive(PartialEq, Eq, Hash, Copy, Clone, Debug)]
enum Tile {
    Dock,
    Clip(usize, i32),
    Terminal(usize),
    App(usize),
}

fn bundled_icon(tile: Tile) -> Option<image::RgbaImage> {
    let data: &[u8] = match tile {
        Tile::Dock => include_bytes!("../../../WindowMaker/Icons/GNUstepGlow.tiff"),
        Tile::Clip(..) => include_bytes!("../../../WindowMaker/Icons/clip.tiff"),
        Tile::Terminal(_) | Tile::App(_) => {
            include_bytes!("../../../WindowMaker/Icons/defaultAppIcon.tiff")
        }
    };
    let decode = |bytes: &[u8]| {
        image::load_from_memory_with_format(bytes, image::ImageFormat::Tiff)
            .ok()
            .map(|img| img.to_rgba8())
    };
    if !matches!(tile, Tile::Clip(..) | Tile::Dock) {
        return decode(data);
    }
    // Only the two embedded GIMP icons use TIFF FillOrder=2. Their LZW
    // strips occupy the space between the header and the first IFD.
    let end = u32::from_le_bytes(data.get(4..8)?.try_into().ok()?) as usize;
    let mut bytes = data.to_vec();
    for byte in bytes.get_mut(8..end)? {
        *byte = byte.reverse_bits();
    }
    let mut rgba = decode(&bytes)?;
    // EXTRASAMPLE_ASSOCALPHA, as in RLoadTIFF.
    for pixel in rgba.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel.0[..3] {
            *channel = (u16::from(*channel) * 255).checked_div(alpha).unwrap_or(0) as u8;
        }
    }
    Some(rgba)
}

fn paint_tile(canvas: &mut Strip, tile: Tile, size: i32) {
    let Some(image) = bundled_icon(tile) else {
        let (source, side) = match tile {
            Tile::Dock => (
                include_str!("../../../WindowMaker/Icons/GNUstepGlow.xpm"),
                size,
            ),
            Tile::Clip(..) => (
                include_str!("../../../WindowMaker/Icons/clip.xpm"),
                size * 3 / 4,
            ),
            _ => (
                include_str!("../../../WindowMaker/Icons/defaultAppIcon.xpm"),
                size * 3 / 4,
            ),
        };
        let at = (size - side) / 2;
        canvas.xpm(source, at, at, (side, side));
        return;
    };
    let d = canvas.density();
    let w = (image.width() as i32 * size / 64).max(1);
    let h = (image.height() as i32 * size / 64).max(1);
    let icon = image::imageops::resize(
        &image,
        (w * d) as u32,
        (h * d) as u32,
        image::imageops::FilterType::Triangle,
    );
    canvas.blend(&icon, (size - w) * d / 2, (size - h) * d / 2);
}

fn clip_arrow(canvas: &mut Strip, size: i32, dir: i32, pressed: bool, color: [u8; 3]) {
    // XFillPolygon and XDrawLines include the outline of these right triangles.
    for bg in (0..=i32::from(pressed)).rev() {
        let t = wm_clip_triangle(size, dir, bg);
        let (x, y, end_x, end_y) = if dir == CLIP_FORWARD {
            (t.x1, t.y1, t.x0, t.y2)
        } else {
            (t.x1, t.y1, t.x2, t.y0)
        };
        let height = (end_y - y).abs();
        for i in 0..=height {
            let edge = x + (end_x - x) * (height - i) / height.max(1);
            canvas.rect(
                x.min(edge),
                y + i * (end_y - y).signum(),
                (edge - x).abs() + 1,
                1,
                if bg == 1 { [255; 3] } else { color },
            );
        }
    }
}

fn tile_overlay(
    canvas: &mut Strip,
    tile: Tile,
    size: i32,
    prefs: &crate::preferences::Preferences,
) {
    if let Tile::Clip(i, pressed) = tile {
        let style = &prefs.clip_font;
        if let Some(font) = &style.font {
            canvas.label_px(
                font,
                &(i + 1).to_string(),
                (0, 2),
                size / 2,
                style.color,
                true,
                style.px,
            );
            if prefs.show_clip_title {
                let x = wm_clip_size(size);
                canvas.label_px(
                    font,
                    &prefs.workspace_names[i],
                    (x, size - (style.px * 1.2).round() as i32 - 3),
                    size - x - 2,
                    style.color,
                    false,
                    style.px,
                );
            }
        }
        for dir in [CLIP_FORWARD, CLIP_REWIND] {
            clip_arrow(canvas, size, dir, pressed == dir, style.color);
        }
    } else {
        dock_dots(canvas, size);
    }
}

fn dock_dots(canvas: &mut Strip, size: i32) {
    // make3Dots in src/screen.c, including its integer sizing rule.
    let d = (size / 64).max(1);
    for x in [4 * d, 9 * d, 14 * d] {
        let y = size - 6 * d;
        canvas.rect(x, y, 3 * d, 2 * d, [0; 3]);
        canvas.rect(x + 2 * d, y, d, d, [255; 3]);
        canvas.rect(x + d, y + d, 2 * d, d, [255; 3]);
    }
}

fn insert<R: ImportAll + ImportMem>(
    renderer: &mut R,
    result: &mut Vec<FrameElement<R>>,
    loc: Pos,
    scale: f64,
    image: &MemoryRenderBuffer,
) -> Result<(), R::Error>
where
    R::TextureId: Send + Clone + 'static,
{
    result.push(
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            loc.to_f64().to_physical(scale),
            image,
            None,
            None,
            None,
            Kind::Unspecified,
        )?
        .into(),
    );
    Ok(())
}

pub fn bind_menu(
    list: &Value,
    shortcuts: &mut wmaker_wayland::shortcuts::Shortcuts,
) -> Vec<Action> {
    fn walk(
        list: &Value,
        shortcuts: &mut wmaker_wayland::shortcuts::Shortcuts,
        items: &mut Vec<Action>,
    ) {
        for entry in list.array().iter().skip(1) {
            let fields = entry.array();
            if fields.get(1).is_some_and(|v| !v.array().is_empty()) {
                walk(entry, shortcuts, items);
            } else if fields.get(1).and_then(Value::string) == Some("SHORTCUT") {
                let Some(key) = fields.get(2).and_then(Value::string) else {
                    continue;
                };
                let one = Value::Array(vec![Value::Empty, entry.clone()]);
                if let Some((_, action)) = menu_items(&one, false).pop() {
                    if !action.cascade() && shortcuts.bind_menu(key, items.len()) {
                        items.push(action);
                    }
                }
            }
        }
    }
    let mut items = Vec::new();
    walk(list, shortcuts, &mut items);
    items
}

fn menu_items(list: &Value, catalog: bool) -> Items {
    let mut items = Vec::new();
    for entry in list.array().iter().skip(1) {
        let fields = entry.array();
        let Some(name) = fields.first().and_then(Value::string) else {
            continue;
        };
        if fields.get(1).is_some_and(|f| !f.array().is_empty()) {
            let submenu = menu_items(entry, catalog);
            if !submenu.is_empty() {
                items.push((name.to_owned(), Action::Submenu(entry.clone(), catalog)));
            }
            continue;
        }
        let idx = if !catalog && fields.get(1).and_then(Value::string) == Some("SHORTCUT") {
            3
        } else {
            1
        };
        let Some(cmd) = fields.get(idx).and_then(Value::string) else {
            continue;
        };
        if !matches!(cmd, "EXEC" | "SHEXEC") {
            // WMRootMenu and wmconfig can describe built-in actions without
            // an argument. The XDG catalog is limited to desktop commands.
            if !catalog {
                let action = match cmd {
                    "OPEN_MENU" | "OPEN_PLMENU" => {
                        let Some(source) = fields
                            .get(idx + 1)
                            .and_then(Value::string)
                            .and_then(|s| Source::parse(s, cmd == "OPEN_PLMENU"))
                        else {
                            continue;
                        };
                        Action::Dynamic(source)
                    }
                    "SAVE_SESSION" => Action::SaveSession,
                    "CLEAR_SESSION" => Action::ConfirmClear,
                    "WORKSPACE_MENU" => Action::Workspaces,
                    "WINDOWS_MENU" => Action::Windows,
                    "ARRANGE_ICONS" => Action::Arrange,
                    "REFRESH" => Action::Refresh,
                    "EXIT" => Action::ConfirmExit,
                    _ => continue,
                };
                items.push((name.into(), action));
            }
            continue;
        }
        let Some(arg) = fields.get(idx + 1).and_then(Value::string) else {
            continue;
        };
        // Desktop entries are argument lists, never shell scripts.
        if catalog {
            if cmd == "EXEC" {
                if let Some(args) = shlex::split(arg).filter(|a| !a.is_empty()) {
                    items.push((name.into(), Action::Launch(args)));
                }
            }
            continue;
        }
        if matches!(arg, "xterm" | "xterm -sb") {
            items.push((name.into(), Action::Terminal));
            continue;
        }
        if arg == "#wprefs#" || arg == "WPrefs" || arg.ends_with("/WPrefs") {
            items.push((
                name.into(),
                Action::Launch(crate::restore::preferences_command()),
            ));
            continue;
        }
        let mut arg = menu_command::native_command(arg);
        if let Some(root) = crate::plist::user_root() {
            if let Ok(path) = shlex::try_quote(&root.to_string_lossy()) {
                arg = arg.replace("#usergnusteppath#", &path)
            }
        }
        let line = if cmd == "EXEC" {
            format!("exec {arg}")
        } else {
            arg
        };
        let action = if line.contains(['%', '\\']) {
            Action::Expand(Expansion::new(line), String::new())
        } else {
            Action::Launch(menu_command::shell(line, None))
        };
        items.push((name.into(), action));
    }
    items
}

impl WindowMaker {
    pub fn work_area(&self, mut output: Rect) -> Rect {
        let prefs = &self.preferences;
        let size = prefs.icon_size;
        if output.loc.x == 0 && !self.classic && prefs.dock && output.size.w >= size * 2 {
            output.size.w -= size;
            if !prefs.dock_right {
                output.loc.x += size;
            }
        }
        let (x, y) = prefs.borders;
        if !self.classic && output.size.w > 2 * x && output.size.h > 2 * y {
            output.loc.x += x;
            output.loc.y += y;
            output.size.w -= 2 * x;
            output.size.h -= 2 * y;
        }
        output
    }
    pub fn tile_at(&self, pos: Pos) -> Option<crate::stacking::Position> {
        let output = self.output_rect();
        if !output.contains(pos) {
            return None;
        }
        let size = self.preferences.icon_size;
        if pos.x >= size
            && pos.x < output.size.w - size
            && !self.clip_rect(output).is_some_and(|r| r.contains(pos))
        {
            return None;
        }
        let tiles = self.tiles(output);
        self.tile_positions().find(|t| {
            tiles
                .iter()
                .any(|(r, tile, _)| matches!(tile, Tile::Clip(..)) == t.clip() && r.contains(pos))
        })
    }
    pub(crate) fn over_tile(&self, pos: Pos) -> bool {
        self.tiles(self.output_rect())
            .iter()
            .any(|(r, _, _)| r.contains(pos))
    }
    pub fn clip_rect(&self, output: Rect) -> Option<Rect> {
        let size = self.preferences.icon_size;
        if output.loc.x != 0 || self.classic || !self.preferences.clip || output.size.w < size * 2 {
            return None;
        }
        let area = self.work_area(output);
        let x = if self.preferences.dock_right {
            area.loc.x
        } else {
            area.loc.x + area.size.w - size
        };
        Some(Rect::new((x, area.loc.y).into(), (size, size).into()))
    }
    fn tiles(&self, output: Rect) -> Vec<(Rect, Tile, Action)> {
        let mut tiles = Vec::new();
        if self.classic || output.loc.x != 0 {
            return tiles;
        }
        let prefs = &self.preferences;
        let size = prefs.icon_size;
        if let Some(clip) = self.clip_rect(output) {
            tiles.push((
                clip,
                Tile::Clip(self.workspace, self.shell.clip_button),
                Action::Workspaces,
            ));
        }
        if prefs.dock && output.size.w >= size * 2 {
            let x = if prefs.dock_right {
                output.loc.x + output.size.w - size
            } else {
                output.loc.x
            };
            let mut rect = Rect::new((x, output.loc.y).into(), (size, size).into());
            tiles.push((rect, Tile::Dock, Action::Launch(prefs.dock_command.clone())));
            for (i, launcher) in prefs.launchers.iter().enumerate() {
                let args = &launcher.args;
                rect.loc.y += size;
                if rect.loc.y + size > output.loc.y + output.size.h {
                    break;
                }
                let tile = if *args == prefs.terminal || args[0].ends_with("terminal") {
                    Tile::Terminal(i)
                } else {
                    Tile::App(i)
                };
                tiles.push((rect, tile, Action::Launch(args.clone())));
            }
        }
        tiles
    }
    pub fn output_rect(&self) -> Rect {
        self.space
            .outputs()
            .next()
            .and_then(|o| self.logical_output(o))
            .unwrap_or_default()
    }
    pub fn render_tiles<R: ImportAll + ImportMem>(
        &self,
        clip: bool,
        renderer: &mut R,
        output: Rect,
        result: &mut Vec<FrameElement<R>>,
    ) -> Result<(), R::Error>
    where
        R::TextureId: Send + Clone + 'static,
    {
        let mut cache = self.shell.images.borrow_mut();
        for (rect, tile, _) in self.tiles(output) {
            if matches!(tile, Tile::Clip(..)) != clip {
                continue;
            }
            let buf = cache.entry(tile).or_insert_with(|| {
                let size = rect.size.w;
                let mut canvas = self.preferences.texture.icon_tile(
                    size,
                    self.preferences.scale.ceil() as i32,
                    matches!(tile, Tile::Clip(..)),
                );
                let (id, wildcard) = match tile {
                    Tile::Dock => ("Logo.WMDock", false),
                    Tile::Clip(..) => ("Logo.WMClip", false),
                    Tile::Terminal(i) | Tile::App(i) => {
                        (self.preferences.launchers[i].name.as_str(), true)
                    }
                };
                let margin = match tile {
                    Tile::Dock => 0,
                    _ => size / 8,
                };
                if !self.preferences.icons.draw(
                    id,
                    wildcard,
                    &mut canvas,
                    (margin, margin, size - 2 * margin),
                ) {
                    paint_tile(&mut canvas, tile, size);
                }
                tile_overlay(&mut canvas, tile, size, &self.preferences);
                canvas.buffer()
            });
            insert(
                renderer,
                result,
                rect.loc - output.loc,
                self.preferences.scale,
                buf,
            )?;
        }
        Ok(())
    }
    pub fn render_menu<R: ImportAll + ImportMem>(
        &self,
        renderer: &mut R,
        output: Rect,
        result: &mut Vec<FrameElement<R>>,
    ) -> Result<(), R::Error>
    where
        R::TextureId: Send + Clone + 'static,
    {
        for menu in self.shell.menu.iter().flat_map(Menu::chain) {
            let mut cache = menu.image.borrow_mut();
            insert(
                renderer,
                result,
                menu.bounds.loc - output.loc,
                self.preferences.scale,
                cache.get_or_insert_with(|| menu.draw(self)),
            )?;
        }
        Ok(())
    }

    fn open_menu(&mut self, pos: Pos, title: &str, items: Items) {
        let output = self.output_at(pos);
        let style = &self.preferences.menu_theme;
        let width_of = |style: &crate::preferences::TypeStyle, s: &str| {
            style.font.as_ref().map_or(0, |font| {
                wmaker_wayland::widgets::text_width(font, s, style.px)
            })
        };
        let longest = items
            .iter()
            .map(|(label, _)| match label.rsplit_once('\t') {
                Some((text, right)) => {
                    width_of(&style.text, text) + 12 + width_of(&style.text, right)
                }
                None => width_of(&style.text, label),
            })
            .max()
            .unwrap_or(0);
        let padding = if items.iter().any(|(_, a)| a.cascade()) {
            28
        } else {
            16
        };
        let prompt = items.first().is_some_and(|(text, _)| text.is_empty());
        let width = (longest + padding)
            .max(width_of(&style.title, title) + 43)
            .max(if prompt { 250 } else { 48 })
            .min(output.size.w)
            .max(1);
        let rows = ((output.size.h - HEADER) / ROW)
            .max(1)
            .min(items.len() as i32);
        let height = HEADER + rows * ROW;
        let x =
            (pos.x - width / 2).clamp(output.loc.x, output.loc.x + (output.size.w - width).max(0));
        let y = pos
            .y
            .clamp(output.loc.y, output.loc.y + (output.size.h - height).max(0));
        self.shell.menu = Some(Menu {
            pending: None,
            parent: None,
            title: title.into(),
            command: None,
            items,
            bounds: Rect::new((x, y).into(), (width, height).into()),
            selected: None,
            first: 0,
            image: Default::default(),
        });
    }

    pub fn reload_preferences(&mut self) {
        let previous = self.preferences.scale;
        let mut prefs = crate::preferences::Preferences::load();
        self.sync_workspace_names(&mut prefs.workspace_names);
        self.preferences = prefs;
        if previous != self.preferences.scale {
            self.rescale_outputs(previous);
        }
        self.load_root_menu();
        self.shell.images.get_mut().clear();
        for window in self
            .space
            .elements()
            .chain(self.inactive.iter().flat_map(|s| s.elements()))
        {
            crate::frame::reset_cache(window);
        }
        self.output_resized(self.output_rect().size);
        self.needs_redraw = true;
    }

    fn menu_key(&self, label: &str, name: &str) -> String {
        let wm = &self.preferences.frame.textures;
        if let Some(key) = wm
            .get(name)
            .string()
            .filter(|s| !s.eq_ignore_ascii_case("none") && !s.is_empty())
        {
            let short = crate::marks::short_label(key, wm.get("ModifierKeyShortLabels").array());
            format!("{label}\t{short}")
        } else {
            label.into()
        }
    }

    pub fn run_action(&mut self, action: Action, pos: Pos, serial: Serial, time: u32) {
        use Action::*;
        self.shell.menu = None;
        let pt = wmaker_wayland::portuguese();
        let tr = |en: &'static str, pt_label: &'static str| if pt { pt_label } else { en };
        match action {
            Dismiss | Disabled | Dynamic(_) => {}
            NewWorkspace => {
                if self.new_workspace() {
                    self.switch_workspace(self.inactive.len() - 1, serial, time);
                }
            }
            DeleteLast => {
                if self.inactive.len() > 1 && !self.delete_last_workspace(serial, time) {
                    if let Some(name) = self.preferences.workspace_names.last() {
                        let message = format!("Workspace \"{name}\" in use; cannot delete");
                        self.open_menu(
                            pos,
                            tr("Error", "Erro"),
                            vec![(message, Dismiss), ("OK".into(), Dismiss)],
                        );
                    }
                }
            }
            SelectWindow(w) => self.toggle_selection(&w),
            Toggle(w, which) => self.toggle_window_option(&w, which),
            Assign(w, slot) => self.assign_shortcut(slot, &w),
            Geometry(w, shortcut) => {
                self.shortcut_geometry(&w, shortcut);
                crate::stacking::restack(&mut self.space);
            }
            OtherMax(w) => {
                use Shortcut::{Center, Maximus, Resize};
                let items = [
                    ("Vertical", "VMaximizeKey", Resize(2, 0)),
                    ("Horizontal", "HMaximizeKey", Resize(0, 2)),
                    ("Central", "CenterKey", Center),
                    ("Left half", "LHMaximizeKey", Resize(-1, 0)),
                    ("Right half", "RHMaximizeKey", Resize(1, 0)),
                    ("Top half", "THMaximizeKey", Resize(0, -1)),
                    ("Bottom half", "BHMaximizeKey", Resize(0, 1)),
                    ("Top left", "TLCMaximizeKey", Resize(-1, -1)),
                    ("Top right", "TRCMaximizeKey", Resize(1, -1)),
                    ("Bottom left", "BLCMaximizeKey", Resize(-1, 1)),
                    ("Bottom right", "BRCMaximizeKey", Resize(1, 1)),
                    ("Tiled", "MaximusKey", Maximus),
                ]
                .into_iter()
                .map(|(name, key, shortcut)| {
                    (self.menu_key(name, key), Geometry(w.clone(), shortcut))
                })
                .collect();
                self.open_menu(pos, "Other maximization", items);
            }
            WindowOptions(w) => {
                use WindowOption::*;
                let mut items = Vec::new();
                for (label, key, opt) in [
                    (
                        tr("Keep on top", "Manter sobre outros"),
                        "KeepOnTopKey",
                        KeepOnTop,
                    ),
                    (
                        tr("Keep at bottom", "Manter embaixo"),
                        "KeepAtBottomKey",
                        KeepAtBottom,
                    ),
                    (
                        tr("Omnipresent", "Onipresente"),
                        "OmnipresentKey",
                        Omnipresent,
                    ),
                ] {
                    let mark = if crate::stacking::checked(&w, opt) {
                        "✓"
                    } else {
                        " "
                    };
                    let act = if opt != Omnipresent && !crate::frame::shown(&w) {
                        Disabled
                    } else {
                        Toggle(w.clone(), opt)
                    };
                    items.push((self.menu_key(&format!("{mark} {label}"), key), act));
                }
                for slot in 0..10 {
                    let mark = if self.groups.mask(&w) & (1 << slot) != 0 {
                        "◆"
                    } else if self.groups.occupied(slot) {
                        "✓"
                    } else {
                        " "
                    };
                    let key = format!("WindowShortcut{}Key", slot + 1);
                    let label = format!("{mark} Set Shortcut {}", slot + 1);
                    let text = self.menu_key(&label, &key);
                    let act = if text == label {
                        Disabled
                    } else {
                        Assign(w.clone(), slot)
                    };
                    items.push((text, act));
                }
                self.open_menu(pos, tr("Options", "Opções"), items)
            }
            Expand(expansion, answer) => match expansion.advance(&answer, self.workspace) {
                Step::Ready(cmd) => {
                    self.run_action(Launch(menu_command::shell(cmd, None)), pos, serial, time)
                }
                Step::Selection(cmd) => self.shell.selection = Selection::request(self, cmd),
                Step::Prompt {
                    title,
                    caption,
                    next,
                } => {
                    self.open_menu(
                        pos,
                        &title,
                        vec![(String::new(), Dismiss), (caption, Dismiss)],
                    );
                    self.shell.menu.as_mut().unwrap().command =
                        Some((Prompt::Argument(next), String::new()));
                }
            },
            Run | AddLauncher | Rename => {
                let (title, kind) = match action {
                    AddLauncher => (
                        tr("New launcher command", "Comando do lançador"),
                        Prompt::Add,
                    ),
                    Rename => (
                        tr("New workspace name", "Novo nome da área"),
                        Prompt::Rename,
                    ),
                    _ => (tr("Run application", "Executar aplicativo"), Prompt::Run),
                };
                self.open_menu(pos, title, vec![(String::new(), Dismiss)]);
                self.shell.menu.as_mut().unwrap().command = Some((kind, String::new()));
            }
            ClipMenu => self.open_menu(
                pos,
                "Clip",
                vec![
                    (tr("Workspaces", "Áreas de trabalho").into(), Workspaces),
                    (
                        tr("Rename Workspace…", "Renomear área de trabalho…").into(),
                        Rename,
                    ),
                ],
            ),
            DockMenu(index) => {
                let mut items = vec![(
                    tr("Add launcher…", "Adicionar lançador…").into(),
                    AddLauncher,
                )];
                let right = !self.preferences.dock_right;
                let label = if right {
                    tr("Move Dock to right", "Mover Dock à direita")
                } else {
                    tr("Move Dock to left", "Mover Dock à esquerda")
                };
                items.push((
                    label.into(),
                    EditState(Edit::MoveDock(right, self.preferences.icon_size)),
                ));
                if let Some(app) = index.and_then(|i| self.preferences.launchers.get(i)) {
                    items.push((
                        format!("{} {}", tr("Remove", "Remover"), app.name),
                        EditState(Edit::Remove(app.index, app.command.clone())),
                    ));
                }
                self.open_menu(pos, "Dock", items);
            }
            EditState(edit) => match session::save(edit) {
                Ok(()) => self.reload_preferences(),
                Err(e) => self.open_menu(
                    pos,
                    tr("Cannot save WMState", "Falha ao salvar WMState"),
                    vec![(e.to_string(), Dismiss)],
                ),
            },
            Applications => {
                let root = &self.preferences.menu;
                let items = menu_items(root, false);
                let title = root
                    .array()
                    .first()
                    .and_then(Value::string)
                    .unwrap_or("Applications")
                    .to_owned();
                if items.is_empty() {
                    // src/rootmenu.c makeDefaultMenu. Restarting the X11
                    // manager in place has no equivalent in a Wayland session.
                    self.open_menu(
                        pos,
                        tr("Commands", "Comandos"),
                        vec![
                            ("XTerm".into(), Terminal),
                            ("rxvt".into(), Launch(vec!["rxvt".into()])),
                            (tr("Exit...", "Sair...").into(), ConfirmExit),
                        ],
                    );
                } else {
                    self.open_menu(pos, &title, items);
                }
            }
            Terminal => {
                self.run_action(Launch(self.preferences.terminal.clone()), pos, serial, time)
            }
            Submenu(menu, catalog) => self.open_menu(
                pos,
                menu.array()[0]
                    .string()
                    .unwrap_or(tr("Applications", "Aplicativos")),
                menu_items(&menu, catalog),
            ),
            Windows => {
                let mut items = Vec::new();
                for (idx, space) in std::iter::once((self.workspace, &self.space))
                    .chain(self.inactive.iter().enumerate())
                {
                    for window in space.elements().rev().filter(|w| mapped(w)) {
                        if self
                            .preferences
                            .icons
                            .flag(&crate::desktop::app_id(window), "SkipWindowList")
                        {
                            continue;
                        }
                        let title = with_states(window.toplevel().unwrap().wl_surface(), |s| {
                            s.data_map
                                .get::<XdgToplevelSurfaceData>()
                                .unwrap()
                                .lock()
                                .unwrap()
                                .title
                                .clone()
                                .unwrap_or_default()
                        });
                        let right = crate::marks::switch_text(
                            window,
                            &self.preferences.workspace_names[idx],
                            &self.preferences.frame.textures,
                        );
                        items.push((format!("{title}\t{right}"), Focus(window.clone())));
                    }
                }
                self.open_menu(pos, tr("Windows", "Janelas"), items);
            }
            Workspaces | MoveTo(_) => {
                let mut items = Vec::new();
                if matches!(action, Workspaces) {
                    items.push((tr("New", "Novo").into(), NewWorkspace));
                    items.push((
                        tr("Destroy Last", "Destruir Último").into(),
                        if self.workspace + 1 == self.inactive.len() {
                            Disabled
                        } else {
                            DeleteLast
                        },
                    ));
                    items.push((
                        self.menu_key("Last Used", "LastWorkspaceKey"),
                        if self.workspace == self.last_workspace {
                            Disabled
                        } else {
                            Workspace(self.last_workspace)
                        },
                    ));
                }
                for (i, name) in self.preferences.workspace_names.iter().enumerate() {
                    let marker = if i == self.workspace { "✓" } else { " " };
                    let (item, prefix) = if let MoveTo(w) = &action {
                        (
                            if i == self.workspace {
                                Disabled
                            } else {
                                Send(w.clone(), i)
                            },
                            "MoveToWorkspace",
                        )
                    } else {
                        (Workspace(i), "Workspace")
                    };
                    let mut label = format!("{marker} {name}");
                    if i / 10 == self.workspace / 10 {
                        label = self.menu_key(&label, &format!("{prefix}{}Key", i % 10 + 1));
                    }
                    items.push((label, item));
                }
                self.open_menu(pos, tr("Workspaces", "Áreas de trabalho"), items);
            }
            Workspace(i) => self.switch_workspace(i, serial, time),
            WindowMenu(w) => {
                let label = if w
                    .toplevel()
                    .unwrap()
                    .current_state()
                    .states
                    .contains(State::Maximized)
                {
                    tr("Unmaximize", "Restaurar tamanho")
                } else {
                    tr("Maximize", "Maximizar")
                };
                let mut items = vec![
                    (self.menu_key(label, "MaximizeKey"), Maximize(w.clone())),
                    ("Other maximization".into(), OtherMax(w.clone())),
                    (
                        self.menu_key(tr("Miniaturize", "Minimizar"), "MiniaturizeKey"),
                        Mini(w.clone()),
                    ),
                ];
                if self.space.outputs().nth(1).is_some() {
                    items.push((
                        tr("Next monitor", "Próximo monitor").into(),
                        NextMonitor(w.clone()),
                    ));
                }
                if crate::frame::decorated(w.toplevel().unwrap()) {
                    let label = if crate::frame::shaded(&w) {
                        tr("Unshade", "Desenrolar")
                    } else {
                        tr("Shade", "Enrolar")
                    };
                    items.push((self.menu_key(label, "ShadeKey"), Shade(w.clone())));
                }
                let label = if self.groups.selected(&w) {
                    "Deselect"
                } else {
                    tr("Select", "Selecionar")
                };
                items.push((self.menu_key(label, "SelectKey"), SelectWindow(w.clone())));
                items.push((
                    tr("Move To", "Mover Para").into(),
                    if crate::stacking::omnipresent(&w) {
                        Disabled
                    } else {
                        MoveTo(w.clone())
                    },
                ));
                items.push((tr("Options", "Opções").into(), WindowOptions(w.clone())));
                items.push((
                    self.menu_key("Launch", "WindowRelaunchKey"),
                    self.relaunch_args(&w).map(Launch).unwrap_or(Disabled),
                ));
                items.push((self.menu_key(tr("Close", "Fechar"), "CloseKey"), Close(w)));
                self.open_menu(pos, tr("Window", "Janela"), items);
            }
            Focus(w) => {
                if let Some(i) = self
                    .inactive
                    .iter()
                    .position(|s| s.elements().any(|v| *v == w))
                {
                    self.switch_workspace(i, serial, time);
                }
                if self.space.elements().any(|v| *v == w) && mapped(&w) {
                    crate::frame::set_shaded(&w, false);
                    self.focus(Some(w), serial);
                }
            }
            Send(w, i) => self.send_to_workspace(&w, i, serial),
            Shade(w) => crate::frame::set_shaded(&w, !crate::frame::shaded(&w)),
            Mini(w) => self.miniaturize(&w, serial),
            NextMonitor(w) => self.move_to_monitor(w, true),
            Maximize(w) => {
                crate::frame::set_shaded(&w, false);
                let top = w.toplevel().unwrap();
                let enable = !top.current_state().states.contains(State::Maximized);
                self.expand(top, State::Maximized, enable);
            }
            Close(w) => w.toplevel().unwrap().send_close(),
            Refresh => {
                self.shell.generated.clear();
                self.shell.images.get_mut().clear();
                for window in self.space.elements() {
                    crate::frame::reset_cache(window);
                }
                self.needs_redraw = true;
            }
            Arrange => self.arrange_icons(self.output_rect()),
            Launch(args) => {
                let source = self.identify_launcher(&args);
                match self.launch(&args, source) {
                    Ok(()) => {}
                    Err(e) => {
                        eprintln!("Could not start {}: {e}", args[0]);
                        self.open_menu(
                            pos,
                            tr("Cannot start application", "Falha ao abrir aplicativo"),
                            vec![(args[0].clone(), Dismiss)],
                        );
                    }
                }
            }
            ConfirmClear => self.open_menu(
                pos,
                tr("Clear saved session?", "Limpar sessão salva?"),
                vec![
                    (tr("Cancel", "Cancelar").into(), Dismiss),
                    (tr("Clear", "Limpar").into(), ClearSession),
                ],
            ),
            SaveSession | ClearSession => {
                let result = if matches!(action, SaveSession) {
                    self.save_session()
                } else {
                    self.clear_session()
                };
                if let Err(e) = result {
                    self.open_menu(
                        pos,
                        tr("Cannot save session", "Falha ao salvar a sessão"),
                        vec![(e.to_string(), Dismiss)],
                    );
                }
            }
            ConfirmExit => self.open_menu(
                pos,
                tr("End this session?", "Encerrar esta sessão?"),
                vec![
                    (tr("Cancel", "Cancelar").into(), Dismiss),
                    (tr("Exit Window Maker", "Sair do Window Maker").into(), Exit),
                ],
            ),
            Exit => self.loop_signal.stop(),
        }
    }

    fn activate_entry(&mut self, i: usize, serial: Serial, time: u32) {
        let Some(mut parent) = self.shell.menu.take() else {
            return;
        };
        parent.select(Some(i));
        let action = parent.items[i].1.clone();
        let pos = parent.bounds.loc;
        if let Action::Dynamic(source) = action {
            if parent.pending.is_none() {
                let key = parent.key();
                if source.cache() {
                    if let Some((_, menu)) = self
                        .shell
                        .generated
                        .get(&key)
                        .filter(|(spec, _)| *spec == source)
                    {
                        let menu = menu.clone();
                        self.run_action(Action::Submenu(menu, false), pos, serial, time);
                        self.attach(parent, i);
                        return;
                    }
                }
                let size = self.output_at(pos).size;
                match Pending::start(
                    source,
                    self.socket_name.clone(),
                    (size.w, size.h),
                    self.loop_signal.clone(),
                ) {
                    Ok(worker) => parent.pending = Some(worker),
                    Err(e) => eprintln!("OPEN_MENU: {e}"),
                }
            }
            self.shell.menu = Some(parent);
            return;
        }
        if matches!(action, Action::Disabled) {
            self.shell.menu = Some(parent);
            return;
        }
        let cascade = action.cascade();
        self.run_action(action, pos, serial, time);
        if cascade {
            self.attach(parent, i)
        }
    }

    pub fn poll_menu(&mut self) {
        if let Some(mut request) = self.shell.selection.take() {
            match request.poll() {
                Ok(Some(args)) => {
                    if let Err(e) = self.launch(&args, None) {
                        eprintln!("SHEXEC: {e}");
                    }
                }
                Ok(None) => self.shell.selection = Some(request),
                Err(e) => eprintln!("PRIMARY: {e}"),
            }
        }
        let Some(m) = self.shell.menu.as_mut() else {
            return;
        };
        let Some(pending) = m.pending.as_ref() else {
            return;
        };
        let contents = match pending.result.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Ok(value) => value,
            Err(_) => None,
        };
        m.pending = None;
        let Some(i) = m.selected else { return };
        let Action::Dynamic(source) = m.items[i].1.clone() else {
            return;
        };
        let key = m.key();
        let mut title = m.items[i].0.clone();
        let items = match contents {
            Some(Contents::Definition(def)) => {
                if let Some(text) = def.array().first().and_then(Value::string) {
                    title = text.into()
                }
                let items = menu_items(&def, false);
                if items.is_empty() {
                    return;
                }
                // Rebuild the menu portion of the key map when a pipe or a file
                // is replaced. Descendant bindings belong to the old cascade.
                self.shell
                    .generated
                    .retain(|path, _| !path.starts_with(&key));
                self.shell.generated.insert(key, (source, def));
                self.rebind_menus();
                items
            }
            Some(Contents::Directory(entries)) => entries
                .into_iter()
                .map(|(name, entry)| {
                    (
                        name,
                        match entry {
                            Entry::Folder(s) => Action::Dynamic(s),
                            Entry::Command(args) => Action::Launch(args),
                        },
                    )
                })
                .collect(),
            None => return,
        };
        let parent = self.shell.menu.take().unwrap();
        self.open_menu(parent.bounds.loc, &title, items);
        self.attach(parent, i);
        self.needs_redraw = true;
    }

    pub fn load_root_menu(&mut self) {
        if self.classic {
            return;
        }
        let size = self.output_rect().size;
        self.preferences.menu =
            crate::plist::domain_for_screen("WMRootMenu", Some((size.w, size.h)));
        self.shell.generated.clear();
        self.rebind_menus();
    }

    fn rebind_menus(&mut self) {
        let mut root = self.preferences.menu.array().to_vec();
        root.extend(self.shell.generated.values().map(|(_, menu)| menu.clone()));
        let mut shortcuts =
            wmaker_wayland::shortcuts::Shortcuts::load(&self.preferences.frame.textures);
        self.preferences.menu_shortcuts = bind_menu(&Value::Array(root), &mut shortcuts);
        self.preferences.shortcuts = shortcuts;
    }

    fn attach(&mut self, parent: Menu, i: usize) {
        let pos = parent.bounds.loc;
        let output = self.output_at(pos);
        if let Some(child) = &mut self.shell.menu {
            let right = pos.x + parent.bounds.size.w;
            let width = child.bounds.size.w;
            let x = if right + width <= output.loc.x + output.size.w {
                right
            } else {
                (pos.x - width).max(output.loc.x)
            };
            let y = if self.preferences.align_submenus {
                pos.y
            } else {
                pos.y + HEADER + ROW * (i - parent.first) as i32
            };
            child.bounds.loc = (
                x,
                y.min(output.loc.y + output.size.h - child.bounds.size.h)
                    .max(output.loc.y),
            )
                .into();
            child.parent = Some(Box::new(parent));
        } else {
            self.shell.menu = Some(parent);
        }
    }

    pub(crate) fn menu_motion(&mut self, pos: Pos, serial: Serial, time: u32) {
        let Some(menu) = &self.shell.menu else { return };
        let Some(depth) = menu.chain().position(|m| m.bounds.contains(pos)) else {
            self.shell.menu.as_mut().unwrap().select(None);
            return;
        };
        // Motion within the same parent row keeps the child (including
        // a double-pipe menu) open until a different entry is selected.
        if depth > 0
            && menu
                .chain()
                .nth(depth)
                .is_some_and(|m| m.selected.is_some() && m.row(pos) == m.selected)
        {
            return;
        }
        for _ in 0..depth {
            self.shell.menu = self.shell.menu.take().unwrap().parent.map(|p| *p);
        }
        let menu = self.shell.menu.as_mut().unwrap();
        let row = menu.row(pos);
        menu.select(row);
        if let Some(i) = row.filter(|&i| menu.items[i].1.cascade()) {
            self.activate_entry(i, serial, time);
        }
    }

    pub(crate) fn adjacent_workspace(&self, forward: bool) -> Option<Action> {
        self.relative_workspace(forward).map(Action::Workspace)
    }

    pub fn shell_key(&mut self, key: Keysym, serial: Serial, time: u32) {
        use Action::*;
        if let Some(menu) = &mut self.shell.menu {
            let pos = menu.bounds.loc;
            let key = if self.preferences.vi_menus && menu.command.is_none() {
                match key {
                    Keysym::j => Keysym::Down,
                    Keysym::k => Keysym::Up,
                    Keysym::h => Keysym::Left,
                    Keysym::l => Keysym::Right,
                    _ => key,
                }
            } else {
                key
            };
            if let Some((kind, line)) = &mut menu.command {
                match key {
                    Keysym::Escape => self.shell.menu = None,
                    Keysym::BackSpace => {
                        line.pop();
                        *menu.image.get_mut() = None;
                    }
                    Keysym::Return | Keysym::KP_Enter => {
                        if line.trim().is_empty() && !matches!(kind, Prompt::Argument(_)) {
                            return;
                        }
                        let action = match kind {
                            Prompt::Argument(next) => Expand(next.clone(), line.clone()),
                            Prompt::Run => {
                                let Some(args) = shlex::split(line).filter(|a| !a.is_empty())
                                else {
                                    return;
                                };
                                Launch(args)
                            }
                            Prompt::Add => EditState(Edit::Add(line.clone())),
                            Prompt::Rename => {
                                EditState(Edit::Rename(self.workspace, line.trim().into()))
                            }
                        };
                        self.run_action(action, pos, serial, time);
                    }
                    _ => {
                        if let Some(c) = key.key_char().filter(|c| !c.is_control()) {
                            if line.len() < 4096 {
                                line.push(c);
                                *menu.image.get_mut() = None;
                            }
                        }
                    }
                }
                return;
            }
            match key {
                Keysym::Escape | Keysym::Left => self.shell.menu = menu.parent.take().map(|p| *p),
                Keysym::Up | Keysym::Down => menu.step(key == Keysym::Down),
                Keysym::Return | Keysym::KP_Enter | Keysym::Right => {
                    if let Some(i) = menu
                        .selected
                        .filter(|&i| key != Keysym::Right || menu.items[i].1.cascade())
                    {
                        self.activate_entry(i, serial, time);
                    }
                }
                _ => {}
            }
        }
    }

    pub fn title_click(&mut self, window: &Window, button: u32, serial: Serial, time: u32) -> bool {
        let pos = self
            .seat
            .get_pointer()
            .unwrap()
            .current_location()
            .to_i32_floor();
        if double_title_click(
            self.shell.last_title.take(),
            window,
            pos,
            button,
            time,
            self.preferences.double_click_ms,
        ) {
            let action = if button == 0x112 {
                Action::SelectWindow(window.clone())
            } else if self.preferences.double_click_maximize {
                Action::Maximize(window.clone())
            } else {
                Action::Shade(window.clone())
            };
            self.run_action(action, pos, serial, time);
            self.shell.captured = Some(button);
            return true;
        }
        self.shell.last_title = Some((window.clone(), pos, button, time));
        false
    }

    pub fn shell_button(
        &mut self,
        target: &Option<Target>,
        button: u32,
        pressed: bool,
        serial: Serial,
        time: u32,
    ) -> bool {
        if self.classic {
            return false;
        }
        let pos = self
            .seat
            .get_pointer()
            .unwrap()
            .current_location()
            .to_i32_floor();
        if self.groups.selecting() {
            if !pressed && self.shell.captured == Some(button) {
                self.shell.captured = None;
                self.end_rectangle(pos);
            }
            return true;
        }
        if !pressed {
            if self.shell.captured != Some(button) {
                return false;
            }
            self.shell.captured = None;
            let dir = std::mem::take(&mut self.shell.clip_button);
            if dir != CLIP_IDLE {
                self.needs_redraw = true;
                if self.clip_rect(self.output_rect()).is_some_and(|r| {
                    wm_clip_button(r.size.w, pos.x - r.loc.x, pos.y - r.loc.y) == dir
                }) {
                    if let Some(action) = self.adjacent_workspace(dir == CLIP_FORWARD) {
                        self.run_action(action, pos, serial, time);
                    }
                }
            }
            return true;
        }
        let previous = self.shell.last_tile.take();
        if !matches!(target, Some(Target::Frame(_, crate::frame::Part::Title)))
            || !matches!(button, 0x110 | 0x112)
        {
            self.shell.last_title = None;
        }
        if self.shell.menu.is_some() {
            self.shell.captured = Some(button);
            if button == 0x110 {
                self.menu_motion(pos, serial, time);
                let menu = self.shell.menu.as_ref().unwrap();
                if menu.command.is_some() && menu.bounds.contains(pos) {
                    return true;
                }
                if let Some(i) = menu.row(pos) {
                    self.activate_entry(i, serial, time);
                    return true;
                }
                if menu.chain().any(|m| m.bounds.contains(pos)) {
                    return true;
                }
            }
            self.shell.menu = None;
            return true;
        }
        if target.is_none() && (0x110..=0x114).contains(&button) && !self.over_tile(pos) {
            if !self.preferences.desktop_mouse {
                return false;
            }
            let action = match self.preferences.desktop_buttons[(button - 0x110) as usize].as_str()
            {
                "selectwindows" => {
                    self.groups.start_rectangle(pos);
                    self.needs_redraw = true;
                    None
                }
                "openapplicationsmenu" => Some(Action::Applications),
                "openwindowlistmenu" => Some(Action::Windows),
                "movetonextworkspace" => self.adjacent_workspace(true),
                "movetoprevworkspace" => self.adjacent_workspace(false),
                "movetoprevwindow" | "movetonextwindow" => {
                    use wmaker_wayland::shortcuts::Shortcut;
                    let next = self.preferences.desktop_buttons[(button - 0x110) as usize]
                        == "movetonextwindow";
                    self.run_shortcut(
                        if next {
                            Shortcut::FocusNext
                        } else {
                            Shortcut::FocusPrev
                        },
                        serial,
                        time,
                    );
                    None
                }
                _ => return false,
            };
            self.shell.captured = Some(button);
            if let Some(action) = action {
                self.run_action(action, pos, serial, time);
            }
            return true;
        }
        let action = {
            match (target, button) {
                (None, 0x111) => Some(
                    match self
                        .tiles(self.output_rect())
                        .into_iter()
                        .find(|(r, _, _)| r.contains(pos))
                        .map(|(_, tile, _)| tile)
                    {
                        Some(Tile::Dock) => Action::DockMenu(None),
                        Some(Tile::App(i) | Tile::Terminal(i)) => Action::DockMenu(Some(i)),
                        Some(Tile::Clip(..)) => Action::ClipMenu,
                        None => Action::Applications,
                    },
                ),
                (None, 0x112) => Some(
                    if self
                        .clip_rect(self.output_rect())
                        .is_some_and(|r| r.contains(pos))
                    {
                        Action::Workspaces
                    } else {
                        Action::Windows
                    },
                ),
                (None, 0x110) => {
                    let Some((r, tile, action)) = self
                        .tiles(self.output_rect())
                        .into_iter()
                        .find(|(r, _, _)| r.contains(pos))
                    else {
                        return false;
                    };
                    if matches!(tile, Tile::Clip(..)) {
                        self.shell.clip_button =
                            wm_clip_button(r.size.w, pos.x - r.loc.x, pos.y - r.loc.y);
                        self.needs_redraw = true;
                        (self.shell.clip_button == CLIP_IDLE).then_some(action)
                    } else if self.preferences.single_click
                        || previous.is_some_and(|(t, at)| {
                            t == tile && time.wrapping_sub(at) <= self.preferences.double_click_ms
                        })
                    {
                        Some(action)
                    } else {
                        self.shell.last_tile = Some((tile, time));
                        None
                    }
                }
                (Some(Target::Frame(_, crate::frame::Part::Restore)), 0x111) => {
                    Some(Action::Windows)
                }
                (Some(Target::Frame(w, _)), 0x111) => Some(Action::WindowMenu(w.clone())),
                _ => return false,
            }
        };
        self.shell.captured = Some(button);
        if let Some(action) = action {
            self.run_action(action, pos, serial, time);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn middle_double_click_requires_the_same_title_and_button() {
        let prev = Some((3, (10, 20).into(), 0x112, 100));
        let clicked =
            |w, button, time| double_title_click(prev, &w, (11, 20).into(), button, time, 250);
        assert!(clicked(3, 0x112, 350));
        assert!(!clicked(3, 0x110, 350));
        assert!(!clicked(4, 0x112, 350));
        assert!(!clicked(3, 0x112, 351));
    }

    #[test]
    fn native_session_actions_preserve_confirmation_and_ignore_foreign_managers() {
        let menu=crate::plist::parse("(WM,(Save,SAVE_SESSION),(Clear,CLEAR_SESSION),(Exit,EXIT,QUICK),(Restart,RESTART,other))").unwrap();
        let items = menu_items(&menu, false);
        assert_eq!(items.len(), 3);
        assert!(matches!(items[0].1, Action::SaveSession));
        assert!(matches!(items[1].1, Action::ConfirmClear));
        assert!(matches!(items[2].1, Action::ConfirmExit));
        assert!(menu_items(&menu, true).is_empty());
    }
    #[test]
    fn catalog_exec_is_not_a_shell_command() {
        let menu = crate::plist::parse(
            r#"(Apps,(Test,EXEC,"foo 'a b' '100%' ';'"), (Skip,SHEXEC,"foo"))"#,
        )
        .unwrap();
        let items = menu_items(&menu, true);
        assert_eq!(items.len(), 1);
        let Action::Launch(args) = &items[0].1 else {
            panic!()
        };
        assert_eq!(args, &["foo", "a b", "100%", ";"]);
    }
    #[test]
    fn classic_menu_keeps_the_title_separate_from_scrolling_rows() {
        let mut menu = Menu {
            pending: None,
            parent: None,
            title: "Window Maker".into(),
            command: None,
            items: vec![
                ("Terminal".into(), Action::Terminal),
                ("Workspaces".into(), Action::Workspaces),
                ("Exit".into(), Action::ConfirmExit),
            ],
            bounds: Rect::new((100, 50).into(), (130, HEADER + 2 * ROW).into()),
            selected: None,
            first: 0,
            image: Default::default(),
        };
        assert_eq!(menu.row((110, 75).into()), None);
        assert_eq!(menu.row((110, 76).into()), Some(0));
        assert_eq!(menu.row((110, 99).into()), Some(1));
        menu.step(false);
        assert_eq!(menu.row((110, 99).into()), Some(2));
        assert!(!menu.items[2].1.cascade());
        assert!(menu.items[1].1.cascade());
    }

    #[test]
    fn root_menu_keeps_order_and_binds_nested_shortcuts() {
        use wmaker_wayland::shortcuts::{Shortcut, Shortcuts};
        let root=crate::plist::parse(r#"(Main,(First,EXEC,"not-installed"),(Tools,(Refresh,SHORTCUT,"Control+F8 F9",REFRESH)))"#).unwrap();
        let items = menu_items(&root, false);
        assert_eq!(items[0].0, "First");
        assert!(items[1].1.cascade());
        let mut keys = Shortcuts::load(&Value::Empty);
        let actions = bind_menu(&root, &mut keys);
        assert!(matches!(&actions[..], [Action::Refresh]));
        let ctrl = smithay::input::keyboard::ModifiersState {
            ctrl: true,
            ..Default::default()
        };
        assert_eq!(keys.lookup(&ctrl, Keysym::F8), Some(vec![]));
        assert_eq!(
            keys.lookup(&Default::default(), Keysym::F9),
            Some(vec![Shortcut::MenuEntry(0)])
        );
    }
    #[test]
    fn bundled_menu_resolves_native_commands_without_launching_them() {
        let root = crate::plist::parse(include_str!("../../../WindowMaker/plmenu.in")).unwrap();
        let items = menu_items(&root, false);
        assert!(items.iter().any(|(_, a)| matches!(a, Action::Terminal)));
        assert!(items.iter().any(|(_, a)| matches!(a, Action::Expand(..))));
        assert!(items.iter().any(|(s, a)| s == "Session" && a.cascade()));
    }
    #[test]
    fn original_icon_pixels() {
        use wmaker_wayland::background::Background;
        let defaults =
            crate::plist::parse(include_str!("../../../WindowMaker/Defaults/WindowMaker.in"))
                .unwrap();
        let bg = Background::from_defaults(defaults);
        // FNV-1a of RGB bytes from a clean 64px X11 Dock and Clip.
        // Omit the two text boxes, whose rasterization depends on fontconfig.
        for (tile, expected) in [
            (Tile::Dock, 0xa79635fd),
            (Tile::App(0), 0x3b99eb27),
            (Tile::Clip(0, 0), 0xf294b08f),
        ] {
            let clip = matches!(tile, Tile::Clip(..));
            let mut canvas = bg.icon_tile(64, 1, clip);
            paint_tile(&mut canvas, tile, 64);
            if clip {
                for dir in [CLIP_FORWARD, CLIP_REWIND] {
                    clip_arrow(&mut canvas, 64, dir, false, [0; 3]);
                }
            } else {
                dock_dots(&mut canvas, 64);
            }
            let mut buf = [0; 64 * 64 * 4];
            canvas.copy_xrgb(&mut buf);
            let mut hash = 2166136261u32;
            for (i, px) in buf.chunks_exact(4).enumerate() {
                let (x, y) = (i % 64, i / 64);
                if clip && ((x < 32 && y < 16) || (x >= 23 && y >= 48)) {
                    continue;
                }
                let [_, r, g, b] = u32::from_ne_bytes(px.try_into().unwrap()).to_be_bytes();
                for c in [r, g, b] {
                    hash = (hash ^ u32::from(c)).wrapping_mul(16777619);
                }
            }
            assert_eq!(hash, expected, "{tile:?}");
        }
    }
    #[test]
    fn shipped_tiles_draw_at_small_and_normal_sizes() {
        for size in [16, 64, 128] {
            for tile in [
                Tile::Dock,
                Tile::Terminal(0),
                Tile::Clip(0, 0),
                Tile::App(1),
            ] {
                let expected = if tile == Tile::Dock { 64 } else { 48 };
                assert_eq!(
                    bundled_icon(tile).unwrap().dimensions(),
                    (expected, expected)
                );
                paint_tile(&mut Strip::new(size, size, 0, GREY), tile, size);
            }
        }
    }
}
