use std::{env, path::PathBuf, process::Command};

pub struct Preferences {
    pub frame: crate::frame::Theme,
    pub background: [f32; 4],
    pub center_windows: bool,
}

impl Preferences {
    pub fn load() -> Self {
        // wdread applies the same GNUstep paths and plist parser as the X11 session.
        let reader = env::current_exe()
            .ok()
            .map(|p| p.with_file_name("wdread"))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| PathBuf::from("wdread"));
        let read = |key| {
            let result = Command::new(&reader)
                .args(["WindowMaker", key])
                .output()
                .ok()?;
            result
                .status
                .success()
                .then(|| String::from_utf8(result.stdout).ok())?
        };
        let frame_color = |key, fallback| {
            read(key)
                .as_deref()
                .and_then(solid_background)
                .map(to_rgb)
                .unwrap_or(fallback)
        };
        let label_color = |key, fallback| {
            read(key)
                .as_deref()
                .and_then(parse_color)
                .map(to_rgb)
                .unwrap_or(fallback)
        };
        let font_pattern =
            read("WindowTitleFont").unwrap_or_else(|| "Sans:bold:pixelsize=12".into());
        Self {
            frame: crate::frame::Theme {
                active: frame_color("FTitleBack", [0; 3]),
                inactive: frame_color("UTitleBack", [170; 3]),
                active_text: label_color("FTitleColor", [255; 3]),
                inactive_text: label_color("UTitleColor", [0; 3]),
                grip: frame_color("ResizebarBack", [170; 3]),
                font: crate::frame::load_font(font_pattern.trim().trim_matches('"')),
            },
            background: read("WorkspaceBack")
                .as_deref()
                .and_then(solid_background)
                .unwrap_or([80.0 / 255.0, 80.0 / 255.0, 117.0 / 255.0, 1.0]),
            center_windows: read("WindowPlacement")
                .is_some_and(|s| s.trim().trim_matches('"').eq_ignore_ascii_case("center")),
        }
    }
}

fn component(text: &str) -> Option<f32> {
    if !(1..=4).contains(&text.len()) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u16::from_str_radix(text, 16).ok()?;
    Some(f32::from(value) / ((1u32 << (4 * text.len())) - 1) as f32)
}

fn solid_background(description: &str) -> Option<[f32; 4]> {
    let (texture, value) = description
        .trim()
        .strip_prefix('(')?
        .strip_suffix(')')?
        .split_once(',')?;
    if !texture.trim().eq_ignore_ascii_case("solid") {
        return None;
    }
    parse_color(value)
}

fn to_rgb(value: [f32; 4]) -> [u8; 3] {
    [value[0], value[1], value[2]].map(|v| (v * 255.0).round() as u8)
}

fn parse_color(value: &str) -> Option<[f32; 4]> {
    let value = value.trim().trim_matches('"');
    if value.eq_ignore_ascii_case("black") {
        return Some([0., 0., 0., 1.]);
    }
    if value.eq_ignore_ascii_case("white") {
        return Some([1.; 4]);
    }
    let (r, g, b) = if let Some(hex) = value.strip_prefix('#') {
        if !hex.is_ascii() || hex.len() % 3 != 0 {
            return None;
        }
        let width = hex.len() / 3;
        (&hex[..width], &hex[width..2 * width], &hex[2 * width..])
    } else {
        let mut parts = value.strip_prefix("rgb:")?.split('/');
        let rgb = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        rgb
    };
    Some([component(r)?, component(g)?, component(b)?, 1.0])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_solid_plist() {
        assert_eq!(
            solid_background("(solid, \"rgb:f/00/ffff\")"),
            Some([1.0, 0.0, 1.0, 1.0])
        );
        assert_eq!(
            solid_background("(solid, \"#0f0\")"),
            Some([0.0, 1.0, 0.0, 1.0])
        );
        assert!(solid_background("(gradient, \"#000\", \"#fff\")").is_none());
        assert!(solid_background("(solid, \"#☀\")").is_none());
    }
}
