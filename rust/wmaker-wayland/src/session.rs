//! Edits to the classical WMState domain from the Wayland Clip and Dock.
use crate::{
    defaults,
    plist::{parse_exact, Dictionary, Value},
};
use std::{io, path::Path};

pub const MAX_WORKSPACES: usize = 100; // src/wconfig.h

#[derive(Clone)]
pub enum Edit {
    Rename(usize, String),
    Add(String),
    Remove(usize, String),
    MoveDock(bool, i32),
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "unexpected WMState value")
}

fn field<'a>(dict: &'a mut Dictionary, name: &str, initial: Value) -> &'a mut Value {
    let key = dict.spelling(name).unwrap_or(name).to_owned();
    if dict.get(&key).is_none() {
        dict.insert(key.clone(), initial)
    }
    dict.get_mut(&key).unwrap()
}

fn apply(root: &mut Dictionary, base: &Value, edit: Edit) -> io::Result<()> {
    if let Edit::Rename(index, label) = edit {
        if index >= MAX_WORKSPACES || label.trim().is_empty() {
            return Err(invalid());
        }
        let Value::Array(list) = field(root, "Workspaces", base.get("Workspaces").clone()) else {
            return Err(invalid());
        };
        while list.len() <= index {
            let mut entry = Dictionary::default();
            entry.insert(
                "Name".into(),
                Value::String(format!("Workspace {}", list.len() + 1)),
            );
            list.push(Value::Dict(entry));
        }
        match &mut list[index] {
            Value::Dict(item) => *field(item, "Name", Value::Empty) = Value::String(label),
            Value::String(name) => *name = label,
            _ => return Err(invalid()),
        }
        return Ok(());
    }
    let Value::Dict(dock) = field(root, "Dock", base.get("Dock").clone()) else {
        return Err(invalid());
    };
    if let Edit::MoveDock(right, size) = edit {
        let x = if right { -size } else { 0 };
        *field(dock, "Position", Value::Empty) = Value::String(format!("{x},0"));
        return Ok(());
    }
    let Value::Array(apps) = field(
        dock,
        "Applications",
        base.get("Dock").get("Applications").clone(),
    ) else {
        return Err(invalid());
    };
    match edit {
        Edit::Add(line) => {
            let cmd = token_rs::port::split(&line).next().ok_or_else(invalid)?;
            let name = Path::new(&cmd)
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty() && *s != "-")
                .ok_or_else(invalid)?;
            let pos = (1..=apps.len() + 1)
                .find(|n| {
                    let pos = format!("0,{n}");
                    !apps
                        .iter()
                        .any(|a| a.get("Position").string() == Some(&pos))
                })
                .unwrap();
            let mut entry = Dictionary::default();
            for (key, text) in [
                ("Name", name.to_owned()),
                ("Command", line),
                ("AutoLaunch", "No".into()),
                ("Forced", "No".into()),
                ("Position", format!("0,{pos}")),
            ] {
                entry.insert(key.into(), Value::String(text));
            }
            apps.push(Value::Dict(entry));
        }
        Edit::Remove(index, expected) => {
            let item = apps.get(index).ok_or_else(invalid)?;
            if item.get("Name").string() == Some("Logo.WMDock")
                || item.get("Command").string() != Some(&expected)
                || item.get("Lock").string().is_some_and(|v| {
                    matches!(v.to_ascii_lowercase().as_str(), "yes" | "1" | "true")
                })
            {
                return Err(io::Error::other("locked or changed launcher"));
            }
            apps.remove(index);
        }
        _ => unreachable!(),
    }
    Ok(())
}

pub fn save(edit: Edit) -> io::Result<()> {
    let base = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.join("etc/WindowMaker/WMState")))
        .and_then(|path| defaults::read_file(&path).ok())
        .or_else(|| parse_exact(include_bytes!("../../../WindowMaker/Defaults/WMState.in")))
        .ok_or_else(invalid)?;
    defaults::edit_session(|dict| apply(dict, &base, edit))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_names_reach_the_original_hundred_workspace_limit() {
        let mut root = Dictionary::default();
        root.insert(
            "Workspaces".into(),
            Value::Array(vec![Value::String("Old".into())]),
        );
        let base = Value::Empty;
        apply(&mut root, &base, Edit::Rename(0, "Main".into())).unwrap();
        apply(&mut root, &base, Edit::Rename(99, "Last".into())).unwrap();
        assert!(apply(&mut root, &base, Edit::Rename(100, "Too many".into())).is_err());
        let names = root.get("Workspaces").unwrap().array();
        assert_eq!(names[0].string(), Some("Main"));
        assert_eq!(names[99].get("Name").string(), Some("Last"));
    }
    #[test]
    fn preserves_clips_and_refuses_stale_deletions() {
        let base = parse_exact(include_bytes!("../../../WindowMaker/Defaults/WMState.in")).unwrap();
        let mut root = Dictionary::default();
        apply(&mut root, &base, Edit::Rename(0, "Test".into())).unwrap();
        apply(&mut root, &base, Edit::Rename(3, "Projects".into())).unwrap();
        let names = root.get("Workspaces").unwrap().array();
        assert_eq!(names[3].get("Name").string(), Some("Projects"));
        assert!(matches!(names[0].get("Clip"), Value::Dict(_)));
        apply(
            &mut root,
            &base,
            Edit::Add("foot --title 'test space'".into()),
        )
        .unwrap();
        assert!(apply(&mut root, &base, Edit::Remove(2, "old".into())).is_err());
        apply(
            &mut root,
            &base,
            Edit::Remove(2, "foot --title 'test space'".into()),
        )
        .unwrap();
        assert_eq!(
            root.get("Dock").unwrap().get("Applications").array().len(),
            2
        );
        apply(&mut root, &base, Edit::MoveDock(true, 56)).unwrap();
        assert_eq!(
            root.get("Dock").unwrap().get("Position").string(),
            Some("-56,0")
        );
    }
}
