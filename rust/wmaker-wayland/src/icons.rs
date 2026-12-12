//! WMWindowAttributes on Wayland. Only the configuration supplies filenames.
//! Never use a client-supplied app_id as a filesystem path.
use crate::{background::expand, plist::Value, widgets::Strip};
use std::{fs, io::Read, path::PathBuf};

pub struct Icons {
    attributes: Value,
    dirs: Vec<PathBuf>,
}

impl Icons {
    pub fn new(attributes: Value, wm: &Value) -> Self {
        Self {
            attributes,
            dirs: wm
                .get("IconPath")
                .array()
                .iter()
                .filter_map(Value::string)
                .map(expand)
                .collect(),
        }
    }

    fn attribute(&self, id: &str, key: &str, wildcard: bool) -> Option<&str> {
        let Value::Dict(dict) = &self.attributes else {
            return None;
        };
        let lookup = |name: &str| dict.get(name)?.get(key).string();
        lookup(id)
            .or_else(|| {
                id.rsplit_once('.')
                    .and_then(|(instance, class)| lookup(instance).or_else(|| lookup(class)))
            })
            .or_else(|| if wildcard { lookup("*") } else { None })
    }

    fn name(&self, id: &str, wildcard: bool) -> Option<&str> {
        self.attribute(id, "Icon", wildcard)
    }

    pub fn flag(&self, id: &str, key: &str) -> bool {
        self.attribute(id, key, true)
            .is_some_and(|s| matches!(s.to_ascii_lowercase().as_str(), "yes" | "true" | "1"))
    }

    pub fn workspace(&self, id: &str, names: &[String]) -> Option<usize> {
        let value = self.attribute(id, "StartWorkspace", true)?;
        match value.parse::<usize>() {
            Ok(n) => n.checked_sub(1).filter(|&i| i < names.len()),
            Err(_) => names.iter().position(|s| s == value),
        }
    }

    pub fn draw(&self, id: &str, wildcard: bool, dst: &mut Strip, rect: (i32, i32, i32)) -> bool {
        let Some(name) = self.name(id, wildcard) else {
            return false;
        };
        let file = expand(name);
        let path = if file.is_absolute() {
            file
        } else {
            let Some(path) = self
                .dirs
                .iter()
                .map(|d| d.join(&file))
                .find(|p| p.is_file())
            else {
                return false;
            };
            path
        };
        if !path.is_file() {
            return false;
        }
        let (x, y, side) = rect;
        if side < 1 {
            return false;
        }
        if path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("xpm"))
        {
            let mut text = String::new();
            return fs::File::open(path)
                .and_then(|f| f.take(4 * 1024 * 1024).read_to_string(&mut text))
                .is_ok()
                && dst.xpm(&text, x, y, (side, side)).is_some();
        }
        let Ok(mut reader) = image::ImageReader::open(path) else {
            return false;
        };
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let Ok(img) = reader.decode() else {
            return false;
        };
        if img.width() == 0 || img.height() == 0 {
            return false;
        }
        let d = dst.density();
        let (x, y, side) = (x * d, y * d, side * d);
        let image = img.thumbnail(side as u32, side as u32).to_rgba8();
        let dx = x + (side - image.width() as i32) / 2;
        let dy = y + (side - image.height() as i32) / 2;
        dst.blend(&image, dx, dy);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_numbers_are_one_based_and_names_are_exact() {
        let attributes=crate::plist::parse(r#"{ a={StartWorkspace=2;}; b={StartWorkspace=Main;}; c={StartWorkspace=0;}; "*"={StartMiniaturized=YES;}; }"#).unwrap();
        let rules = Icons::new(attributes, &Value::Empty);
        let names = ["Main".into(), "Other".into()];
        assert_eq!(rules.workspace("a", &names), Some(1));
        assert_eq!(rules.workspace("b", &names), Some(0));
        assert_eq!(rules.workspace("c", &names), None);
        assert_eq!(rules.workspace("A", &names), None);
        assert!(rules.flag("b", "StartMiniaturized"));
    }
    #[test]
    fn match_full_app_id_before_class_and_default() {
        let attributes = crate::plist::parse(
            r#"{ "a.b"={Icon=exact;}; b={Icon=class;}; "*"={Icon=default;}; }"#,
        )
        .unwrap();
        let icons = Icons::new(attributes, &Value::Empty);
        assert_eq!(icons.name("a.b", true), Some("exact"));
        assert_eq!(icons.name("other.b", true), Some("class"));
        assert_eq!(icons.name("other", true), Some("default"));
        assert_eq!(icons.name("Logo.WMClip", false), None);
    }
}
