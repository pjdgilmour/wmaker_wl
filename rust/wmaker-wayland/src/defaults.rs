//! Personal Window Maker domains shared by the preferences UI and defaults tools.
use crate::plist::{parse_exact, user_root, Dictionary, Value};
use std::{
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

const MAX_DOMAIN: u64 = 16 * 1024 * 1024;

pub fn domain_path(domain: &str) -> io::Result<PathBuf> {
    if domain.is_empty() || domain.contains('/') || matches!(domain, "." | "..") {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "invalid defaults domain name",
        ));
    }
    let root =
        user_root().ok_or_else(|| io::Error::new(ErrorKind::NotFound, "no user directory"))?;
    Ok(root.join("Defaults").join(domain))
}

pub fn read(domain: &str) -> io::Result<Value> {
    read_file(&domain_path(domain)?)
}

pub fn read_file(path: &Path) -> io::Result<Value> {
    if !path.metadata()?.is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "expected a regular file",
        ));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_DOMAIN + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_DOMAIN {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "defaults domain exceeds 16 MiB",
        ));
    }
    parse_exact(&bytes)
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "invalid property list"))
}

/// Update a group of case-insensitive preferences, preserving existing key spelling.
pub fn update(domain: &str, changes: &[(String, Value)]) -> io::Result<()> {
    save(domain, changes, false)
}

/// wdwrite treats differently capitalized keys as distinct.
pub fn write_key(domain: &str, key: String, value: Value) -> io::Result<()> {
    save(domain, &[(key, value)], true)
}

fn save(domain: &str, changes: &[(String, Value)], exact: bool) -> io::Result<()> {
    let path = domain_path(domain)?;
    save_file(&path, changes, exact)
}

fn save_file(path: &Path, changes: &[(String, Value)], exact: bool) -> io::Result<()> {
    edit(path, true, |fields| {
        for (key, value) in changes {
            let name = if exact {
                key
            } else {
                fields.spelling(key).unwrap_or(key)
            };
            fields.insert(name.to_owned(), value.clone());
        }
    })
}

/// Edit or create a dictionary under the same lock used by wdwrite.
pub fn edit_domain(domain: &str, change: impl FnOnce(&mut Dictionary)) -> io::Result<()> {
    edit(&domain_path(domain)?, true, change)
}

/// Merge against the latest on-disk dictionary while holding the writer lock.
pub fn edit_existing(domain: &str, change: impl FnOnce(&mut Dictionary)) -> io::Result<()> {
    edit(&domain_path(domain)?, false, change)
}

fn edit(path: &Path, create: bool, change: impl FnOnce(&mut Dictionary)) -> io::Result<()> {
    replace_file(path, |exists| {
        let mut fields = if !exists && create {
            Dictionary::default()
        } else {
            let Value::Dict(fields) = read_file(path)? else {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    "expected a defaults dictionary",
                ));
            };
            fields
        };
        change(&mut fields);
        Ok(Value::Dict(fields))
    })
}

/// Export a complete property list to a user-selected file.
pub fn write_file(path: &Path, value: Value) -> io::Result<()> {
    replace_file(path, |_| Ok(value))
}

/// Re-read and replace a selected file under the same directory lock.
/// Returning an error from the builder leaves the old contents intact.
pub fn replace_file(path: &Path, build: impl FnOnce(bool) -> io::Result<Value>) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    // Lock the stable parent, since renaming replaces the domain's inode.
    let directory = File::open(parent)?;
    directory.lock()?;
    let metadata = match path.symlink_metadata() {
        Ok(info) if info.is_file() => Some(info),
        Ok(_) => {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "expected a regular defaults file",
            ))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut contents = description(&build(metadata.is_some())?);
    contents.push('\n');
    if contents.len() as u64 > MAX_DOMAIN || parse_exact(contents.as_bytes()).is_none() {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "cannot encode defaults domain",
        ));
    }
    let mut temp = None;
    for index in 0..64 {
        let name = parent.join(format!(".wdwrite-{}-{index}", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&name)
        {
            Ok(file) => {
                temp = Some((name, file));
                break;
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    let (name, mut file) = temp.ok_or(ErrorKind::AlreadyExists)?;
    let result = (|| {
        file.write_all(contents.as_bytes())?;
        if let Some(info) = metadata {
            file.set_permissions(info.permissions())?;
        }
        file.sync_all()?;
        fs::rename(&name, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&name);
    }
    result?;
    directory.sync_all()
}

fn quoted(bytes: &[u8]) -> String {
    if !bytes.is_empty()
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"._".contains(b))
    {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut output = String::from("\"");
    for &byte in bytes {
        match byte {
            7..=12 => {
                output.push('\\');
                output.push(b"abtnvf"[(byte - 7) as usize] as char);
            }
            b'"' | b'\\' => {
                output.push('\\');
                output.push(byte as char);
            }
            32..=126 => output.push(byte as char),
            _ => write!(output, "\\{byte:03o}").unwrap(),
        }
    }
    output.push('"');
    output
}

pub fn description(value: &Value) -> String {
    render(value, 0, true)
}

fn render(value: &Value, depth: usize, pretty: bool) -> String {
    match value {
        Value::Empty => String::from("\"\""),
        Value::String(text) => quoted(text.as_bytes()),
        Value::ByteString(bytes) => quoted(bytes),
        Value::Data(bytes) => {
            let mut output = String::from("<");
            for (index, b) in bytes.iter().enumerate() {
                if index > 0 && index % 4 == 0 {
                    output.push(' ');
                }
                write!(output, "{b:02x}").unwrap();
            }
            output.push('>');
            output
        }
        Value::Array(items) => {
            let flat = items
                .iter()
                .map(|item| render(item, depth + 1, false))
                .collect::<Vec<_>>()
                .join(", ");
            if !pretty || 2 * (depth + 1) + flat.len() + 2 <= 77 {
                return format!("({flat})");
            }
            let indent = "  ".repeat(depth);
            let items = items
                .iter()
                .map(|item| render(item, depth + 1, true))
                .collect::<Vec<_>>()
                .join(&format!(",\n{indent}  "));
            format!("(\n{indent}  {items}\n{indent})")
        }
        Value::Dict(fields) => {
            let indent = "  ".repeat(depth);
            let mut output = String::from("{");
            for (key, field) in fields.ordered() {
                if pretty {
                    write!(output, "\n{indent}  ").unwrap();
                }
                write!(
                    output,
                    "{} = {};",
                    quoted(key.as_bytes()),
                    render(field, depth + 1, pretty)
                )
                .unwrap();
            }
            if pretty {
                write!(output, "\n{indent}").unwrap();
            }
            output.push('}');
            output
        }
    }
}

/// Re-read under lock and abort a conflicting Dock edit without replacing WMState.
pub(crate) fn edit_session(
    change: impl FnOnce(&mut Dictionary) -> io::Result<()>,
) -> io::Result<()> {
    let path = domain_path("WMState")?;
    replace_file(&path, |exists| {
        let mut data = if exists {
            read_file(&path)?
        } else {
            Value::Dict(Dictionary::default())
        };
        let Value::Dict(fields) = &mut data else {
            return Err(io::Error::new(ErrorKind::InvalidData, "invalid WMState"));
        };
        change(fields)?;
        Ok(data)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_save_multiple_keys_and_keep_spelling_and_unrelated_values() {
        let dir = std::env::temp_dir().join(format!("wmaker-ui-defaults-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("WindowMaker");
        fs::write(
            &path,
            r#"{ iconsize = 64; Data = <FF00>; Other = { Title = "\377"; }; }"#,
        )
        .unwrap();
        let changes = [
            ("IconSize".to_owned(), Value::String("48".into())),
            ("IconPosition".to_owned(), Value::String("trv".into())),
        ];
        save_file(&path, &changes, false).unwrap();
        let value = read_file(&path).unwrap();
        assert_eq!(value.get("IconSize").string(), Some("48"));
        assert_eq!(value.get("IconPosition").string(), Some("trv"));
        assert_eq!(description(value.get("Data")), "<ff00>");
        assert_eq!(description(value.get("Other").get("Title")), r#""\377""#);
        let Value::Dict(fields) = value else {
            panic!("expected a dictionary")
        };
        assert!(fields.get("iconsize").is_some());
        assert!(fields.get("IconSize").is_none());
        fs::remove_dir_all(dir).unwrap();
    }
}
