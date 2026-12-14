//! Native equivalent of src/session.c. Keep the X11 Applications list intact.
//! A saved launcher is a reference to a current Dock/XDG entry, never a shell
//! command, window title, arbitrary client argument list or document name.
use crate::{desktop, frame, WindowMaker};
use smithay::{
    desktop::Window,
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel::State, wayland_server::Resource,
    },
    utils::{Logical, Rectangle},
};
use std::{collections::HashSet, io, process::Command};
use wmaker_wayland::{
    defaults,
    plist::{Dictionary, Value},
};

const DOMAIN: &str = "WMStateWayland";
type Rect = Rectangle<i32, Logical>;
const MAX_WINDOWS: usize = 256;

#[derive(Default)]
pub struct Session {
    pending: Vec<Saved>,
    pub cleared: bool,
    pub read_error: bool,
}

struct Origin(Option<(u32, String)>);

#[derive(Debug, PartialEq)]
pub struct Saved {
    id: String,
    launcher: Option<String>,
    pub workspace: usize,
    pub rect: Rect,
    pub mini: bool,
    pub shaded: bool,
    pub maximized: bool,
    pub shortcut_mask: u16,
    pub mark: Option<String>,
}

fn workspace(value: &Value, names: &[String]) -> Option<usize> {
    let text = value.get("Workspace").string()?;
    names
        .iter()
        .position(|n| n == text)
        .or_else(|| {
            text.parse::<usize>()
                .ok()?
                .checked_sub(1)
                .filter(|&n| n < names.len())
        })
        .or_else(|| {
            value
                .get("WorkspaceIndex")
                .string()?
                .parse::<usize>()
                .ok()?
                .checked_sub(1)
                .filter(|&n| n < names.len())
        })
}

fn record(workspace: usize, names: &[String]) -> Dictionary {
    let mut d = Dictionary::default();
    d.insert("Workspace".into(), Value::String(names[workspace].clone()));
    d.insert(
        "WorkspaceIndex".into(),
        Value::String((workspace + 1).to_string()),
    );
    d
}

fn restored_names(root: &Value, configured: &[String]) -> Vec<String> {
    let saved = root.get("Workspaces").array();
    if !saved.is_empty() {
        let mut names = crate::preferences::workspace_names(saved);
        // A rename made in the shared WMState takes precedence.
        for (name, latest) in names.iter_mut().zip(configured) {
            name.clone_from(latest);
        }
        return names;
    }
    // Older native sessions recorded indices but did not save Workspaces.
    // Keep their windows accessible when WMState has fewer entries.
    let mut names = configured.to_vec();
    let count = std::iter::once(root)
        .chain(root.get("Applications").array().iter().take(MAX_WINDOWS))
        .filter_map(|v| v.get("WorkspaceIndex").string()?.parse::<usize>().ok())
        .filter(|&i| i <= wmaker_wayland::session::MAX_WORKSPACES)
        .max()
        .unwrap_or_default();
    for i in names.len()..count {
        names.push(format!("Workspace {}", i + 1));
    }
    names
}

impl Saved {
    fn encode(&self, names: &[String]) -> Value {
        let mut d = record(self.workspace, names);
        let r = self.rect;
        d.insert(
            "Geometry".into(),
            Value::String(format!("{}x{}+{}+{}", r.size.w, r.size.h, r.loc.x, r.loc.y)),
        );
        d.insert("Name".into(), Value::String(self.id.clone()));
        d.insert(
            "ShortcutMask".into(),
            Value::String(self.shortcut_mask.to_string()),
        );
        if let Some(mark) = &self.mark {
            d.insert("MarkKey".into(), Value::String(mark.clone()));
        }
        if let Some(source) = &self.launcher {
            d.insert("Launcher".into(), Value::String(source.clone()));
        }
        for (key, v) in [
            ("Miniaturized", self.mini),
            ("Shaded", self.shaded),
            ("Maximized", self.maximized),
        ] {
            d.insert(
                key.into(),
                Value::String(if v { "Yes" } else { "No" }.into()),
            );
        }
        Value::Dict(d)
    }

    fn decode(v: &Value, names: &[String]) -> Option<Self> {
        let id = v.get("Name").string()?.to_owned();
        if id.is_empty() {
            return None;
        }
        let (w, rest) = v.get("Geometry").string()?.split_once('x')?;
        let mut rest = rest.split('+');
        let (w, h, x, y) = (
            w.parse::<i32>().ok()?,
            rest.next()?.parse::<i32>().ok()?,
            rest.next()?.parse::<i32>().ok()?,
            rest.next()?.parse::<i32>().ok()?,
        );
        if rest.next().is_some() || !(1..=65535).contains(&w) || !(1..=65535).contains(&h) {
            return None;
        }
        let flag = |key| {
            v.get(key)
                .string()
                .is_some_and(|s| matches!(s.to_ascii_lowercase().as_str(), "yes" | "true" | "1"))
        };
        Some(Self {
            id,
            launcher: v.get("Launcher").string().map(str::to_owned),
            workspace: workspace(v, names)?,
            rect: Rect::new((x, y).into(), (w, h).into()),
            mini: flag("Miniaturized"),
            shaded: flag("Shaded"),
            maximized: flag("Maximized"),
            shortcut_mask: v
                .get("ShortcutMask")
                .string()
                .and_then(|s| s.parse().ok())
                .unwrap_or_default(),
            mark: v
                .get("MarkKey")
                .string()
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        })
    }
}

/// Geometry uses the outer frame position and the unmaximized client size.
pub fn fit(rect: Rect, area: Rect, framed: bool) -> Rect {
    let limit = if framed {
        frame::client_rect(area)
    } else {
        area
    };
    let mut client = rect;
    client.size.w = client.size.w.min(limit.size.w.max(1));
    client.size.h = client.size.h.min(limit.size.h.max(1));
    let mut outer = if framed {
        frame::outer_rect(Rect::from_size(client.size))
    } else {
        client
    };
    outer.loc.x = rect
        .loc
        .x
        .clamp(area.loc.x, area.loc.x + (area.size.w - outer.size.w).max(0));
    outer.loc.y = rect
        .loc
        .y
        .clamp(area.loc.y, area.loc.y + (area.size.h - outer.size.h).max(0));
    if framed {
        frame::client_rect(outer)
    } else {
        outer
    }
}

pub fn preferences_command() -> Vec<String> {
    vec![std::env::current_exe()
        .map(|p| {
            p.with_file_name("wprefs-wayland")
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_else(|_| "wprefs-wayland".into())]
}

impl WindowMaker {
    pub fn identify_launcher(&self, args: &[String]) -> Option<String> {
        if args == preferences_command() {
            return Some("preferences".into());
        }
        if let Some(app) = self.preferences.launchers.iter().find(|a| a.args == args) {
            return Some(format!("dock:{}:{}", app.index, app.name));
        }
        if args == self.preferences.terminal {
            return Some("terminal".into());
        }
        self.shell
            .catalog
            .programs
            .iter()
            .find(|(_, a)| a.as_slice() == args)
            .map(|(name, _)| format!("xdg:{name}"))
    }

    // Equivalent of RelaunchWindow for clients with a known launcher. Native
    // toplevels do not expose WM_COMMAND. An app_id is never executable text.
    pub fn relaunch_args(&self, window: &Window) -> Option<Vec<String>> {
        let (_, source) = window.user_data().get::<Origin>()?.0.as_ref()?;
        self.resolve_launcher(source)
    }

    fn resolve_launcher(&self, source: &str) -> Option<Vec<String>> {
        match source {
            "preferences" => Some(preferences_command()),
            "terminal" => Some(self.preferences.terminal.clone()),
            _ => {
                if let Some(name) = source.strip_prefix("xdg:") {
                    self.shell.catalog.programs.get(name).cloned()
                } else {
                    let (index, name) = source.strip_prefix("dock:")?.split_once(':')?;
                    let index = index.parse::<usize>().ok()?;
                    self.preferences
                        .launchers
                        .iter()
                        .find(|a| a.index == index && a.name == name)
                        .map(|a| a.args.clone())
                }
            }
        }
    }

    pub fn launch(&mut self, args: &[String], source: Option<String>) -> io::Result<()> {
        let program = args.first().ok_or(io::ErrorKind::InvalidInput)?;
        let child = Command::new(program)
            .args(&args[1..])
            .env("WAYLAND_DISPLAY", &self.socket_name)
            .env_remove("WAYLAND_SOCKET")
            .env_remove("DISPLAY")
            .spawn()?;
        self.shell.children.push((child, source));
        Ok(())
    }

    pub fn saved_window(&mut self, window: &Window) -> Option<Saved> {
        let top = window.toplevel()?;
        if top.parent().is_some() {
            return None;
        }
        let pid = top
            .wl_surface()
            .client()
            .and_then(|client| client.get_credentials(&self.display_handle).ok())
            .map(|cred| cred.pid as u32);
        window.user_data().insert_if_missing(|| {
            Origin(
                self.shell
                    .children
                    .iter()
                    .find(|(child, _)| Some(child.id()) == pid)
                    .and_then(|(child, src)| Some((child.id(), src.clone()?))),
            )
        });
        let id = desktop::app_id(window);
        if self.preferences.icons.flag(&id, "DontSaveSession") {
            return None;
        }
        let source = window
            .user_data()
            .get::<Origin>()?
            .0
            .as_ref()
            .map(|(_, s)| s);
        let pending = &mut self.saved.pending;
        let idx = pending
            .iter()
            .position(|w| w.id == id && w.launcher.as_ref() == source)
            .or_else(|| pending.iter().position(|w| w.id == id))?;
        Some(pending.remove(idx))
    }

    pub fn save_session(&mut self) -> io::Result<()> {
        let names = &self.preferences.workspace_names;
        let mut root = record(self.workspace, names);
        root.insert(
            "Workspaces".into(),
            Value::Array(names.iter().cloned().map(Value::String).collect()),
        );
        let mut apps = Vec::new();
        let mut processes = HashSet::new();
        for (idx, space) in
            std::iter::once((self.workspace, &self.space)).chain(self.inactive.iter().enumerate())
        {
            for window in space.elements().filter(|w| desktop::mapped(w)) {
                let Some(top) = window.toplevel() else {
                    continue;
                };
                let id = desktop::app_id(window);
                if id.is_empty()
                    || top.parent().is_some()
                    || self.preferences.icons.flag(&id, "DontSaveSession")
                {
                    continue;
                }
                let Some(mut rect) = space.element_geometry(window) else {
                    continue;
                };
                let maximized = top.current_state().states.contains(State::Maximized);
                if let Some(normal) = crate::handlers::xdg_shell::normal_geometry(window) {
                    if maximized || top.current_state().states.contains(State::Fullscreen) {
                        rect = normal;
                    }
                }
                if crate::handlers::decoration::server_frame(top) {
                    rect.loc = frame::outer_rect(rect).loc;
                }
                let launcher = window
                    .user_data()
                    .get::<Origin>()
                    .and_then(|origin| origin.0.as_ref())
                    .filter(|(pid, _)| processes.insert(*pid))
                    .map(|(_, key)| key.clone());
                let saved = Saved {
                    id,
                    launcher,
                    workspace: idx,
                    rect,
                    mini: !frame::shown(window),
                    shaded: frame::shaded(window),
                    maximized,
                    shortcut_mask: self.groups.mask(window),
                    mark: crate::marks::label(window),
                };
                apps.push(saved.encode(names));
                if apps.len() > MAX_WINDOWS {
                    return Err(io::Error::other("too many windows to save"));
                }
            }
        }
        root.insert("Applications".into(), Value::Array(apps));
        defaults::write_file(&defaults::domain_path(DOMAIN)?, Value::Dict(root))?;
        self.saved.cleared = false;
        self.saved.read_error = false;
        Ok(())
    }

    pub fn clear_session(&mut self) -> io::Result<()> {
        defaults::write_file(
            &defaults::domain_path(DOMAIN)?,
            Value::Dict(Dictionary::default()),
        )?;
        self.saved = Session {
            cleared: true,
            ..Default::default()
        };
        Ok(())
    }

    pub fn resume_session(&mut self, restore: bool, auto_launch: bool) {
        let mut launchers = Vec::new();
        if restore {
            match defaults::read(DOMAIN) {
                Ok(root @ Value::Dict(_)) => {
                    self.preferences.workspace_names =
                        restored_names(&root, &self.preferences.workspace_names);
                    self.inactive
                        .resize_with(self.preferences.workspace_names.len(), Default::default);
                    let names = &self.preferences.workspace_names;
                    self.workspace = workspace(&root, names).unwrap_or(self.workspace);
                    self.saved.pending = root
                        .get("Applications")
                        .array()
                        .iter()
                        .take(MAX_WINDOWS)
                        .filter_map(|v| Saved::decode(v, names))
                        .filter(|s| !self.preferences.icons.flag(&s.id, "DontSaveSession"))
                        .collect();
                    launchers.extend(self.saved.pending.iter().filter_map(|s| s.launcher.clone()));
                }
                Ok(_) => {
                    self.saved.read_error = true;
                    eprintln!("{DOMAIN}: expected a dictionary");
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                Err(e) => {
                    self.saved.read_error = true;
                    eprintln!("Cannot read {DOMAIN}: {e}");
                }
            }
        }
        if auto_launch {
            for app in self.preferences.launchers.iter().filter(|a| a.auto_launch) {
                let key = format!("dock:{}:{}", app.index, app.name);
                if !launchers.contains(&key) {
                    launchers.push(key)
                }
            }
        }
        if launchers.iter().any(|key| key.starts_with("xdg:")) {
            self.shell.collect_catalog(true);
        }
        for key in launchers {
            if let Some(args) = self.resolve_launcher(&key) {
                if let Err(err) = self.launch(&args, Some(key.clone())) {
                    eprintln!("Cannot reopen {key}: {err}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_includes_empty_workspaces_and_legacy_session_indices() {
        let configured = vec!["Main".to_owned()];
        let old = crate::plist::parse(
            "{WorkspaceIndex=2; Applications=({WorkspaceIndex=10;},{WorkspaceIndex=101;});}",
        )
        .unwrap();
        let legacy = restored_names(&old, &configured);
        assert_eq!(legacy.len(), 10);
        assert_eq!(legacy[9], "Workspace 10");
        let saved = crate::plist::parse("{Workspaces=(Old,{Name=Work;},Empty);}").unwrap();
        assert_eq!(
            restored_names(&saved, &configured),
            ["Main", "Work", "Empty"]
        );
        assert_eq!(crate::preferences::workspace_names(&[]), ["Workspace 1"]);
        assert_eq!(
            crate::preferences::workspace_names(&vec![Value::Empty; 101]).len(),
            100
        );
    }
    #[test]
    fn geometry_with_negative_position_survives_plist_and_renaming() {
        let names = vec!["Main".into(), "Work".into()];
        let saved = Saved {
            id: "org.test".into(),
            launcher: Some("xdg:test.desktop".into()),
            workspace: 1,
            rect: Rect::new((-42, -7).into(), (800, 600).into()),
            mini: true,
            shaded: false,
            maximized: true,
            shortcut_mask: 513,
            mark: Some("q".to_owned()),
        };
        let text = defaults::description(&saved.encode(&names));
        let v = crate::plist::parse_exact(text.as_bytes()).unwrap();
        assert_eq!(v.get("ShortcutMask").string(), Some("513"));
        assert_eq!(v.get("MarkKey").string(), Some("q"));
        assert_eq!(
            Saved::decode(&v, &["Main".into(), "Renamed".into()]),
            Some(saved)
        );
    }
    #[test]
    fn bounds_keep_title_and_grip_on_smaller_output() {
        let area = Rect::new((64, 0).into(), (576, 480).into());
        let old = Rect::new((i32::MAX, i32::MIN).into(), (1024, 768).into());
        assert_eq!(frame::outer_rect(fit(old, area, true)), area);
        assert_eq!(fit(old, area, false), area);
    }
}
