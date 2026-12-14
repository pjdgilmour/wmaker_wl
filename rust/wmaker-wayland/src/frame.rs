//! Native Window Maker title and resize bars. Locations in Space refer to client content.
use crate::{
    desktop::mapped, grabs::resize_grab::ResizeEdge, handlers::decoration::server_frame,
    WindowMaker,
};
use ab_glyph::FontArc;
use smithay::{
    backend::renderer::{
        element::{
            memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
            surface::WaylandSurfaceRenderElement,
            AsRenderElements, Kind,
        },
        ImportAll, ImportMem,
    },
    desktop::{Space, Window},
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel::State,
        wayland_server::protocol::wl_surface::WlSurface,
    },
    utils::{Logical, Point, Rectangle, Size},
    wayland::{
        compositor::with_states,
        shell::xdg::{ToplevelSurface, XdgToplevelSurfaceData},
    },
};
use std::cell::{Cell, RefCell};

// TS_NEW defaults in framewin.c and wconfig.h. The original 12px bold
// font occupies a 17px line with four pixels of clearance on each side.
const BORDER: i32 = 1;
const TITLE: i32 = 17 + 2 * 4;
const GRIP: i32 = 8;
const TOP: i32 = BORDER + TITLE;
const BOTTOM: i32 = GRIP + BORDER;

type Rect = Rectangle<i32, Logical>;
type Pos = Point<i32, Logical>;
type Rgb = [u8; 3];

pub use wmaker_wayland::widgets::{load_font, relief_colors, Strip};

pub struct Theme {
    pub textures: crate::plist::Value,
    pub border: Rgb,
    pub focused_border: Rgb,
    pub selected_border: Rgb,
    pub owner: Rgb,
    pub owner_text: Rgb,
    pub active: Rgb,
    pub inactive: Rgb,
    pub active_text: Rgb,
    pub inactive_text: Rgb,
    pub grip: Rgb,
    pub font: Option<FontArc>,
    pub font_px: f32,
    pub justify: i8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Title,
    Close,
    Miniaturize,
    Resize(ResizeEdge),
    Restore,
}

#[derive(Default)]
struct Shaded(Cell<bool>);

pub fn shaded(w: &Window) -> bool {
    decorated(w.toplevel().unwrap()) && w.user_data().get::<Shaded>().is_some_and(|v| v.0.get())
}

pub fn set_shaded(w: &Window, on: bool) {
    w.user_data().insert_if_missing(Shaded::default);
    w.user_data().get::<Shaded>().unwrap().0.set(on);
}

#[derive(Default)]
struct Miniature(Cell<Option<(usize, Pos)>>);

fn icon(window: &Window) -> Option<&Miniature> {
    window.user_data().get::<Miniature>()
}

fn mini(window: &Window) -> Option<Pos> {
    icon(window)?.0.get().map(|(_, pos)| pos)
}
pub fn shown(window: &Window) -> bool {
    mapped(window) && mini(window).is_none()
}

pub fn decorated(top: &ToplevelSurface) -> bool {
    server_frame(top) && !top.current_state().states.contains(State::Fullscreen)
}

pub fn client_rect(outer: Rect) -> Rect {
    Rect::new(
        outer.loc + Pos::from((BORDER, TOP)),
        (
            (outer.size.w - 2 * BORDER).max(1),
            (outer.size.h - TOP - BOTTOM).max(1),
        )
            .into(),
    )
}
pub fn outer_rect(client: Rect) -> Rect {
    Rect::new(
        client.loc - Pos::from((BORDER, TOP)),
        (
            client.size.w.saturating_add(2 * BORDER),
            client.size.h.saturating_add(TOP + BOTTOM),
        )
            .into(),
    )
}
fn tile_rect(loc: Pos, size: i32) -> Rect {
    Rect::new(loc, (size, size).into())
}
// The X11 title texture is one pixel wider than the client. Its last
// column is clipped by the right frame border. Share this layout between
// painting and input so hidden buttons cannot intercept title drags.
struct Layout {
    core: i32,
    title_start: i32,
    title_end: i32,
    corner: i32,
}

impl Layout {
    fn new(width: i32) -> Self {
        let core = width - 2 * BORDER;
        Self {
            core,
            title_start: BORDER + if core >= TITLE * 4 { TITLE } else { 0 },
            title_end: width - if core >= TITLE * 2 { TITLE } else { 0 },
            corner: if core < 2 * 28 + 20 { core / 2 } else { 28 },
        }
    }

    fn buttons(&self) -> impl Iterator<Item = (i32, Part)> {
        [
            (self.title_start > BORDER).then_some((BORDER, Part::Miniaturize)),
            (self.title_end < self.core + 2 * BORDER).then_some((self.title_end, Part::Close)),
        ]
        .into_iter()
        .flatten()
    }
}

fn hit(client: Rect, pos: Pos) -> Option<Part> {
    let outer = outer_rect(client);
    if !outer.contains(pos) || client.contains(pos) {
        return None;
    }
    let x = pos.x - outer.loc.x;
    let layout = Layout::new(outer.size.w);
    if pos.y < client.loc.y {
        if pos.y >= outer.loc.y + BORDER && x < outer.size.w - BORDER {
            for (left, part) in layout.buttons() {
                if (left..left + TITLE).contains(&x) {
                    return Some(part);
                }
            }
        }
        return Some(Part::Title);
    }
    let x = x - BORDER;
    let edge = if pos.y < client.loc.y + client.size.h {
        if x < 0 {
            ResizeEdge::LEFT
        } else {
            ResizeEdge::RIGHT
        }
    } else if x < layout.corner {
        ResizeEdge::BOTTOM_LEFT
    } else if x >= layout.core - layout.corner {
        ResizeEdge::BOTTOM_RIGHT
    } else {
        ResizeEdge::BOTTOM
    };
    Some(Part::Resize(edge))
}

pub enum Target {
    Surface(Window, WlSurface, Point<f64, Logical>),
    Frame(Window, Part),
}

impl WindowMaker {
    pub fn target(&self, pos: Point<f64, Logical>) -> Option<Target> {
        use smithay::desktop::WindowSurfaceType;
        let point = pos.to_i32_floor();
        let tile = self.tile_at(point);
        for window in self.space.elements().rev().filter(|w| mapped(w)) {
            if tile.is_some_and(|t| t.above(window)) {
                return None;
            }
            if let Some(loc) = mini(window) {
                if !self.preferences.disable_miniwindows
                    && tile_rect(loc, self.preferences.icon_size)
                        .to_f64()
                        .contains(pos)
                {
                    return Some(Target::Frame(window.clone(), Part::Restore));
                }
                continue;
            }
            let client = self.space.element_geometry(window)?;
            if shaded(window) {
                if pos.y < f64::from(client.loc.y) {
                    if let Some(part) = hit(client, pos.to_i32_floor()) {
                        return Some(Target::Frame(window.clone(), part));
                    }
                }
                continue;
            }
            let origin = client.loc - window.geometry().loc;
            if let Some((s, p)) =
                window.surface_under(pos - origin.to_f64(), WindowSurfaceType::ALL)
            {
                return Some(Target::Surface(window.clone(), s, (origin + p).to_f64()));
            }
            if decorated(window.toplevel().unwrap()) {
                if let Some(part) = hit(client, pos.to_i32_floor()) {
                    return Some(Target::Frame(window.clone(), part));
                }
            }
        }
        None
    }

    fn icon_slots(&self, output: Rect) -> impl Iterator<Item = Pos> {
        icon_slots(
            self.work_area(output),
            self.preferences.icon_size,
            self.preferences.yard,
            self.clip_rect(output),
        )
    }

    pub fn arrange_icons(&self, output: Rect) {
        for space in std::iter::once(&self.space).chain(&self.inactive) {
            self.arrange_space(space, output);
        }
    }

    fn arrange_space(&self, space: &Space<Window>, output: Rect) {
        let icons = space.elements().filter(|w| mapped(w)).filter_map(icon);
        compact_icons(icons, self.icon_slots(output), output.loc);
    }

    pub(crate) fn release_icon(&self, window: &Window, space: &Space<Window>) -> bool {
        if icon(window).and_then(|m| m.0.take()).is_none() {
            return false;
        }
        if self.preferences.auto_arrange_icons {
            self.arrange_space(space, self.output_rect());
        }
        true
    }

    pub(crate) fn place_icon(&self, window: &Window, space: &Space<Window>, output: Rect) {
        let occupied = space.elements().filter_map(mini);
        let slot = free_slot(self.icon_slots(output), occupied, output.loc);
        window.user_data().insert_if_missing(Miniature::default);
        icon(window).unwrap().0.set(Some(slot));
    }

    pub fn miniaturize(&mut self, window: &Window, serial: smithay::utils::Serial) {
        let Some(out) = self
            .space
            .outputs()
            .next()
            .and_then(|o| self.logical_output(o))
        else {
            return;
        };
        if !shown(window) {
            return;
        }
        set_shaded(window, false);
        self.place_icon(window, &self.space, out);
        window.set_activated(false);
        window.toplevel().unwrap().send_pending_configure();
        self.focus_top(serial);
    }
}

fn icon_slots(area: Rect, size: i32, yard: i32, clip: Option<Rect>) -> impl Iterator<Item = Pos> {
    use yard_rs::port::{wm_icon_grid, wm_icon_point};
    let grid = wm_icon_grid(
        area.loc.x,
        area.loc.y,
        area.loc.x + area.size.w,
        area.loc.y + area.size.h,
        size,
        yard,
    );
    (0..grid.secondary)
        .flat_map(move |si| {
            (0..grid.primary).map(move |pi| {
                let point = wm_icon_point(grid, size, yard, pi, si);
                (point.x, point.y).into()
            })
        })
        .filter(move |&p| !clip.is_some_and(|rect| rect.overlaps(tile_rect(p, size))))
}

fn free_slot(
    slots: impl Iterator<Item = Pos>,
    occupied: impl Iterator<Item = Pos>,
    fallback: Pos,
) -> (usize, Pos) {
    let occupied: std::collections::HashSet<_> = occupied.map(|p| (p.x, p.y)).collect();
    slots
        .enumerate()
        .find(|(_, p)| !occupied.contains(&(p.x, p.y)))
        .unwrap_or((usize::MAX, fallback))
}

fn compact_icons<'a>(
    icons: impl Iterator<Item = &'a Miniature>,
    slots: impl Iterator<Item = Pos>,
    fallback: Pos,
) {
    // Raising windows changes stacking order. Keep the order the user saw in the yard.
    let mut ordered: Vec<_> = icons
        .filter_map(|icon| icon.0.get().map(|(rank, _)| (rank, icon)))
        .collect();
    ordered.sort_by_key(|(rank, _)| *rank);
    let mut slots = slots.enumerate();
    for (_, icon) in ordered {
        icon.0
            .set(Some(slots.next().unwrap_or((usize::MAX, fallback))));
    }
}

#[derive(PartialEq, Eq)]
struct Appearance {
    width: i32,
    offset: i32,
    visible: i32,
    active: bool,
    selected: bool,
    icon_phase: Option<i32>,
    owner: bool,
    title: String,
    miniature: bool,
    app_id: String,
    pressed: Option<Part>,
}
struct Bars {
    appearance: Appearance,
    title: MemoryRenderBuffer,
    grip: MemoryRenderBuffer,
    border: MemoryRenderBuffer,
}
#[derive(Default)]
struct Cache(RefCell<std::collections::HashMap<i32, Bars>>);

pub fn reset_cache(window: &Window) {
    if let Some(cache) = window.user_data().get::<Cache>() {
        cache.0.borrow_mut().clear();
    }
}

// TS_NEW tints both opaque XPM colours with the title foreground. The
// transparency mask is unchanged, including the thicker edges of the X.
fn mask(key: &str, colors: usize, transparent: u8) -> [u16; 10] {
    let xpm = include_str!("../../../src/def_pixmaps.h")
        .split_once(key)
        .unwrap()
        .1;
    let mut rows = xpm
        .lines()
        .filter_map(|s| s.split('"').nth(1))
        .skip(colors + 1);
    std::array::from_fn(|_| {
        rows.next()
            .unwrap()
            .bytes()
            .enumerate()
            .fold(0, |bits, (i, b)| bits | (u16::from(b != transparent) << i))
    })
}

fn draw_button(top: &mut Strip, left: i32, part: Part, down: bool, fg: Rgb) {
    use std::sync::LazyLock;
    static CLOSE: LazyLock<[u16; 10]> = LazyLock::new(|| mask("PRED_CLOSE_XPM", 3, b'X'));
    static MINI: LazyLock<[u16; 10]> = LazyLock::new(|| mask("PRED_ICONIFY_XPM", 2, b'#'));
    let rows = if part == Part::Close { &*CLOSE } else { &*MINI };
    if down {
        top.rect(left, BORDER, TITLE, TITLE, [0; 3]);
        top.rect(left + 1, BORDER + 1, TITLE - 2, TITLE - 2, [255; 3]);
    }
    let ink = if down { [0; 3] } else { fg };
    let offset = (TITLE - 10) / 2 + i32::from(down);
    for (y, row) in rows.iter().enumerate() {
        for x in 0..10 {
            if row & (1 << x) != 0 {
                top.rect(left + offset + x, BORDER + offset + y as i32, 1, 1, ink);
            }
        }
    }
}

impl Theme {
    pub(crate) fn texture(&self, key: &str, w: i32, h: i32) -> Option<Strip> {
        let texture = self.textures.get(key);
        if texture
            .array()
            .first()?
            .string()?
            .eq_ignore_ascii_case("solid")
        {
            return None;
        }
        wmaker_wayland::background::Background::preview_with_defaults(
            texture,
            w,
            h,
            0,
            &self.textures,
        )
    }
    fn edge(&self, a: &Appearance) -> Rgb {
        if a.selected {
            self.selected_border
        } else if a.active {
            self.focused_border
        } else {
            self.border
        }
    }
}
fn draw_title(top: &mut Strip, a: &Appearance, theme: &Theme) {
    let layout = Layout::new(a.width);
    let (bg, fg, key) = if a.active {
        (theme.active, theme.active_text, "FTitleBack")
    } else if a.owner {
        (theme.owner, theme.owner_text, "PTitleBack")
    } else {
        (theme.inactive, theme.inactive_text, "UTitleBack")
    };
    let sample = theme.texture(key, layout.core + 1, TITLE);
    let mut segment = |left: i32, width: i32| {
        if let Some(color) = &sample {
            // renderTexture slices one continuous texture, then bevels each
            // part. Use unclipped coordinates across output boundaries.
            let start = left.max(a.offset);
            let end = (left + width).min(a.offset + a.visible);
            for y in 0..TITLE {
                for x in start..end {
                    let rgb = bevel_rs::port::raised2(
                        color.rgb(x - BORDER, y).unwrap_or(bg),
                        (x - left) as u32,
                        y as u32,
                        width as u32,
                        TITLE as u32,
                    );
                    top.rect(x, BORDER + y, 1, 1, rgb);
                }
            }
        } else {
            top.bevel(left, BORDER, width, TITLE, bg);
        }
    };
    let width = layout.title_end - layout.title_start;
    segment(layout.title_start, width);
    for (x, _) in layout.buttons() {
        segment(x, TITLE);
    }
    if let Some(font) = &theme.font {
        let shift = if theme.justify == 1 {
            (width - 12 - wmaker_wayland::widgets::text_width(font, &a.title, theme.font_px)).max(0)
        } else {
            0
        };
        top.label_px(
            font,
            &a.title,
            (layout.title_start + 6 + shift, BORDER + 4),
            width - 12,
            fg,
            theme.justify == 0,
            theme.font_px,
        );
    }
    for (x, part) in layout.buttons() {
        draw_button(top, x, part, a.pressed == Some(part), fg);
    }
    top.rect(a.width - BORDER, 0, BORDER, TOP, theme.edge(a));
}

fn draw_grip(grip: &mut Strip, a: &Appearance, theme: &Theme) {
    let layout = Layout::new(a.width);
    let w = layout.core;
    let marks = [layout.corner, w - layout.corner - 2];
    if let Some(color) = theme.texture("ResizebarBack", w, GRIP) {
        for y in 0..GRIP {
            for x in a.offset.max(BORDER)..(a.offset + a.visible).min(w + BORDER) {
                let pos = x - BORDER;
                let mut rgb = color.rgb(pos, y).unwrap_or(theme.grip);
                if y == 0 || y >= 2 && marks.contains(&pos) {
                    rgb = rgb.map(|v| v.saturating_sub(40));
                }
                if y == 1 || y >= 2 && marks.contains(&(pos - 1)) {
                    rgb = rgb.map(|v| v.saturating_add(80));
                }
                grip.rect(x, y, 1, 1, rgb);
            }
        }
    } else {
        // SHADOW_RESIZEBAR is off by default. Only the two top rows
        // and handle dividers have relief, not the entire rectangle.
        let (light, dim) = relief_colors(theme.grip);
        grip.rect(BORDER, 0, w, 1, dim);
        grip.rect(BORDER, 1, w, 1, light);
        grip.rect(BORDER, 2, w, GRIP - 2, theme.grip);
        for x in marks {
            grip.rect(BORDER + x, 2, 1, GRIP - 2, dim);
            grip.rect(BORDER + x + 1, 2, 1, GRIP - 2, light);
        }
        grip.rect(0, 0, BORDER, BOTTOM, theme.edge(a));
        grip.rect(a.width - BORDER, 0, BORDER, BOTTOM, theme.edge(a));
    }
}

// src/screen.c icon_select_gc: LineDoubleDash, white and black, four
// pixels per dash, following one continuous path around the rectangle.
fn selected_icon(tile: &mut Strip, width: i32, phase: i32) {
    let side = width - 1;
    for i in 0..side {
        for (edge, (x, y)) in [(i, 0), (side, i), (side - i, side), (0, side - i)]
            .into_iter()
            .enumerate()
        {
            let offset = phase + edge as i32 * side + i;
            tile.rect(x, y, 1, 1, if offset % 8 < 4 { [255; 3] } else { [0; 3] });
        }
    }
}

impl Bars {
    fn draw(a: Appearance, prefs: &crate::preferences::Preferences, density: i32) -> Self {
        let theme = &prefs.frame;
        let w = a.width;
        let edge = theme.edge(&a);
        let top = if a.miniature {
            let mut tile = prefs.texture.icon_tile(w, density, false);
            let style = &prefs.icon_font;
            let height = ((style.px * 1.25).ceil() as i32).min(w - 4);
            let d = (w - height).min(48 * w / 64);
            let x = (w - d) / 2;
            let y = height + (w - height - d) / 2;
            if !prefs.icons.draw(&a.app_id, true, &mut tile, (x, y, d)) {
                tile.xpm(
                    include_str!("../../../WindowMaker/Icons/defaultAppIcon.xpm"),
                    x,
                    y,
                    (d, d),
                );
            }
            let back = prefs.icon_title_back;
            let (light, dim) = wmaker_wayland::widgets::relief_colors(back);
            tile.rect(0, 0, w, height + 1, back);
            tile.rect(0, 0, w, 1, light);
            tile.rect(0, 0, 1, height + 2, light);
            tile.rect(w - 1, 0, 1, height + 2, dim);
            if let Some(font) = &style.font {
                tile.label_px(font, &a.title, (2, 1), w - 4, style.color, true, style.px);
            }
            if let Some(phase) = a.icon_phase {
                selected_icon(&mut tile, w, phase);
            }
            tile.horizontal_slice(a.offset, a.visible)
        } else {
            let mut top = Strip::scaled(a.visible, TOP, a.offset, edge, density);
            draw_title(&mut top, &a, theme);
            top
        };
        let mut grip = Strip::scaled(a.visible, BOTTOM, a.offset, edge, density);
        if !a.miniature {
            draw_grip(&mut grip, &a, theme);
        }
        Self {
            appearance: a,
            title: top.buffer(),
            grip: grip.buffer(),
            border: Strip::new(1, 1, 0, edge).buffer(),
        }
    }
}

smithay::backend::renderer::element::render_elements! {
    pub FrameElement<R> where R: ImportAll + ImportMem;
    Surface=WaylandSurfaceRenderElement<R>,
    Bar=MemoryRenderBufferRenderElement<R>,
}

fn outline<R: ImportAll + ImportMem>(
    renderer: &mut R,
    result: &mut Vec<FrameElement<R>>,
    rect: Rect,
    scale: f64,
    color: Rgb,
    thickness: i32,
) -> Result<(), R::Error>
where
    R::TextureId: Send + Clone + 'static,
{
    let edge = Strip::new(1, 1, 0, color).buffer();
    let pos = rect.loc;
    let (w, h) = (rect.size.w, rect.size.h);
    for (x, y, width, height) in [
        (0, 0, w, thickness),
        (0, h - thickness, w, thickness),
        (0, 0, thickness, h),
        (w - thickness, 0, thickness, h),
    ] {
        result.push(
            MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                (f64::from(pos.x + x) * scale, f64::from(pos.y + y) * scale),
                &edge,
                None,
                Some(Rect::from_size((1, 1).into()).to_f64()),
                Some((width, height).into()),
                Kind::Unspecified,
            )?
            .into(),
        );
    }
    Ok(())
}

pub fn elements<R: ImportAll + ImportMem>(
    state: &WindowMaker,
    renderer: &mut R,
    output: Rect,
) -> Result<Vec<FrameElement<R>>, R::Error>
where
    R::TextureId: Send + Clone + 'static,
{
    let scale = state.preferences.scale;
    let mut result = Vec::new();
    state.render_menu(renderer, output, &mut result)?;
    if let Some(mut rect) = state
        .seat
        .get_pointer()
        .and_then(|p| state.groups.rectangle(p.current_location().to_i32_floor()))
    {
        rect.loc -= output.loc;
        rect.size.w += 1;
        rect.size.h += 1;
        outline(renderer, &mut result, rect, scale, [255; 3], 1)?;
    }
    if let Some(mut rect) = state.snap_preview {
        rect.loc -= output.loc;
        outline(renderer, &mut result, rect, scale, [255; 3], 2)?;
    }
    let owner = state.space.elements().find_map(|w| {
        let top = w.toplevel()?;
        if top.current_state().states.contains(State::Activated) {
            top.parent()
        } else {
            None
        }
    });
    let mut tiles = state.tile_positions().peekable();
    for window in state.space.elements().rev().filter(|w| mapped(w)) {
        while let Some(tile) = tiles.next_if(|t| t.above(window)) {
            state.render_tiles(tile.clip(), renderer, output, &mut result)?;
        }
        let client = state.space.element_geometry(window).unwrap();
        let top = window.toplevel().unwrap();
        let miniature = mini(window);
        if miniature.is_some() && state.preferences.disable_miniwindows {
            continue;
        }
        if miniature.is_none() && !shaded(window) {
            let origin =
                (client.loc - window.geometry().loc - output.loc).to_physical_precise_round(scale);
            result.extend(window.render_elements::<FrameElement<R>>(
                renderer,
                origin,
                scale.into(),
                1.0,
            ));
            if !decorated(top) {
                if state.groups.border_selected(window) {
                    let mut rect = client;
                    rect.loc -= output.loc + Pos::from((BORDER, BORDER));
                    rect.size.w += 2 * BORDER;
                    rect.size.h += 2 * BORDER;
                    outline(
                        renderer,
                        &mut result,
                        rect,
                        scale,
                        state.preferences.frame.selected_border,
                        BORDER,
                    )?;
                }
                continue;
            }
        }
        let outer = miniature
            .map(|loc| tile_rect(loc, state.preferences.icon_size))
            .unwrap_or_else(|| outer_rect(client));
        let Some(clip) = outer.intersection(output) else {
            continue;
        };
        let pos = outer.loc - output.loc;
        let (title, app_id) = with_states(top.wl_surface(), |s| {
            let meta = s
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .unwrap()
                .lock()
                .unwrap();
            (
                meta.title.clone().unwrap_or_default(),
                meta.app_id.clone().unwrap_or_default(),
            )
        });
        let appearance = Appearance {
            title,
            app_id,
            width: outer.size.w,
            offset: clip.loc.x - outer.loc.x,
            visible: clip.size.w,
            owner: owner.as_ref() == Some(top.wl_surface()),
            active: top.current_state().states.contains(State::Activated),
            selected: state.groups.border_selected(window),
            icon_phase: miniature.and_then(|_| state.groups.icon_phase(window)),
            miniature: miniature.is_some(),
            pressed: state
                .pressed_frame
                .as_ref()
                .filter(|(w, _)| w == window)
                .map(|(_, p)| *p)
                .filter(|&part| {
                    state.seat.get_pointer().is_some_and(|pointer| {
                        hit(client, pointer.current_location().to_i32_floor()) == Some(part)
                    })
                }),
        };
        window.user_data().insert_if_missing(Cache::default);
        let mut cache = window.user_data().get::<Cache>().unwrap().0.borrow_mut();
        // The clipped title segments of a straddling window differ per monitor.
        let bars = match cache.entry(output.loc.x) {
            std::collections::hash_map::Entry::Occupied(entry)
                if entry.get().appearance == appearance =>
            {
                entry.into_mut()
            }
            entry => entry
                .insert_entry(Bars::draw(
                    appearance,
                    &state.preferences,
                    scale.ceil() as i32,
                ))
                .into_mut(),
        };
        let mut insert = |dx: i32,
                          dy: i32,
                          buf: &MemoryRenderBuffer,
                          size: Option<Size<i32, Logical>>|
         -> Result<(), R::Error> {
            result.push(
                MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    ((pos.x + dx) as f64 * scale, (pos.y + dy) as f64 * scale),
                    buf,
                    None,
                    size.map(|_| Rect::from_size((1, 1).into()).to_f64()),
                    size,
                    Kind::Unspecified,
                )?
                .into(),
            );
            Ok(())
        };
        insert(bars.appearance.offset, 0, &bars.title, None)?;
        if miniature.is_none() && !shaded(window) {
            insert(
                bars.appearance.offset,
                outer.size.h - BOTTOM,
                &bars.grip,
                None,
            )?;
            for x in [0, outer.size.w - 1] {
                insert(x, TOP, &bars.border, Some((1, client.size.h).into()))?;
            }
        }
    }
    for tile in tiles {
        state.render_tiles(tile.clip(), renderer, output, &mut result)?;
    }
    let pixels = output.size.to_physical_precise_round(scale);
    if let Some(bg) = state
        .preferences
        .texture
        .image(state.workspace, pixels.w, pixels.h)
    {
        result.push(
            MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                (0., 0.),
                &bg,
                None,
                Some(Rectangle::from_size(pixels.to_logical(1)).to_f64()),
                Some(output.size),
                Kind::Unspecified,
            )?
            .into(),
        );
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_a_miniature_reuses_the_first_hole_in_the_destination() {
        let output = Rect::new((0, 0).into(), (257, 128).into());
        let occupied = [(0, 64).into(), (128, 64).into()];
        let slot = free_slot(
            icon_slots(output, 64, 0, None),
            occupied.into_iter(),
            output.loc,
        );
        assert_eq!(slot, (1, (64, 64).into()));
    }

    #[test]
    fn rearranging_after_restore_keeps_yard_order_and_skips_the_clip() {
        use yard_rs::port::{RIGHT, TOP, VERTICAL};
        let first = Miniature(Cell::new(Some((0, (0, 64).into()))));
        let restored = Miniature::default();
        let last = Miniature(Cell::new(Some((2, (128, 64).into()))));
        let area = Rect::new((32, 0).into(), (96, 64).into());
        let clip = tile_rect((96, 0).into(), 32);
        let slots = icon_slots(area, 32, RIGHT | TOP | VERTICAL, Some(clip));
        compact_icons([&last, &restored, &first].into_iter(), slots, area.loc);
        assert_eq!(first.0.get(), Some((0, (96, 32).into())));
        assert_eq!(last.0.get(), Some((1, (64, 0).into())));
        assert_eq!(restored.0.get(), None);
    }

    #[test]
    fn a_minimized_window_survives_a_tiny_output_and_reappears_on_resize() {
        let tiny = Rect::new((0, 0).into(), (32, 16).into());
        let slots = icon_slots(tiny, 64, 0, None);
        let slot = free_slot(slots, std::iter::empty(), tiny.loc);
        assert_eq!(slot, (usize::MAX, tiny.loc));
        let icon = Miniature(Cell::new(Some(slot)));
        let larger = Rect::new((0, 0).into(), (128, 128).into());
        compact_icons(
            std::iter::once(&icon),
            icon_slots(larger, 64, 0, None),
            larger.loc,
        );
        assert_eq!(icon.0.get(), Some((0, (0, 64).into())));
    }

    #[test]
    fn solid_relief_matches_window_maker() {
        assert_eq!(relief_colors([0; 3]), ([182; 3], [97; 3]));
        assert_eq!(relief_colors([170; 3]), ([255; 3], [85; 3]));
        assert_eq!(relief_colors([255, 0, 0]), ([255, 0, 0], [127, 0, 0]));
    }

    #[test]
    fn frame_geometry_and_targets_agree() {
        let client = Rect::new((24, 57).into(), (320, 180).into());
        assert_eq!(client_rect(outer_rect(client)), client);
        for (pos, part) in [
            ((24, 57), None),
            ((23, 30), None),
            ((24, 32), Some(Part::Miniaturize)),
            ((180, 45), Some(Part::Title)),
            ((343, 45), Some(Part::Close)),
            ((23, 64), Some(Part::Resize(ResizeEdge::LEFT))),
            ((344, 64), Some(Part::Resize(ResizeEdge::RIGHT))),
            ((24, 237), Some(Part::Resize(ResizeEdge::BOTTOM_LEFT))),
            ((180, 237), Some(Part::Resize(ResizeEdge::BOTTOM))),
            ((343, 237), Some(Part::Resize(ResizeEdge::BOTTOM_RIGHT))),
            ((180, 246), None),
        ] {
            assert_eq!(hit(client, pos.into()), part);
        }
    }

    fn fixture() -> (Appearance, Theme) {
        let appearance = Appearance {
            width: 441,
            visible: 441,
            offset: 0,
            active: true,
            selected: false,
            icon_phase: None,
            owner: false,
            title: String::new(),
            miniature: false,
            app_id: String::new(),
            pressed: None,
        };
        let theme = Theme {
            textures: crate::plist::Value::Empty,
            border: [0; 3],
            focused_border: [0; 3],
            selected_border: [255; 3],
            owner: [102; 3],
            owner_text: [255; 3],
            active: [0; 3],
            inactive: [170; 3],
            active_text: [255; 3],
            inactive_text: [0; 3],
            grip: [170; 3],
            font: None,
            font_px: 12.,
            justify: 0,
        };
        (appearance, theme)
    }

    #[test]
    fn miniature_dashes_continue_across_corners_and_leave_contents_unchanged() {
        let mut tile = Strip::scaled(8, 8, 0, [90; 3], 2);
        selected_icon(&mut tile, 8, 0);
        assert_eq!(tile.rgb(3, 0), Some([255; 3]));
        assert_eq!(tile.rgb(4, 0), Some([0; 3]));
        assert_eq!(tile.rgb(7, 0), Some([0; 3]));
        assert_eq!(tile.rgb(7, 1), Some([255; 3]));
        assert_eq!(tile.rgb(3, 4), Some([90; 3]));
        selected_icon(&mut tile, 8, 7);
        assert_eq!(tile.rgb(4, 0), Some([255; 3]));
    }

    #[test]
    fn selection_overrides_both_active_and_inactive_border_colors() {
        let (mut a, mut theme) = fixture();
        theme.focused_border = [20; 3];
        theme.selected_border = [42; 3];
        for active in [true, false] {
            a.active = active;
            a.selected = true;
            assert_eq!(theme.edge(&a), [42; 3]);
            a.selected = false;
            assert_eq!(theme.edge(&a), if active { [20; 3] } else { [0; 3] });
        }
    }

    fn pixels(a: &Appearance, style: &Theme, density: i32) -> Vec<u32> {
        let mut result = Vec::new();
        for height in [TOP, BOTTOM] {
            let mut strip = Strip::scaled(a.visible, height, a.offset, style.edge(a), density);
            if height == TOP {
                draw_title(&mut strip, a, style);
            } else {
                draw_grip(&mut strip, a, style);
            }
            let mut bytes = vec![0; (height * a.visible * density * density * 4) as usize];
            strip.copy_xrgb(&mut bytes);
            result.extend(
                bytes
                    .chunks_exact(4)
                    .map(|p| u32::from_ne_bytes(p.try_into().unwrap())),
            );
        }
        result
    }

    #[test]
    fn classic_xterm_frame_pixels_and_scaled_buttons() {
        // 439x238 xterm at +270+200, default TS_NEW on X11.
        let (mut a, style) = fixture();
        let client = Rect::new((271, 226).into(), (439, 238).into());
        assert_eq!(
            outer_rect(client),
            Rect::new((270, 200).into(), (441, 273).into())
        );
        for density in [1, 2] {
            let image = pixels(&a, &style, density);
            let sample = |x: i32, y: i32| image[((y * a.width * density + x) * density) as usize];
            for (x, y, c) in [
                (0, 0, 0),
                (1, 1, 182),
                (24, 2, 97),
                (25, 1, 0),
                (26, 1, 182),
                (414, 2, 97),
                (415, 2, 0),
                (416, 2, 182),
                (439, 2, 97),
                (440, 1, 0),
                (28, 24, 97),
                (28, 25, 0),
                (8, 8, 255),
                (9, 10, 255),
                (9, 11, 0),
                (17, 17, 255),
                (423, 8, 255),
                (424, 8, 255),
                (425, 8, 0),
                (426, 12, 255),
                (429, 12, 255),
                (14, 26, 85),
                (14, 27, 255),
                (28, 28, 170),
                (29, 28, 85),
                (30, 28, 255),
                (410, 33, 85),
                (411, 33, 255),
                (439, 33, 170),
                (439, 34, 0),
            ] {
                assert_eq!(
                    sample(x, y),
                    u32::from_be_bytes([255, c, c, c]),
                    "({x}, {y}) at {density}x"
                );
            }
        }
        a.pressed = Some(Part::Close);
        let down = pixels(&a, &style, 1);
        assert_eq!(down[441 + 416], 0xff000000);
        assert_eq!(down[8 * 441 + 423], 0xffffffff);
        assert_eq!(down[9 * 441 + 424], 0xff000000);
    }

    #[test]
    fn clipped_gradients_match_the_full_title_buttons_and_grip() {
        let (mut a, mut style) = fixture();
        for kind in ["hgradient", "vgradient", "dgradient", "mhgradient,black"] {
            style.textures = crate::plist::parse(&format!(
                "{{ FTitleBack=({kind},red,blue);ResizebarBack=({kind},red,blue); }}"
            ))
            .unwrap();
            assert!(style.texture("FTitleBack", a.width, TITLE).is_some());
            a.visible = a.width;
            a.offset = 0;
            let full = pixels(&a, &style, 1);
            for (offset, visible) in [(0, 23), (18, 54), (292, 145), (425, 16)] {
                a.offset = offset;
                a.visible = visible;
                let clipped = pixels(&a, &style, 1);
                for (row, part) in full
                    .chunks_exact(a.width as usize)
                    .zip(clipped.chunks_exact(visible as usize))
                {
                    assert_eq!(&row[offset as usize..(offset + visible) as usize], part);
                }
            }
        }
    }

    #[test]
    fn button_hits_follow_the_visible_rectangles_and_width_thresholds() {
        for width in [49, 50, 99, 100, 439] {
            let client = Rect::new((1, TOP).into(), (width, 10).into());
            for x in 0..width + 2 {
                let expected = if width >= 100 && (1..=25).contains(&x) {
                    Part::Miniaturize
                } else if width >= 50 && (width - 23..=width).contains(&x) {
                    Part::Close
                } else {
                    Part::Title
                };
                assert_eq!(hit(client, (x, 0).into()), Some(Part::Title));
                assert_eq!(hit(client, (x, 1).into()), Some(expected));
                assert_eq!(hit(client, (x, 25).into()), Some(expected));
            }
        }
    }

    #[test]
    fn narrow_title_bar_only_offers_visible_buttons() {
        let client = Rect::new((0, TOP).into(), (16, 8).into());
        assert_eq!(hit(client, (0, 0).into()), Some(Part::Title));
        assert_eq!(hit(client, (15, 0).into()), Some(Part::Title));
    }
}
