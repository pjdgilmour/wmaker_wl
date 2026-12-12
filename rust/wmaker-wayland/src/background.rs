//! WorkspaceBack and WorkspaceSpecificBack textures for native outputs.
use crate::{
    plist::{domain, Value},
    widgets::Strip,
};
use gradient_rs::port::Gradient;
use image::{
    imageops::{self, FilterType},
    ImageReader, Rgb, RgbImage,
};
use smithay::backend::renderer::element::memory::MemoryRenderBuffer;
use std::{
    cell::RefCell,
    collections::HashMap,
    env,
    path::{Path, PathBuf},
    sync::LazyLock,
};

type Color = [u8; 3];

// Reuse WINGs' colour table without requiring a running X server. make-rgb
// also produced truncated entries for multi-word names ("green" immediately
// followed by "GreenYellow"). Those aliases would overwrite genuine names.
static NAMED_COLORS: LazyLock<HashMap<String, Color>> = LazyLock::new(|| {
    let mut result = HashMap::new();
    let mut rows = include_str!("../../../WINGs/rgb.h")
        .lines()
        .filter_map(|line| {
            let (rgb, text) = line.trim_start().strip_prefix("{{")?.split_once("}, \"")?;
            let name = text.split_once('"')?.0.to_ascii_lowercase();
            let mut c = rgb.split(',').map(|n| n.trim().parse::<u8>().ok());
            Some((name, [c.next()??, c.next()??, c.next()??]))
        })
        .peekable();
    while let Some((name, rgb)) = rows.next() {
        if !rows.peek().is_some_and(|(next, c)| {
            *c == rgb && next.len() > name.len() && next.starts_with(&name)
        }) {
            result.insert(name, rgb);
        }
    }
    result
});

pub fn parse_color(value: &str) -> Option<Color> {
    let value = value.trim().to_ascii_lowercase();
    let component = |s: &str| {
        if !(1..=4).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let max = (1u32 << (4 * s.len())) - 1;
        Some(((u32::from_str_radix(s, 16).ok()? * 255 + max / 2) / max) as u8)
    };
    let (r, g, b) = if let Some(hex) = value.strip_prefix('#') {
        if !hex.is_ascii() || hex.len() % 3 != 0 {
            return None;
        }
        let n = hex.len() / 3;
        (&hex[..n], &hex[n..2 * n], &hex[2 * n..])
    } else if let Some(rgb) = value.strip_prefix("rgb:") {
        let mut parts = rgb.split('/');
        let channels = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        channels
    } else {
        return NAMED_COLORS.get(&value.replace(' ', "")).copied();
    };
    Some([component(r)?, component(g)?, component(b)?])
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Tile,
    Center,
    Scale,
    Fit,
    Fill,
}

enum Texture {
    Solid(Color),
    Gradient(char, Vec<Color>),
    Pixmap(Mode, PathBuf, Color),
    Interwoven([[Color; 2]; 2], [i32; 2]),
    Textured(char, PathBuf, u8, [Color; 2]),
}

pub fn expand(path: &str) -> PathBuf {
    for prefix in ["~", "$HOME", "$(HOME)"] {
        if let (Ok(rest), Some(home)) = (Path::new(path).strip_prefix(prefix), env::var_os("HOME"))
        {
            return PathBuf::from(home).join(rest);
        }
    }
    let prefix = env::current_exe()
        .ok()
        .and_then(|v| v.parent()?.parent().map(Path::to_owned));
    if let Some(prefix) = prefix {
        if let Ok(rest) = Path::new(path).strip_prefix("#pkgdatadir#") {
            return prefix.join("share/WindowMaker").join(rest);
        }
        if path == "#pixmapdir#" {
            return prefix.join("share/pixmaps");
        }
    }
    path.into()
}

fn locate(value: &str, defaults: &Value) -> Option<PathBuf> {
    let path = expand(value);
    std::iter::once(path.clone())
        .chain(
            defaults
                .get("PixmapPath")
                .array()
                .iter()
                .filter_map(Value::string)
                .map(|dir| expand(dir).join(&path)),
        )
        .find(|p| p.is_file())
}

fn parse_texture(value: &Value, defaults: &Value) -> Result<Texture, String> {
    let Some((kind, args)) = value.array().split_first() else {
        return Err("expected a texture array".into());
    };
    let kind = kind.string().unwrap_or_default().to_ascii_lowercase();
    let color = |v: &Value| {
        v.string()
            .and_then(parse_color)
            .ok_or_else(|| "invalid or unsupported colour".to_owned())
    };
    let file = |v: &Value| {
        v.string()
            .and_then(|s| locate(s, defaults))
            .ok_or("wallpaper file not found")
    };
    // Texture parameters in defaults.c are read with atoi.
    let integer = |v: &Value| -> Result<i32, &str> {
        let s = v.string().ok_or("expected an integer")?.trim_start();
        let n = s
            .bytes()
            .enumerate()
            .take_while(|(i, b)| b.is_ascii_digit() || (*i == 0 && matches!(b, b'+' | b'-')))
            .count();
        Ok(s[..n].parse().unwrap_or_default())
    };
    match (kind.as_str(), args) {
        ("solid", [c]) => Ok(Texture::Solid(color(c)?)),
        ("hgradient" | "vgradient" | "dgradient", [a, b]) => Ok(Texture::Gradient(
            kind.as_bytes()[0] as char,
            vec![color(a)?, color(b)?],
        )),
        ("igradient", [a, b, t1, c, d, t2]) => Ok(Texture::Interwoven(
            [[color(a)?, color(b)?], [color(c)?, color(d)?]],
            [integer(t1)?, integer(t2)?],
        )),
        ("thgradient" | "tvgradient" | "tdgradient", [name, opacity, a, b]) => {
            Ok(Texture::Textured(
                kind.as_bytes()[1] as char,
                file(name)?,
                u8::try_from(integer(opacity)?).unwrap_or(128),
                [color(a)?, color(b)?],
            ))
        }
        ("mhgradient" | "mvgradient" | "mdgradient", [_, stops @ ..]) if !stops.is_empty() => {
            Ok(Texture::Gradient(
                kind.as_bytes()[1] as char,
                stops.iter().map(color).collect::<Result<_, _>>()?,
            ))
        }
        (_, [name, bg]) => {
            let mode = match kind.as_str() {
                "tpixmap" => Mode::Tile,
                "cpixmap" => Mode::Center,
                "spixmap" => Mode::Scale,
                "mpixmap" => Mode::Fit,
                "fpixmap" => Mode::Fill,
                _ => return Err(format!("unsupported texture {kind}")),
            };
            Ok(Texture::Pixmap(mode, file(name)?, color(bg)?))
        }
        _ => Err(format!("unsupported or malformed texture {kind}")),
    }
}

// wrlib/load_xpm_normalized.c accepts one- and two-byte symbols, RGB
// values with eight or sixteen bits per component, and None transparency.
fn normalized_xpm(source: &str) -> Option<image::DynamicImage> {
    let mut lines = source
        .strip_prefix("/* XPM */")?
        .lines()
        .filter_map(|line| line.strip_prefix('"')?.split_once('"').map(|p| p.0));
    let mut header = lines
        .next()?
        .split_ascii_whitespace()
        .map(|s| s.parse::<usize>().ok());
    let (w, h, count, cpp) = (
        header.next()??,
        header.next()??,
        header.next()??,
        header.next()??,
    );
    if !(1..=2).contains(&cpp)
        || !(1..=65536).contains(&count)
        || !(1..=20000).contains(&w)
        || !(1..=20000).contains(&h)
        || w * h > 64 * 1024 * 1024
        || w * h * cpp > source.len()
    {
        return None;
    }
    let mut colors = HashMap::new();
    let mut alpha = false;
    let mut first = [0; 4];
    for i in 0..count {
        let row = lines.next()?;
        let symbol = row.as_bytes().get(..cpp)?;
        let s = row.get(cpp..)?.split_ascii_whitespace().last()?;
        let pixel = if s.eq_ignore_ascii_case("None") {
            alpha = true;
            [0; 4]
        } else {
            let hex = s.strip_prefix('#')?;
            if !matches!(hex.len(), 6 | 12) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
            let n = hex.len() / 3;
            [byte(0)?, byte(n)?, byte(n * 2)?, 255]
        };
        if i == 0 {
            first = pixel;
        }
        colors.entry(symbol).or_insert(pixel);
    }
    let mut pixels = Vec::with_capacity(w * h * if alpha { 4 } else { 3 });
    for _ in 0..h {
        for symbol in lines.next()?.as_bytes().get(..w * cpp)?.chunks_exact(cpp) {
            let color = colors.get(symbol).unwrap_or(&first);
            pixels.extend_from_slice(if alpha { color } else { &color[..3] });
        }
    }
    if alpha {
        Some(image::RgbaImage::from_raw(w as u32, h as u32, pixels)?.into())
    } else {
        Some(RgbImage::from_raw(w as u32, h as u32, pixels)?.into())
    }
}

fn decode(path: &Path) -> Result<image::DynamicImage, String> {
    if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("xpm"))
    {
        use std::io::Read;
        let mut source = String::new();
        std::fs::File::open(path)
            .and_then(|f| f.take(132 * 1024 * 1024).read_to_string(&mut source))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        return normalized_xpm(&source).ok_or_else(|| format!("{}: invalid XPM", path.display()));
    }
    let read = || -> image::ImageResult<_> {
        let mut reader = ImageReader::open(path)?.with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(20000);
        limits.max_image_height = Some(20000);
        limits.max_alloc = Some(256 * 1024 * 1024);
        reader.limits(limits);
        reader.decode()
    };
    let image = read().map_err(|err| format!("{}: {err}", path.display()))?;
    let pixels = u64::from(image.width()) * u64::from(image.height());
    if !(1..=64 * 1024 * 1024).contains(&pixels) {
        return Err(format!("{}: invalid or oversized image", path.display()));
    }
    Ok(image)
}

fn load(path: &Path, bg: Color) -> Result<RgbImage, String> {
    let image = decode(path)?;
    if !image.color().has_alpha() {
        return Ok(image.into_rgb8());
    }
    let rgba = image.into_rgba8();
    Ok(RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, _] =
            alpha_rs::port::combine([bg[0], bg[1], bg[2], 255], rgba.get_pixel(x, y).0, 255);
        Rgb([r, g, b])
    }))
}

/// Validate before updating defaults. Store an absolute path so the compositor
/// can read the same file even if the command ran in another directory.
pub fn prepare(mut value: Value, defaults: &Value) -> Result<Value, String> {
    if let Texture::Pixmap(_, path, _) | Texture::Textured(_, path, _, _) =
        parse_texture(&value, defaults)?
    {
        decode(&path)?;
        let path = path.canonicalize().map_err(|err| err.to_string())?;
        if let Value::Array(fields) = &mut value {
            fields[1] = Value::String(
                path.to_str()
                    .ok_or("wallpaper path must be UTF-8")?
                    .to_owned(),
            );
        }
    }
    Ok(value)
}

fn packed([r, g, b]: Color) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

// renderMDGradient used a different fixed-point shift for multicolour
// diagonals with a two-pixel dimension. Reproduce its 32-bit wrap.
fn narrow_diagonal(len: usize, from: Color, to: Color) -> Vec<Color> {
    let step: [i32; 3] =
        std::array::from_fn(|i| ((i32::from(to[i]) - i32::from(from[i])) << 24) / len as i32);
    (0..len)
        .map(|x| {
            std::array::from_fn(|i| {
                ((i32::from(from[i]) << 24).wrapping_add(step[i].wrapping_mul(x as i32)) >> 16)
                    as u8
            })
        })
        .collect()
}

/// libwraster renders a diagonal by copying successive slices of a
/// double-width line. The running offset has single precision.
fn gradient_line(width: i32, height: i32, axis: char, colors: &[Color]) -> Vec<Color> {
    let diagonal = axis == 'd' && width > 1 && height > 1;
    let len = if axis == 'v' || (axis == 'd' && width == 1) {
        height
    } else if diagonal {
        2 * width - 1
    } else {
        width
    } as usize;
    let limit = if diagonal && colors.len() > 2 {
        let limit = width.min(height) as usize;
        if limit == 2 {
            return narrow_diagonal(len, colors[0], colors[1]);
        }
        limit
    } else {
        len
    };
    let colors = &colors[..colors.len().min(limit)];
    let segment = len / (colors.len() - 1).max(1);
    let mut line = Vec::with_capacity(len);
    for pair in colors.windows(2) {
        let gradient = Gradient::new(packed(pair[0]), packed(pair[1]), segment as u32);
        line.extend((0..segment).map(|i| gradient.color(i as u32)));
    }
    line.resize(len, colors[colors.len() - 1]);
    line
}

fn draw_gradient(
    canvas: &mut Strip,
    width: i32,
    height: i32,
    axis: char,
    colors: &[Color],
    tile: Option<Tile>,
) {
    let line = gradient_line(width, height, axis, colors);
    let vertical = axis == 'v' || (axis == 'd' && width == 1);
    let diagonal = axis == 'd' && width > 1 && height > 1;
    if tile.is_none() && !diagonal {
        for (i, color) in line.into_iter().enumerate() {
            if vertical {
                canvas.rect(0, i as i32, width, 1, color);
            } else {
                canvas.rect(i as i32, 0, 1, height, color);
            }
        }
        return;
    }
    let mut offset = 0.0f32;
    let step = if diagonal {
        (width - 1) as f32 / (height - 1) as f32
    } else {
        0.0
    };
    for y in 0..height {
        let start = (offset as usize).min(line.len().saturating_sub(width as usize));
        for x in 0..width {
            let c = line[if vertical {
                y as usize
            } else {
                start + x as usize
            }];
            let c = tile
                .as_ref()
                .map_or(c, |t| t.combine(x as u32, y as u32, c));
            canvas.rect(x, y, 1, 1, c);
        }
        offset += step;
    }
}

struct Tile {
    image: image::RgbaImage,
    alpha: bool,
    opacity: u8,
}

impl Tile {
    // RCombineImagesWithOpaqueness has separate RGB and RGBA paths,
    // including the division by 256 even for opaque RGB surfaces.
    fn combine(&self, x: u32, y: u32, [r, g, b]: Color) -> Color {
        let [dr, dg, db, da] = self
            .image
            .get_pixel(x % self.image.width(), y % self.image.height())
            .0;
        if self.alpha {
            let [r, g, b, _] =
                alpha_rs::port::combine([dr, dg, db, da], [r, g, b, 255], self.opacity);
            [r, g, b]
        } else {
            let a = u16::from(self.opacity);
            let mix = |d: u8, s: u8| ((u16::from(d) * (255 - a) + u16::from(s) * a) / 256) as u8;
            [mix(dr, r), mix(dg, g), mix(db, b)]
        }
    }
}

fn draw_interwoven(
    canvas: &mut Strip,
    width: i32,
    height: i32,
    colors: [[Color; 2]; 2],
    thickness: [i32; 2],
) {
    let ramps = colors.map(|[a, b]| Gradient::new(packed(a), packed(b), height as u32));
    let mut index = 0;
    let mut row = 0;
    for y in 0..height {
        // Both ramps progress on every scanline, including the hidden one.
        canvas.rect(0, y, width, 1, ramps[index].color(y as u32));
        row += 1;
        if row == thickness[index] {
            index ^= 1;
            row = 0;
        }
    }
}

fn resize(image: &RgbImage, w: u32, h: u32, smooth: bool) -> RgbImage {
    if smooth {
        return imageops::resize(image, w, h, FilterType::Triangle);
    }
    let mut out = RgbImage::new(w, h);
    scale_rs::port::wr_scale(image.as_raw(), out.as_mut(), image.width(), w, 3);
    out
}

fn draw_pixmap(
    canvas: &mut Strip,
    width: i32,
    height: i32,
    mode: Mode,
    image: RgbImage,
    smooth: bool,
) {
    let (w, h) = (width as u32, height as u32);
    let (iw, ih) = image.dimensions();
    let wider = iw * h > ih * w;
    let image = match mode {
        Mode::Tile => {
            for y in (0..height).step_by(ih as usize) {
                for x in (0..width).step_by(iw as usize) {
                    canvas.blit(&image, x, y);
                }
            }
            return;
        }
        Mode::Center => image,
        Mode::Scale => resize(&image, w, h, smooth),
        Mode::Fit => {
            let (tw, th) = if wider {
                (w, (w * ih / iw).max(1))
            } else {
                ((h * iw / ih).max(1), h)
            };
            resize(&image, tw, th, smooth)
        }
        Mode::Fill => {
            // Crop before resizing so panoramic sources never require a giant intermediate.
            let (cw, ch) = if wider {
                ((ih * w / h).max(1), ih)
            } else {
                (iw, (iw * h / w).max(1))
            };
            let region = imageops::crop_imm(&image, (iw - cw) / 2, (ih - ch) / 2, cw, ch);
            resize(&region.to_image(), w, h, smooth)
        }
    };
    canvas.blit(
        &image,
        (width - image.width() as i32) / 2,
        (height - image.height() as i32) / 2,
    );
}

impl Texture {
    // wmsetbg preserves the aspect ratio of m/f pixmaps; WPrefs and
    // wTextureRenderImage stretch all non-centred, non-tiled pixmaps.
    fn render(self, w: i32, h: i32, workspace_smoothing: Option<bool>) -> Result<Strip, String> {
        let mut canvas = Strip::new(w, h, 0, [0; 3]);
        match self {
            Self::Solid(c) => canvas.rect(0, 0, w, h, c),
            Self::Gradient(axis, colors) => draw_gradient(&mut canvas, w, h, axis, &colors, None),
            Self::Interwoven(colors, thickness) => {
                draw_interwoven(&mut canvas, w, h, colors, thickness)
            }
            Self::Textured(axis, path, opacity, colors) => {
                let image = decode(&path)?;
                let tile = Tile {
                    alpha: image.color().has_alpha(),
                    image: image.into_rgba8(),
                    opacity,
                };
                draw_gradient(&mut canvas, w, h, axis, &colors, Some(tile));
            }
            Self::Pixmap(mode, path, bg) => {
                let mode = match (workspace_smoothing, mode) {
                    (None, Mode::Fit | Mode::Fill) => Mode::Scale,
                    _ => mode,
                };
                let img = if mode == Mode::Center || workspace_smoothing.is_some() {
                    load(&path, bg)?
                } else {
                    decode(&path)?.into_rgb8()
                };
                canvas.rect(0, 0, w, h, bg);
                draw_pixmap(
                    &mut canvas,
                    w,
                    h,
                    mode,
                    img,
                    workspace_smoothing.unwrap_or(false),
                );
            }
        }
        Ok(canvas)
    }
}

// Appearance.c uses custom relief on the resizebar and the four menu
// items of a single-texture menu before applying the outer bevel.
fn preview_border(strip: &mut Strip, w: i32, h: i32, relief: i32) {
    if matches!(relief, -1 | -2) {
        let mut raw = vec![0; (w * h * 4) as usize];
        strip.copy_xrgb(&mut raw);
        let mut shade = |x: i32, y: i32, offset: i16| {
            if !(0..w).contains(&x) || !(0..h).contains(&y) {
                return;
            }
            let i = ((y * w + x) * 4) as usize;
            let [_, r, g, b] = u32::from_ne_bytes(raw[i..i + 4].try_into().unwrap()).to_be_bytes();
            let rgb = [r, g, b].map(|c| (i16::from(c) + offset).clamp(0, 255) as u8);
            raw[i..i + 4].copy_from_slice(&packed(rgb).to_ne_bytes());
            strip.rect(x, y, 1, 1, rgb);
        };
        if relief == -1 {
            for x in 0..w {
                shade(x, 0, -40);
                shade(x, 1, 80);
            }
            for x in [28, w - 30] {
                for y in 2..h {
                    shade(x, y, -40);
                    shade(x + 1, y, 80);
                }
            }
            return;
        }
        for i in 1..4 {
            let y = (h / 4) * i;
            for x in 0..w {
                shade(x, y - 2, -40);
                shade(x, y - 1, -255);
                if x > 0 && x < w - 1 {
                    shade(x, y, 80);
                }
            }
        }
    }
    if relief != 0 {
        strip.texture_bevel(if relief == -2 {
            bevel_rs::port::RBEV_RAISED2
        } else {
            relief
        });
    }
}

struct Cached {
    key: (usize, i32, i32),
    image: Option<MemoryRenderBuffer>,
}

pub struct Background {
    defaults: Value,
    cache: RefCell<Vec<Cached>>,
}

impl Background {
    pub fn load() -> Self {
        Self::from_defaults(domain("WindowMaker"))
    }

    pub fn from_defaults(defaults: Value) -> Self {
        Self {
            defaults,
            cache: RefCell::default(),
        }
    }

    /// WPrefs renders the same gradients and bevels as the compositor.
    pub fn preview(texture: &Value, w: i32, h: i32, relief: i32) -> Option<Strip> {
        Self::preview_with_defaults(texture, w, h, relief, &Value::Empty)
    }

    pub fn preview_with_defaults(
        texture: &Value,
        w: i32,
        h: i32,
        relief: i32,
        defaults: &Value,
    ) -> Option<Strip> {
        if !(1..=20000).contains(&w) || !(1..=20000).contains(&h) || w * h > 64 * 1024 * 1024 {
            return None;
        }
        let mut strip = parse_texture(texture, defaults)
            .ok()?
            .render(w, h, None)
            .ok()?;
        preview_border(&mut strip, w, h, relief);
        Some(strip)
    }

    pub fn icon_tile(&self, size: i32, density: i32, clip: bool) -> Strip {
        let texture = parse_texture(self.defaults.get("IconBack"), &self.defaults);
        // WTEX_PIXMAP is the only type without WREL_BORDER_MASK.
        let flat = matches!(texture, Ok(Texture::Pixmap(..)));
        let mut canvas = texture
            .and_then(|texture| texture.render(size, size, None))
            .unwrap_or_else(|_| Strip::new(size, size, 0, [170; 3]));
        if !flat {
            canvas.texture_bevel(bevel_rs::port::RBEV_RAISED3);
        }
        if clip {
            canvas.clip_edges(size);
        }
        canvas.at_density(density)
    }

    pub fn image(&self, workspace: usize, width: i32, height: i32) -> Option<MemoryRenderBuffer> {
        if !(1..=20000).contains(&width)
            || !(1..=20000).contains(&height)
            || width * height > 64 * 1024 * 1024
        {
            return None;
        }
        let specific = self
            .defaults
            .get("WorkspaceSpecificBack")
            .array()
            .get(workspace)
            .filter(|v| !v.array().is_empty());
        let key = (specific.map_or(usize::MAX, |_| workspace), width, height);
        let mut cache = self.cache.borrow_mut();
        if let Some(last) = cache.iter().find(|v| v.key == key) {
            return last.image.clone();
        }
        // Retain one copy per active resolution, bounded during nested resizes.
        cache.retain(|v| v.key.0 == key.0);
        if cache.len() >= 8
            || cache
                .iter()
                .map(|v| i64::from(v.key.1) * i64::from(v.key.2))
                .sum::<i64>()
                + i64::from(width * height)
                > 64 * 1024 * 1024
        {
            cache.clear();
        }
        let mut image = None;
        for (value, is_default) in specific
            .into_iter()
            .map(|v| (v, false))
            .chain([(self.defaults.get("WorkspaceBack"), true)])
        {
            let result = parse_texture(value, &self.defaults).and_then(|texture| {
                if is_default && matches!(texture, Texture::Solid(_)) {
                    return Ok(None);
                }
                let smooth = self
                    .defaults
                    .get("SmoothWorkspaceBack")
                    .string()
                    .is_some_and(|s| {
                        matches!(s.to_ascii_lowercase().as_str(), "yes" | "true" | "1")
                    });
                Ok(Some(texture.render(width, height, Some(smooth))?.buffer()))
            });
            match result {
                Ok(buffer) => {
                    image = buffer;
                    break;
                }
                Err(e) => eprintln!("Window Maker background: {e}"),
            }
        }
        cache.push(Cached {
            key,
            image: image.clone(),
        });
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(strip: &Strip, count: usize) -> Vec<u32> {
        let mut raw = vec![0; count * 4];
        strip.copy_xrgb(&mut raw);
        raw.chunks_exact(4)
            .map(|px| u32::from_ne_bytes(px.try_into().unwrap()) & 0xffffff)
            .collect()
    }

    #[test]
    fn workspace_override_falls_back_to_the_renderer_clear() {
        let defaults = crate::plist::parse(
            "{ WorkspaceBack=(solid,blue); WorkspaceSpecificBack=((),(solid,red),(bad)); }",
        )
        .unwrap();
        let bg = Background {
            defaults,
            cache: RefCell::default(),
        };
        assert!(bg.image(0, 16, 16).is_none());
        assert!(bg.image(1, 16, 16).is_some());
        assert!(bg.image(1, 32, 16).is_some());
        assert!(bg.image(2, 16, 16).is_none());
        assert!(bg.image(1, 0, 16).is_none());
        assert!(bg.image(3, 16, 16).is_none());
    }

    #[test]
    fn gradient_direction_and_fixed_point_stepping() {
        let mut strip = Strip::new(2, 2, 0, [0; 3]);
        for (axis, expected) in [
            ('h', [0, 0x7f0000, 0, 0x7f0000]),
            ('v', [0, 0, 0x7f0000, 0x7f0000]),
            ('d', [0, 0x550000, 0x550000, 0xaa0000]),
        ] {
            draw_gradient(&mut strip, 2, 2, axis, &[[0; 3], [255, 0, 0]], None);
            assert_eq!(pixels(&strip, 4), expected);
        }
        assert_eq!(parse_color("rgb:f/00/ffff"), Some([255, 0, 255]));
        assert_eq!(parse_color("#☀"), None);
    }

    #[test]
    fn multicolor_and_interwoven_match_wraster() {
        let render = |spec, w, h| {
            let value = crate::plist::parse(spec).unwrap();
            pixels(
                &Background::preview(&value, w, h, 0).unwrap(),
                (w * h) as usize,
            )
        };
        assert_eq!(
            render("(igradient,red,green,2,blue,white,1)", 1, 6),
            [0xff0000, 0xd42a00, 0x5555ff, 0x7f7f00, 0x55aa00, 0xd4d4ff]
        );
        assert_eq!(
            render("(mdgradient,black,red,green,blue,white)", 2, 2),
            [0, 0x55aa00, 0x55aa00, 0xaa5500]
        );
        assert_eq!(render("(mhgradient,black,red)", 2, 1), [0xff0000; 2]);
        assert_eq!(render("(hgradient,red,green)", 1, 3), [0xff0000; 3]);
    }

    #[test]
    fn textured_gradient_applies_wraster_opacity() {
        let image = image::RgbaImage::from_fn(3, 2, |x, y| {
            let c = |i| ((3 * (y * 3 + x) + i) * 37 + 27) as u8;
            image::Rgba([c(0u32), c(1), c(2), 255])
        });
        let tile = Tile {
            image,
            opacity: 102,
            alpha: false,
        };
        let mut strip = Strip::new(3, 2, 0, [0; 3]);
        draw_gradient(
            &mut strip,
            3,
            2,
            'h',
            &[[255, 0, 0], [0, 255, 0]],
            Some(tile),
        );
        assert_eq!(
            pixels(&strip, 6),
            [0x75263c, 0x968a7e, 0xb65528, 0xa3546a, 0xc4b813, 0x4b8356]
        );
    }

    #[test]
    fn xpm_symbols_and_original_named_colors() {
        let source = "/* XPM */\n\"2 1 2 2\",\n\"   c #1234abcdff00\",\n\"XX c None\",\n\"  XX\"";
        let image = normalized_xpm(source).unwrap().into_rgba8();
        assert_eq!(image.as_raw(), &[0x12, 0xab, 0xff, 255, 0, 0, 0, 0]);
        assert!(normalized_xpm("/* XPM */\n\"-1 1 1 1\"").is_none());
        assert_eq!(parse_color("MediumOrchid4"), Some([122, 55, 139]));
        assert_eq!(parse_color("Dodger Blue4"), Some([16, 78, 139]));
        assert_eq!(parse_color("gray50"), Some([127; 3]));
        assert_eq!(parse_color("orange"), Some([255, 165, 0]));
    }

    #[test]
    fn resizebar_and_single_texture_bevels() {
        let tex = crate::plist::parse("(solid,gray50)").unwrap();
        let bar = pixels(&Background::preview(&tex, 190, 9, -1).unwrap(), 190 * 9);
        assert_eq!(bar[0], 0x575757);
        assert_eq!(bar[190], 0xcfcfcf);
        assert_eq!(&bar[408..411], &[0x575757, 0xcfcfcf, 0x7f7f7f]);
        let menu = pixels(&Background::preview(&tex, 90, 80, -2).unwrap(), 90 * 80);
        assert_eq!(menu[19 * 90 + 3], 0);
        assert_eq!(menu[20 * 90 + 3], 0xcfcfcf);
    }

    #[test]
    fn picture_geometry_distinguishes_tile_center_scale_fit_and_fill() {
        let mut img = RgbImage::new(2, 1);
        img.put_pixel(0, 0, Rgb([255, 0, 0]));
        img.put_pixel(1, 0, Rgb([0, 0, 255]));
        let r = 0xff0000;
        let b = 0xff;
        let draw = |mode| {
            let mut strip = Strip::new(4, 4, 0, [0; 3]);
            draw_pixmap(&mut strip, 4, 4, mode, img.clone(), false);
            pixels(&strip, 16)
        };
        assert_eq!(draw(Mode::Tile), [r, b, r, b].repeat(4));
        assert_eq!(draw(Mode::Scale), [r, r, b, b].repeat(4));
        assert_eq!(
            draw(Mode::Fit),
            [0, 0, 0, 0, r, r, b, b, r, r, b, b, 0, 0, 0, 0]
        );
        assert_eq!(
            draw(Mode::Center),
            [0, 0, 0, 0, 0, r, b, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert!(draw(Mode::Fill).iter().all(|&v| v != 0));
    }
}
