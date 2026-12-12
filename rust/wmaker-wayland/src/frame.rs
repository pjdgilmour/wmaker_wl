//! Native Window Maker title and resize bars. Locations in Space refer to client content.
use crate::{
    desktop::mapped, grabs::resize_grab::ResizeEdge, handlers::decoration::server_frame,
    WindowMaker,
};
use ab_glyph::{point, Font, FontArc, ScaleFont};
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                surface::WaylandSurfaceRenderElement,
                AsRenderElements, Kind,
            },
            gles::GlesRenderer,
        },
    },
    desktop::Window,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel::State,
        wayland_server::protocol::wl_surface::WlSurface,
    },
    utils::{Logical, Point, Rectangle, Size, Transform},
    wayland::{
        compositor::with_states,
        shell::xdg::{ToplevelSurface, XdgToplevelSurfaceData},
    },
};
use std::{
    cell::{Cell, RefCell},
    process::Command,
};

const TITLE: i32 = 22;
const GRIP: i32 = 8;
const TILE: i32 = 64;
type Rect = Rectangle<i32, Logical>;
type Pos = Point<i32, Logical>;
type Rgb = [u8; 3];

// Match wTextureMakeSolid, including its special relief colours for black.
fn relief_colors(rgb: Rgb) -> (Rgb, Rgb) {
    use color_rs::port::{wr_hsv_to_rgb, wr_rgb_to_hsv};
    let [r, g, b] = rgb;
    if rgb == [0; 3] {
        return ([0xb6; 3], [0x61; 3]);
    }
    let hsv = wr_rgb_to_hsv(u32::from_be_bytes([0, r, g, b]));
    let value = hsv & 255;
    let shade = |v| {
        let [_, r, g, b] = wr_hsv_to_rgb((hsv & !255) | v).to_be_bytes();
        [r, g, b]
    };
    (shade((value * 16 / 10).min(255)), shade(value / 2))
}

pub struct Theme {
    pub active: Rgb,
    pub inactive: Rgb,
    pub active_text: Rgb,
    pub inactive_text: Rgb,
    pub grip: Rgb,
    pub font: Option<FontArc>,
}

pub fn load_font(pattern: &str) -> Option<FontArc> {
    let result = Command::new("fc-match")
        .args(["-f", "%{file}", "--", pattern])
        .output()
        .ok()?;
    let path = std::str::from_utf8(&result.stdout).ok()?;
    FontArc::try_from_vec(std::fs::read(path).ok()?).ok()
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
struct Miniature(Cell<Option<Pos>>);

fn mini(window: &Window) -> Option<Pos> {
    window
        .user_data()
        .get::<Miniature>()
        .and_then(|m| m.0.get())
}
pub fn shown(window: &Window) -> bool {
    mapped(window) && mini(window).is_none()
}

pub fn decorated(top: &ToplevelSurface) -> bool {
    server_frame(top) && !top.current_state().states.contains(State::Fullscreen)
}

pub fn client_rect(outer: Rect) -> Rect {
    Rect::new(
        outer.loc + Pos::from((1, TITLE)),
        (
            (outer.size.w - 2).max(1),
            (outer.size.h - TITLE - GRIP).max(1),
        )
            .into(),
    )
}
pub fn outer_rect(client: Rect) -> Rect {
    Rect::new(
        client.loc - Pos::from((1, TITLE)),
        (
            client.size.w.saturating_add(2),
            client.size.h.saturating_add(TITLE + GRIP),
        )
            .into(),
    )
}
fn tile_rect(loc: Pos) -> Rect {
    Rect::new(loc, (TILE, TILE).into())
}
fn hit(client: Rect, pos: Pos) -> Option<Part> {
    let outer = outer_rect(client);
    if !outer.contains(pos) || client.contains(pos) {
        return None;
    }
    let x = pos.x - outer.loc.x;
    let w = outer.size.w;
    if pos.y < client.loc.y {
        if w >= TITLE * 3 && x < TITLE {
            return Some(Part::Miniaturize);
        }
        if w >= TITLE * 2 && x >= w - TITLE {
            return Some(Part::Close);
        }
        return Some(Part::Title);
    }
    let corner = ((w - 20) / 2).clamp(0, 28);
    let edge = if pos.y < client.loc.y + client.size.h {
        if x == 0 {
            ResizeEdge::LEFT
        } else {
            ResizeEdge::RIGHT
        }
    } else if x < corner {
        ResizeEdge::BOTTOM_LEFT
    } else if x >= w - corner {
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
        for window in self.space.elements().rev().filter(|w| mapped(w)) {
            if let Some(loc) = mini(window) {
                if tile_rect(loc).to_f64().contains(pos) {
                    return Some(Target::Frame(window.clone(), Part::Restore));
                }
                continue;
            }
            let client = self.space.element_geometry(window)?;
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

    pub fn miniaturize(&mut self, window: &Window, serial: smithay::utils::Serial) {
        let Some(out) = self
            .space
            .outputs()
            .next()
            .and_then(|o| self.space.output_geometry(o))
        else {
            return;
        };
        let occupied: Vec<_> = self.space.elements().filter_map(mini).collect();
        let cols = (out.size.w / TILE).max(1);
        let rows = (out.size.h / TILE).max(1);
        let loc = (0..rows)
            .flat_map(|row| {
                (0..cols).map(move |col| {
                    out.loc + Pos::from((col * TILE, (out.size.h - (row + 1) * TILE).max(0)))
                })
            })
            .find(|p| !occupied.contains(p))
            .unwrap_or(out.loc);
        window.user_data().insert_if_missing(Miniature::default);
        window
            .user_data()
            .get::<Miniature>()
            .unwrap()
            .0
            .set(Some(loc));
        window.set_activated(false);
        window.toplevel().unwrap().send_pending_configure();
        self.focus_top(serial);
    }
}

pub fn restore(window: &Window) {
    if let Some(m) = window.user_data().get::<Miniature>() {
        m.0.set(None);
    }
}

// Small, opaque strips keep texture storage independent of the client surface height.
struct Strip {
    pixels: Vec<u8>,
    width: i32,
    height: i32,
    offset: i32,
}
impl Strip {
    fn new(width: i32, height: i32, offset: i32, color: Rgb) -> Self {
        let mut s = Self {
            pixels: vec![0; width as usize * height as usize * 4],
            width,
            height,
            offset,
        };
        s.rect(offset, 0, width, height, color);
        s
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, [r, g, b]: Rgb) {
        let start = (x - self.offset).clamp(0, self.width);
        let end = (x.saturating_add(w) - self.offset).clamp(start, self.width);
        for row in y.max(0)..(y + h).min(self.height) {
            let begin = ((row * self.width + start) * 4) as usize;
            for px in self.pixels[begin..begin + ((end - start) * 4) as usize].chunks_exact_mut(4) {
                px.copy_from_slice(&[r, g, b, 255]);
            }
        }
    }
    fn bevel(&mut self, x: i32, y: i32, w: i32, h: i32, bg: Rgb) {
        if w <= 0 || h <= 0 {
            return;
        }
        let (light, dim) = relief_colors(bg);
        self.rect(x, y, w, h, bg);
        self.rect(x, y, w - 1, 1, light);
        self.rect(x, y, 1, h - 1, light);
        self.rect(x + 1, y + h - 2, w - 2, 1, dim);
        self.rect(x + w - 2, y + 1, 1, h - 2, dim);
        self.rect(x, y + h - 1, w, 1, [0; 3]);
        self.rect(x + w - 1, y, 1, h, [0; 3]);
    }
    fn text(&mut self, font: &FontArc, title: &str, x: i32, width: i32, color: Rgb) {
        if width < 5 {
            return;
        }
        let font = font.as_scaled(14.0);
        let mut line = Vec::new();
        let mut advance = 0.;
        for c in title.chars().filter(|c| !c.is_control()) {
            let id = font.glyph_id(c);
            let step = font.h_advance(id);
            if advance + step > width as f32 {
                let dots = font.glyph_id('…');
                while let Some((_, at)) = line.last() {
                    if *at + font.h_advance(dots) <= width as f32 {
                        break;
                    }
                    line.pop();
                }
                if let Some((last, at)) = line.last_mut() {
                    *last = dots;
                    advance = *at + font.h_advance(dots);
                }
                break;
            }
            line.push((id, advance));
            advance += step;
        }
        let left = x as f32 + (width as f32 - advance) * 0.5;
        let baseline = (TITLE as f32 - font.height()) * 0.5 + font.ascent();
        for (id, at) in line {
            let glyph = id.with_scale_and_position(
                font.scale(),
                point((left + at).round(), baseline.round()),
            );
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|dx, dy, a| {
                    let gx = bounds.min.x as i32 + dx as i32;
                    let gy = bounds.min.y as i32 + dy as i32;
                    if gx < x
                        || gx >= x + width
                        || gx < self.offset
                        || gx >= self.offset + self.width
                        || !(0..self.height).contains(&gy)
                    {
                        return;
                    }
                    let idx = ((gy * self.width + gx - self.offset) * 4) as usize;
                    for (p, fg) in self.pixels[idx..idx + 3].iter_mut().zip(color) {
                        *p = (*p as f32 * (1. - a) + fg as f32 * a).round() as u8;
                    }
                });
            }
        }
    }
    fn buffer(self) -> MemoryRenderBuffer {
        MemoryRenderBuffer::from_slice(
            &self.pixels,
            Fourcc::Abgr8888,
            (self.width, self.height),
            1,
            Transform::Normal,
            None,
        )
    }
}

#[derive(PartialEq, Eq)]
struct Appearance {
    width: i32,
    offset: i32,
    visible: i32,
    active: bool,
    title: String,
    miniature: bool,
    pressed: Option<Part>,
}
struct Bars {
    appearance: Appearance,
    title: MemoryRenderBuffer,
    grip: MemoryRenderBuffer,
    border: MemoryRenderBuffer,
}
#[derive(Default)]
struct Cache(RefCell<Option<Bars>>);

impl Bars {
    fn draw(a: Appearance, theme: &Theme) -> Self {
        let w = a.width;
        let fg = if a.active {
            theme.active_text
        } else {
            theme.inactive_text
        };
        let bg = if a.active {
            theme.active
        } else {
            theme.inactive
        };
        let mut top = Strip::new(
            a.visible,
            if a.miniature { TILE } else { TITLE },
            a.offset,
            bg,
        );
        if a.miniature {
            top.bevel(0, 0, TILE, TILE, theme.grip);
            top.bevel(6, 25, 52, 32, bg);
            top.rect(8, 33, 47, 21, theme.grip);
            if let Some(font) = &theme.font {
                top.text(font, &a.title, 3, TILE - 6, [0; 3]);
            }
        } else {
            let left = if w >= TITLE * 3 { TITLE } else { 0 };
            let right = if w >= TITLE * 2 { TITLE } else { 0 };
            top.bevel(left, 0, w - left - right, TITLE, bg);
            if let Some(font) = &theme.font {
                top.text(font, &a.title, left + 3, w - left - right - 6, fg);
            }
            for (x, part, present) in [
                (0, Part::Miniaturize, left > 0),
                (w - TITLE, Part::Close, right > 0),
            ] {
                if !present {
                    continue;
                }
                let down = a.pressed == Some(part);
                let ink = if down { [0; 3] } else { fg };
                top.bevel(x, 0, TITLE, TITLE, if down { [255; 3] } else { bg });
                let x = x + (TITLE - 10) / 2 + i32::from(down);
                let y = (TITLE - 10) / 2 + i32::from(down);
                // Ten-pixel button masks from PRED_CLOSE_XPM and PRED_ICONIFY_XPM.
                for j in 0..10 {
                    if part == Part::Close {
                        top.rect(x + j, y + j, 1, 1, ink);
                        top.rect(x + 9 - j, y + j, 1, 1, ink);
                    } else if j < 3 || j == 9 {
                        top.rect(x, y + j, 10, 1, ink);
                    } else {
                        top.rect(x, y + j, 1, 1, ink);
                        top.rect(x + 9, y + j, 1, 1, ink);
                    }
                }
            }
        }
        let mut grip = Strip::new(a.visible, GRIP, a.offset, theme.grip);
        grip.bevel(0, 0, w, GRIP, theme.grip);
        let corner = ((w - 20) / 2).clamp(0, 28);
        let (light, dim) = relief_colors(theme.grip);
        for x in [corner, w - corner - 1] {
            grip.rect(x, 1, 1, GRIP - 2, dim);
            grip.rect(x + 1, 1, 1, GRIP - 2, light);
        }
        Self {
            appearance: a,
            title: top.buffer(),
            grip: grip.buffer(),
            border: Strip::new(1, 1, 0, [0; 3]).buffer(),
        }
    }
}

smithay::backend::renderer::element::render_elements! {
    pub FrameElement<=GlesRenderer>;
    Surface=WaylandSurfaceRenderElement<GlesRenderer>,
    Bar=MemoryRenderBufferRenderElement<GlesRenderer>,
}

pub fn elements(
    state: &WindowMaker,
    renderer: &mut GlesRenderer,
    output: Rect,
) -> Result<Vec<FrameElement>, smithay::backend::renderer::gles::GlesError> {
    let mut result = Vec::new();
    for window in state.space.elements().rev().filter(|w| mapped(w)) {
        let client = state.space.element_geometry(window).unwrap();
        let top = window.toplevel().unwrap();
        let miniature = mini(window);
        if miniature.is_none() {
            let origin = (client.loc - window.geometry().loc - output.loc).to_physical(1);
            result.extend(window.render_elements::<FrameElement>(
                renderer,
                origin,
                1.0.into(),
                1.0,
            ));
            if !decorated(top) {
                continue;
            }
        }
        let outer = miniature
            .map(tile_rect)
            .unwrap_or_else(|| outer_rect(client));
        let Some(clip) = outer.intersection(output) else {
            continue;
        };
        let pos = outer.loc - output.loc;
        let title = with_states(top.wl_surface(), |s| {
            s.data_map
                .get::<XdgToplevelSurfaceData>()
                .unwrap()
                .lock()
                .unwrap()
                .title
                .clone()
                .unwrap_or_default()
        });
        let appearance = Appearance {
            title,
            width: outer.size.w,
            offset: clip.loc.x - outer.loc.x,
            visible: clip.size.w,
            active: top.current_state().states.contains(State::Activated),
            miniature: miniature.is_some(),
            pressed: state
                .pressed_frame
                .as_ref()
                .filter(|(w, _)| w == window)
                .map(|(_, p)| *p),
        };
        window.user_data().insert_if_missing(Cache::default);
        let mut cache = window.user_data().get::<Cache>().unwrap().0.borrow_mut();
        if cache.as_ref().is_none_or(|c| c.appearance != appearance) {
            *cache = Some(Bars::draw(appearance, &state.preferences.frame));
        }
        let bars = cache.as_ref().unwrap();
        let mut insert = |dx: i32,
                          dy: i32,
                          buf: &MemoryRenderBuffer,
                          size: Option<Size<i32, Logical>>|
         -> Result<(), smithay::backend::renderer::gles::GlesError> {
            result.push(
                MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    ((pos.x + dx) as f64, (pos.y + dy) as f64),
                    buf,
                    None,
                    None,
                    size,
                    Kind::Unspecified,
                )?
                .into(),
            );
            Ok(())
        };
        insert(bars.appearance.offset, 0, &bars.title, None)?;
        if miniature.is_none() {
            insert(
                bars.appearance.offset,
                outer.size.h - GRIP,
                &bars.grip,
                None,
            )?;
            for x in [0, outer.size.w - 1] {
                insert(x, TITLE, &bars.border, Some((1, client.size.h).into()))?;
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            ((23, 34), None),
            ((24, 35), Some(Part::Miniaturize)),
            ((180, 45), Some(Part::Title)),
            ((343, 45), Some(Part::Close)),
            ((23, 64), Some(Part::Resize(ResizeEdge::LEFT))),
            ((344, 64), Some(Part::Resize(ResizeEdge::RIGHT))),
            ((24, 237), Some(Part::Resize(ResizeEdge::BOTTOM_LEFT))),
            ((180, 237), Some(Part::Resize(ResizeEdge::BOTTOM))),
            ((343, 237), Some(Part::Resize(ResizeEdge::BOTTOM_RIGHT))),
            ((180, 245), None),
        ] {
            assert_eq!(hit(client, pos.into()), part);
        }
    }

    #[test]
    fn narrow_title_bar_only_offers_visible_buttons() {
        let client = Rect::new((0, TITLE).into(), (16, 8).into());
        assert_eq!(hit(client, (0, 0).into()), Some(Part::Title));
        assert_eq!(hit(client, (15, 0).into()), Some(Part::Title));
    }
}
