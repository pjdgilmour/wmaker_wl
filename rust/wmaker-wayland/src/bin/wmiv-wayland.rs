// SPDX-License-Identifier: GPL-2.0-or-later
//! Native Wayland counterpart of util/wmiv.c, by the Window Maker team and David Maciejak.
use image::{imageops, DynamicImage, ImageDecoder, ImageReader, Limits, Rgb, RgbImage};
use std::{
    cell::Cell,
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, Instant},
};
use wmaker_wayland::{
    client::{run, Application, Event, Keysym},
    widgets::Strip,
};

const HELP: &str = "Usage: wmiv-wayland [OPTIONS] [FILE | DIRECTORY]...
  -h, --help            print this help
  -i, --ignore-unknown  skip unreadable or unsupported images
  -v, --version         print version

Without arguments, browse the current directory.
Supported formats include PNG, JPEG, TIFF, BMP and PNM.

Left / Right or click either half of the image    Previous / next image
Up / Down                                         First / last image
+ / - or mouse wheel                             Zoom in / out
Escape                                            Actual size or leave fullscreen
0                                                 Fit image to window
L / R                                             Rotate left / right
H / V                                             Flip horizontally / vertically
B / Backspace                                     Blur / reload original file
F or F11                                          Toggle fullscreen
D or F5                                           Start slideshow (5 seconds per image)
Q                                                 Quit";

fn collect_files(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_file() {
            files.push(path);
            continue;
        }
        match fs::read_dir(&path) {
            Ok(entries) => {
                let start = files.len();
                for entry in entries {
                    match entry {
                        Ok(entry) if entry.path().is_file() => files.push(entry.path()),
                        Ok(_) => (),
                        Err(e) => eprintln!("wmiv-wayland: {}: {e}", path.display()),
                    }
                }
                files[start..].sort();
            }
            Err(e) => eprintln!("wmiv-wayland: {}: {e}", path.display()),
        }
    }
    files
}

fn load(path: &Path) -> image::ImageResult<RgbImage> {
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = Limits::default();
    // Match the raster library's per-axis limit.
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "empty image").into());
    }
    // As in ImageReader::decode, budget for the output as well as the decoder.
    // The viewer also needs an RGB canvas for greyscale and transparent files.
    limits.reserve(decoder.total_bytes().max(u64::from(w) * u64::from(h) * 4))?;
    decoder.set_limits(limits)?;
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder)?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Ok(flatten(image))
}

fn flatten(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.into_rgb8();
    }
    let rgba = image.into_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let grey = if (x / 8 + y / 8) % 2 == 0 { 169 } else { 211 };
        let [r, g, b, _] =
            alpha_rs::port::combine([grey, grey, grey, 255], rgba.get_pixel(x, y).0, 255);
        Rgb([r, g, b])
    })
}

fn fit((w, h): (u32, u32), (sw, sh): (u32, u32)) -> f64 {
    (sw as f64 / w as f64).min(sh as f64 / h as f64).min(1.0)
}

// Clip before enlargement so zooming a large photo never allocates the whole
// enlarged image. The source pixels remain intact through zoom and rotation.
fn visible_image(src: &RgbImage, (w, h): (u32, u32), scale: f64) -> RgbImage {
    let visible = |length: u32, available: u32| {
        let scaled = (length as f64 * scale).round().max(1.0) as u32;
        let source = ((available as f64 / scale).ceil() as u32).clamp(1, length);
        ((length - source) / 2, source, scaled.min(available))
    };
    let (x, cw, dw) = visible(src.width(), w);
    let (y, ch, dh) = visible(src.height(), h);
    let crop = imageops::crop_imm(src, x, y, cw, ch);
    if (cw, ch) == (dw, dh) {
        crop.to_image()
    } else if scale < 1.0 {
        imageops::thumbnail(&*crop, dw, dh)
    } else {
        let mut dst = RgbImage::new(dw, dh);
        if scale_rs::port::wr_scale(crop.to_image().as_raw(), dst.as_mut(), cw, dw, 3) == 1 {
            dst
        } else {
            imageops::resize(&*crop, dw, dh, imageops::FilterType::Nearest)
        }
    }
}

struct Viewer {
    files: Vec<PathBuf>,
    index: usize,
    image: Option<RgbImage>,
    skip: bool,
    viewport: Cell<(u32, u32)>,
    // Click coordinates are logical even when the photo buffer uses 2x pixels.
    midpoint: Cell<i32>,
    zoom: Option<f64>,
    fullscreen: bool,
    advance_at: Option<Instant>,
}

impl Viewer {
    fn new(files: Vec<PathBuf>, skip: bool) -> Result<Self, &'static str> {
        let mut viewer = Self {
            files,
            index: 0,
            image: None,
            skip,
            viewport: Cell::new((1024, 640)),
            midpoint: Cell::new(512),
            zoom: None,
            fullscreen: false,
            advance_at: None,
        };
        if !viewer.select(0, true) {
            return Err("no images to display");
        }
        Ok(viewer)
    }

    fn adjacent(&self, index: usize, forward: bool) -> usize {
        let count = self.files.len();
        if forward {
            (index + 1) % count
        } else {
            (index + count - 1) % count
        }
    }

    fn select(&mut self, mut index: usize, forward: bool) -> bool {
        self.zoom = None;
        self.image = None;
        // Bound the search even when every file has disappeared or failed decoding.
        for _ in 0..self.files.len() {
            let path = &self.files[index];
            match load(path) {
                Ok(image) => self.image = Some(image),
                Err(_) if self.skip => {
                    index = self.adjacent(index, forward);
                    continue;
                }
                Err(e) => eprintln!("wmiv-wayland: {}: {e}", path.display()),
            }
            self.index = index;
            return true;
        }
        false
    }

    fn step(&mut self, forward: bool) {
        if !self.select(self.adjacent(self.index, forward), forward) {
            self.advance_at = None;
        }
    }

    fn zoom_by(&mut self, delta: f64) {
        if let Some(src) = &self.image {
            let scale = self
                .zoom
                .unwrap_or_else(|| fit(src.dimensions(), self.viewport.get()));
            self.zoom = Some((scale + delta).clamp(0.01, 32.0));
        }
    }

    fn rotate(&mut self, clockwise: bool) {
        self.transform(if clockwise { 90 } else { 270 })
    }

    fn transform(&mut self, mode: u32) {
        if let Some(src) = &self.image {
            let (w, h) = src.dimensions();
            let mut dst = if matches!(mode, 90 | 270) {
                RgbImage::new(h, w)
            } else {
                RgbImage::new(w, h)
            };
            if transform_rs::port::wr_transform(src.as_raw(), dst.as_mut(), w, 3, mode) == 1 {
                self.image = Some(dst);
            }
        }
    }

    fn advance(&mut self, now: Instant) -> bool {
        if self.advance_at.is_some_and(|deadline| now >= deadline) {
            self.advance_at = Some(now + Duration::from_secs(5));
            self.step(true);
            return true;
        }
        false
    }
}

impl Application for Viewer {
    fn title(&self) -> String {
        let filename = self.files[self.index].to_string_lossy();
        let name: String = filename.chars().take(512).collect();
        if self.skip {
            format!("wmiv - {name}")
        } else {
            format!("wmiv - {}/{} - {name}", self.index + 1, self.files.len())
        }
    }

    fn fullscreen(&self) -> bool {
        self.fullscreen
    }

    fn tick(&mut self) -> bool {
        self.advance(Instant::now())
    }

    fn draw(&self, w: i32, h: i32, density: i32) -> Strip {
        self.midpoint.set(w / 2);
        let (w, h) = (w * density, h * density);
        self.viewport.set((w as u32, h as u32));
        let mut canvas = Strip::new(w, h, 0, [0; 3]);
        if let Some(src) = &self.image {
            let scale = self
                .zoom
                .unwrap_or_else(|| fit(src.dimensions(), self.viewport.get()));
            let visible = visible_image(src, self.viewport.get(), scale);
            canvas.blit(
                &visible,
                (w - visible.width() as i32) / 2,
                (h - visible.height() as i32) / 2,
            );
        } else {
            let radius = (w.min(h) * 3 / 10).min(100);
            for i in -radius..=radius {
                for dx in [-i, i] {
                    canvas.rect(w / 2 + dx - 2, h / 2 + i - 2, 5, 5, [255, 0, 0]);
                }
            }
        }
        canvas
    }

    fn handle(&mut self, event: Event) -> bool {
        if matches!(event, Event::Key(k) if k != Keysym::Right) {
            self.advance_at = None;
        }
        match event {
            Event::Close | Event::Key(Keysym::q | Keysym::Q) => return false,
            Event::Key(Keysym::Left) | Event::Click { button: 0x113, .. } => self.step(false),
            Event::Key(Keysym::Right) | Event::Click { button: 0x114, .. } => self.step(true),
            Event::Click {
                x, button: 0x110, ..
            } => self.step(x > self.midpoint.get()),
            Event::Key(Keysym::Up) => {
                self.select(0, true);
            }
            Event::Key(Keysym::Down) => {
                self.select(self.files.len() - 1, false);
            }
            Event::Key(Keysym::plus | Keysym::equal | Keysym::KP_Add) => self.zoom_by(0.2),
            Event::Key(Keysym::minus | Keysym::KP_Subtract) => self.zoom_by(-0.2),
            Event::Scroll(amount) if amount != 0.0 => self.zoom_by(-0.2 * amount.signum()),
            Event::Key(Keysym::Escape) if self.fullscreen => {
                self.fullscreen = false;
                self.zoom = None;
            }
            Event::Key(Keysym::Escape) => self.zoom = Some(1.0),
            Event::Key(Keysym::_0) => self.zoom = None,
            Event::Key(Keysym::F11 | Keysym::f | Keysym::F) => {
                self.fullscreen = !self.fullscreen;
                self.zoom = None;
            }
            Event::Key(Keysym::b | Keysym::B) => {
                if let Some(image) = &mut self.image {
                    let width = image.width();
                    let mut previous = vec![0; width as usize * 3];
                    blur_rs::port::wr_blur(image.as_mut(), &mut previous, width, 3);
                }
            }
            Event::Key(Keysym::BackSpace) => {
                self.select(self.index, true);
            }
            Event::Key(Keysym::h | Keysym::H) => self.transform(1),
            Event::Key(Keysym::v | Keysym::V) => self.transform(2),
            Event::Key(Keysym::l | Keysym::L) => self.rotate(false),
            Event::Key(Keysym::r | Keysym::R) => self.rotate(true),
            Event::Key(Keysym::d | Keysym::D | Keysym::F5) => {
                self.advance_at = Some(Instant::now() + Duration::from_secs(5));
            }
            _ => (),
        }
        true
    }
}

fn start(args: impl IntoIterator<Item = OsString>) -> Result<(), Box<dyn std::error::Error>> {
    let mut skip = false;
    let mut options = true;
    let mut paths = Vec::new();
    for arg in args {
        match arg.to_str().filter(|_| options) {
            Some("-h" | "--help") => {
                println!("{HELP}");
                return Ok(());
            }
            Some("-v" | "--version") => {
                println!(
                    "wmiv-wayland version {}",
                    option_env!("WMAKER_VERSION").unwrap_or("0.96.0")
                );
                return Ok(());
            }
            Some("-i" | "--ignore-unknown") => skip = true,
            Some("--") => options = false,
            Some(s) if s.starts_with('-') => return Err(format!("unknown option {s}").into()),
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    if paths.is_empty() {
        paths.push(PathBuf::from("."));
    }
    let viewer = Viewer::new(collect_files(paths), skip)?;
    let (w, h) = viewer
        .image
        .as_ref()
        .map_or((320, 200), RgbImage::dimensions);
    let scale = fit((w, h), viewer.viewport.get());
    let size = (
        ((w as f64 * scale).round() as i32).max(160),
        ((h as f64 * scale).round() as i32).max(100),
    );
    run(viewer, "wmiv-wayland", size, false)
}

fn main() -> ExitCode {
    match start(env::args_os().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("wmiv-wayland: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_version_and_bad_options_do_not_need_a_display() {
        for flag in ["--help", "-h", "--version", "-v"] {
            assert!(start([OsString::from(flag)]).is_ok());
        }
        assert!(start([OsString::from("--unsupported-option")]).is_err());
    }

    #[test]
    fn alpha_uses_eight_pixel_checkerboard() {
        let mut rgba = image::RgbaImage::new(9, 9);
        rgba.put_pixel(1, 0, image::Rgba([255, 0, 120, 255]));
        let rgb = flatten(DynamicImage::ImageRgba8(rgba));
        assert_eq!(rgb.get_pixel(0, 0).0, [169; 3]);
        assert_eq!(rgb.get_pixel(8, 0).0, [211; 3]);
        assert_eq!(rgb.get_pixel(8, 8).0, [169; 3]);
        assert_eq!(rgb.get_pixel(1, 0).0, [255, 0, 120]);
    }

    #[test]
    fn fit_preserves_aspect_ratio_and_zoom_clips_the_center() {
        let src = RgbImage::from_fn(64, 32, |x, y| Rgb([x as u8, y as u8, 0]));
        let fit_scale = fit(src.dimensions(), (32, 32));
        assert_eq!(
            visible_image(&src, (32, 32), fit_scale).dimensions(),
            (32, 16)
        );
        let clipped = visible_image(&src, (32, 16), 2.0);
        assert_eq!(clipped.dimensions(), (32, 16));
        assert_eq!(clipped.get_pixel(0, 0).0, [24, 12, 0]);
        assert_eq!(clipped.get_pixel(31, 15).0, [39, 19, 0]);
        assert_eq!(visible_image(&src, (32, 32), 0.01).dimensions(), (1, 1));
    }

    #[test]
    fn blur_and_reload_preserve_file_and_reset_pixels() {
        let file = std::env::temp_dir().join(format!("wmiv-blur-{}.ppm", std::process::id()));
        let mut source = RgbImage::new(3, 3);
        source.put_pixel(1, 0, Rgb([255, 0, 0]));
        source.save(&file).unwrap();
        let mut viewer = Viewer::new(vec![file.clone()], false).unwrap();
        viewer.handle(Event::Key(Keysym::b));
        let red = viewer.image.as_ref().unwrap().get_pixel(1, 0).0[0];
        assert!((1..255).contains(&red));
        viewer.handle(Event::Key(Keysym::BackSpace));
        assert_eq!(viewer.image.as_ref(), Some(&source));
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn browse_skip_errors_rotate_and_advance_with_a_deadline() {
        let dir = std::env::temp_dir().join(format!("wmiv-wayland-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let first = dir.join("a");
        let bad = dir.join("b");
        let last = dir.join("c");
        fs::write(&last, b"P6\n1 1\n255\nxyz").unwrap();
        fs::write(&first, b"P6\n2 1\n255\nabcdef").unwrap();
        fs::write(&bad, b"unsupported").unwrap();
        let files = collect_files(vec![dir.clone()]);
        assert_eq!(files, [first.clone(), bad.clone(), last.clone()]);
        assert!(Viewer::new(vec![bad.clone()], true).is_err());
        let mut viewer = Viewer::new(files, true).unwrap();
        viewer.handle(Event::Key(Keysym::h));
        assert_eq!(viewer.image.as_ref().unwrap().as_raw(), b"defabc");
        viewer.handle(Event::Key(Keysym::r));
        assert_eq!(viewer.image.as_ref().unwrap().dimensions(), (1, 2));
        viewer.handle(Event::Key(Keysym::v));
        assert_eq!(viewer.image.as_ref().unwrap().as_raw(), b"abcdef");
        viewer.handle(Event::Key(Keysym::Right));
        assert_eq!(viewer.index, 2);
        viewer.handle(Event::Key(Keysym::F5));
        let next = viewer.advance_at.unwrap();
        assert!(!viewer.advance(next - Duration::from_secs(1)));
        assert!(viewer.advance(next));
        assert_eq!(viewer.index, 0);
        viewer.handle(Event::Key(Keysym::Left));
        assert_eq!(viewer.index, 2);
        assert!(viewer.advance_at.is_none());
        viewer.handle(Event::Key(Keysym::f));
        assert!(viewer.fullscreen());
        viewer.handle(Event::Key(Keysym::Escape));
        assert!(!viewer.fullscreen());
        viewer.handle(Event::Key(Keysym::Escape));
        assert_eq!(viewer.zoom, Some(1.0));
        assert!(!viewer.handle(Event::Close));
        for path in [first, bad, last] {
            fs::remove_file(path).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }
}
