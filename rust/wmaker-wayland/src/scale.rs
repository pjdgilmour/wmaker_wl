//! The WindowMaker domain stores a percentage, independent of the host DPI.
use crate::plist::Value;

pub const KEY: &str = "WaylandScale";
pub const CHOICES: &[&str] = &["100", "125", "150", "200"];

pub fn percent(value: &Value) -> &'static str {
    let text = value.string().unwrap_or_default().trim();
    let text = text.strip_suffix('%').unwrap_or(text);
    CHOICES
        .iter()
        .copied()
        .find(|&s| s == text)
        .unwrap_or(CHOICES[0])
}

pub fn factor(value: &Value) -> f64 {
    f64::from(percent(value).parse::<u16>().unwrap_or(100)) / 100.
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_only_the_four_desktop_scales() {
        for (v, s) in [
            ("100", 1.),
            ("125", 1.25),
            ("150%", 1.5),
            ("200", 2.),
            ("0", 1.),
            ("NaN", 1.),
            ("175", 1.),
            ("125%%", 1.),
        ] {
            assert_eq!(factor(&Value::String(v.into())), s);
        }
        assert_eq!(factor(&Value::default()), 1.);
    }
}
