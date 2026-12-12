//! Shared Window Maker drawing primitives for Wayland decorations, menus and clients.
use ab_glyph::{point, Font, FontArc, ScaleFont};
use smithay::{
    backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer},
    utils::Transform,
};
use std::process::Command;
type Rgb = [u8; 3];
const TITLE: i32 = 22;

// Match wTextureMakeSolid, including its special relief colours for black.
pub fn relief_colors(rgb: Rgb) -> (Rgb, Rgb) {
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

pub fn font_size(pattern: &str, default: f32) -> f32 {
    pattern
        .split(':')
        .find_map(|s| {
            s.strip_prefix("pixelsize=")?
                .trim_matches('"')
                .parse::<f32>()
                .ok()
        })
        .filter(|v| v.is_finite())
        .unwrap_or(default)
        .clamp(6., 64.)
}

fn font_height(font: &FontArc, px: f32) -> f32 {
    font.units_per_em()
        .map_or(px, |em| px * font.height_unscaled() / em)
}

pub fn text_width(font: &FontArc, text: &str, px: f32) -> i32 {
    let f = font.as_scaled(font_height(font, px));
    text.chars()
        .filter(|c| !c.is_control())
        .map(|c| f.h_advance(f.glyph_id(c)))
        .sum::<f32>()
        .round() as i32
}

pub fn load_font(pattern: &str) -> Option<FontArc> {
    let result = Command::new("fc-match")
        .args(["-f", "%{file}", "--", pattern])
        .output()
        .ok()?;
    let path = std::str::from_utf8(&result.stdout).ok()?;
    FontArc::try_from_vec(std::fs::read(path).ok()?).ok()
}

// Small, opaque strips keep texture storage independent of the client surface height.
pub struct Strip {
    pixels: Vec<u8>,
    width: i32,
    height: i32,
    offset: i32,
    density: i32,
}
impl Strip {
    pub fn new(width: i32, height: i32, offset: i32, color: Rgb) -> Self {
        Self::scaled(width, height, offset, color, 1)
    }

    /// Draw in logical coordinates, rasterizing glyphs and bevels at buffer resolution.
    pub fn scaled(width: i32, height: i32, offset: i32, color: Rgb, density: i32) -> Self {
        let mut s = Self {
            pixels: vec![0; width as usize * height as usize * 4 * (density * density) as usize],
            width: width * density,
            height: height * density,
            offset: offset * density,
            density,
        };
        s.rect(offset, 0, width, height, color);
        s
    }
    /// Sample a logical pixel before compositing a clipped frame segment.
    pub fn rgb(&self, x: i32, y: i32) -> Option<Rgb> {
        let x = x.checked_mul(self.density)?.checked_sub(self.offset)?;
        let y = y.checked_mul(self.density)?;
        if !(0..self.width).contains(&x) || !(0..self.height).contains(&y) {
            return None;
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        Some([self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]])
    }
    pub fn density(&self) -> i32 {
        self.density
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, [r, g, b]: Rgb) {
        let d = self.density;
        let (x, y, w, h) = (x * d, y * d, w * d, h * d);
        let start = (x - self.offset).clamp(0, self.width);
        let end = (x.saturating_add(w) - self.offset).clamp(start, self.width);
        for row in y.max(0)..(y + h).min(self.height) {
            let begin = ((row * self.width + start) * 4) as usize;
            for px in self.pixels[begin..begin + ((end - start) * 4) as usize].chunks_exact_mut(4) {
                px.copy_from_slice(&[r, g, b, 255]);
            }
        }
    }
    /// Apply libwraster relief in logical pixels before drawing text.
    pub fn texture_bevel(&mut self, mode: i32) {
        let d = self.density;
        let w = self.width / d;
        let h = self.height / d;
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for row in self
            .pixels
            .chunks_exact(self.width.max(1) as usize * 4)
            .step_by(d as usize)
        {
            for pixel in row.chunks_exact(4).step_by(d as usize) {
                rgb.extend_from_slice(&pixel[..3]);
            }
        }
        if bevel_rs::port::wr_bevel(&mut rgb, w as u32, 3, mode) == 1 {
            for (i, c) in rgb.chunks_exact(3).enumerate() {
                self.rect(
                    self.offset / d + i as i32 % w,
                    i as i32 / w,
                    1,
                    1,
                    [c[0], c[1], c[2]],
                );
            }
        }
    }

    // Clip edges are horizontal, vertical or 45-degree segments.
    pub(crate) fn clip_edges(&mut self, size: i32) {
        debug_assert_eq!(self.density, 1);
        for index in 0..12 {
            let line = clip_rs::port::wm_clip_bevel(size, index);
            let dx = line.x1 - line.x0;
            let dy = line.y1 - line.y0;
            for i in 0..=dx.abs().max(dy.abs()) {
                let x = line.x0 + i * dx.signum();
                let y = line.y0 + i * dy.signum();
                if !(0..size).contains(&x) || !(0..size).contains(&y) {
                    continue;
                }
                let offset = ((y * size + x) * 4) as usize;
                for c in &mut self.pixels[offset..offset + 3] {
                    *c = if line.effect == 0 {
                        0
                    } else {
                        (*c as i32 + line.effect).clamp(0, 255) as u8
                    };
                }
            }
        }
    }

    pub(crate) fn at_density(self, d: i32) -> Self {
        if d == 1 {
            return self;
        }
        let mut out = Self::scaled(self.width, self.height, 0, [0; 3], d);
        for (i, c) in self.pixels.chunks_exact(4).enumerate() {
            out.rect(
                i as i32 % self.width,
                i as i32 / self.width,
                1,
                1,
                [c[0], c[1], c[2]],
            );
        }
        out
    }

    pub fn bevel(&mut self, x: i32, y: i32, w: i32, h: i32, bg: Rgb) {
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
    pub fn text(&mut self, font: &FontArc, title: &str, x: i32, width: i32, color: Rgb) {
        self.label(font, title, (x, 0), width, color, true);
    }

    pub fn label(
        &mut self,
        font: &FontArc,
        title: &str,
        (x, y): (i32, i32),
        width: i32,
        color: Rgb,
        center: bool,
    ) {
        self.draw_label(font, title, (x, y), width, color, center, 14., TITLE as f32);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn label_px(
        &mut self,
        font: &FontArc,
        title: &str,
        pos: (i32, i32),
        width: i32,
        color: Rgb,
        center: bool,
        px: f32,
    ) {
        let height = font_height(font, px);
        self.draw_label(font, title, pos, width, color, center, height, height);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_label(
        &mut self,
        font: &FontArc,
        title: &str,
        (x, y): (i32, i32),
        width: i32,
        color: Rgb,
        center: bool,
        font_px: f32,
        line_h: f32,
    ) {
        if width < 5 {
            return;
        }
        let d = self.density;
        let (x, y, width) = (x * d, y * d, width * d);
        let font = font.as_scaled(font_px * d as f32);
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
        let left = x as f32
            + if center {
                (width as f32 - advance) * 0.5
            } else {
                0.0
            };
        let baseline = y as f32 + (line_h * d as f32 - font.height()) * 0.5 + font.ascent();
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
    /// Copy the opaque RGBA canvas into a Wayland XRGB8888 shared memory slot.
    pub fn copy_xrgb(&self, dst: &mut [u8]) {
        for (src, pixel) in self.pixels.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            pixel.copy_from_slice(&u32::from_be_bytes([255, src[0], src[1], src[2]]).to_ne_bytes());
        }
    }

    /// Blit an RGB image without scaling, clipping at the canvas boundary.
    pub fn blit(&mut self, image: &image::RgbImage, x: i32, y: i32) {
        for (dy, row) in image.rows().enumerate() {
            let dest_y = y + dy as i32;
            if !(0..self.height).contains(&dest_y) {
                continue;
            }
            for (dx, px) in row.enumerate() {
                let dest_x = x + dx as i32 - self.offset;
                if (0..self.width).contains(&dest_x) {
                    let idx = ((dest_y * self.width + dest_x) * 4) as usize;
                    self.pixels[idx..idx + 3].copy_from_slice(&px.0);
                }
            }
        }
    }

    pub fn blend(&mut self, image: &image::RgbaImage, dx: i32, dy: i32) {
        for (i, j, pixel) in image.enumerate_pixels() {
            let (x, y) = (dx + i as i32 - self.offset, dy + j as i32);
            if (0..self.width).contains(&x) && (0..self.height).contains(&y) {
                let start = ((y * self.width + x) * 4) as usize;
                let dst: &mut [u8; 4] = (&mut self.pixels[start..start + 4]).try_into().unwrap();
                // RCombineArea uses 256 as divisor for an RGB tile, even
                // for fully transparent and fully opaque source pixels.
                let a = u16::from(pixel[3]);
                for (out, &src) in dst[..3].iter_mut().zip(&pixel.0) {
                    *out = ((u16::from(*out) * (255 - a) + u16::from(src) * a) / 256) as u8;
                }
            }
        }
    }

    /// Render built-in Window Maker XPM resources with transparency and RGB colours.
    pub fn xpm(&mut self, source: &str, x: i32, y: i32, size: (i32, i32)) -> Option<()> {
        let mut lines = source
            .lines()
            .filter_map(|s| s.trim_start().strip_prefix('"'));
        let mut fields = lines
            .next()?
            .trim_end_matches([',', '"'])
            .split_whitespace()
            .map(|s| s.parse::<usize>().ok());
        let (w, h, n, cpp) = (
            fields.next()??,
            fields.next()??,
            fields.next()??,
            fields.next()??,
        );
        if !(1..=4096).contains(&w)
            || !(1..=4096).contains(&h)
            || !(1..=8).contains(&cpp)
            || !(1..=65536).contains(&n)
        {
            return None;
        }
        let mut colors = std::collections::HashMap::new();
        for row in lines.by_ref().take(n) {
            let key = row.get(..cpp)?;
            if let Some((_, hex)) = row[cpp..].split_once("c #") {
                let hex = hex.split(|ch: char| !ch.is_ascii_hexdigit()).next()?;
                let rgb = crate::background::parse_color(&format!("#{hex}"))?;
                colors.insert(key, rgb);
            }
        }
        let rows: Vec<_> = lines.take(h).collect();
        if rows.len() != h || rows.iter().any(|r| r.len() < w * cpp) || colors.is_empty() {
            return None;
        }
        for dy in 0..size.1 {
            let row = rows.get(dy as usize * h / size.1 as usize)?;
            for dx in 0..size.0 {
                let k = (dx as usize * w / size.0 as usize) * cpp;
                if let Some(&rgb) = colors.get(row.get(k..k + cpp)?) {
                    self.rect(x + dx, y + dy, 1, 1, rgb);
                }
            }
        }
        Some(())
    }

    /// Copy a logical texture sample into an unscaled or HiDPI panel.
    pub fn sample_at(&mut self, source: &Self, x: i32, y: i32) {
        debug_assert_eq!(source.density, 1);
        for (i, pixel) in source.pixels.chunks_exact(4).enumerate() {
            self.rect(
                x + i as i32 % source.width,
                y + i as i32 / source.width,
                1,
                1,
                [pixel[0], pixel[1], pixel[2]],
            );
        }
    }
    pub fn horizontal_slice(self, left: i32, width: i32) -> Self {
        let start = (left * self.density).clamp(0, self.width);
        let end = (start + width * self.density).clamp(start, self.width);
        if start == 0 && end == self.width {
            return self;
        }
        let pixels = self
            .pixels
            .chunks_exact(self.width as usize * 4)
            .flat_map(|r| r[start as usize * 4..end as usize * 4].iter().copied())
            .collect();
        Self {
            pixels,
            width: end - start,
            offset: self.offset + start,
            ..self
        }
    }

    pub fn buffer(self) -> MemoryRenderBuffer {
        MemoryRenderBuffer::from_slice(
            &self.pixels,
            Fourcc::Abgr8888,
            (self.width, self.height),
            self.density,
            Transform::Normal,
            None,
        )
    }
}
