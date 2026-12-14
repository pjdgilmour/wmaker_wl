//! Window marks from src/event.c, stored on the toplevel as in src/window.c.
use crate::{desktop, frame, plist::Value, WindowMaker};
use smithay::{
    desktop::{Space, Window},
    input::keyboard::{xkb, Keysym, ModifiersState},
    utils::{Logical, Rectangle, Serial},
};
use std::cell::RefCell;
pub use wmaker_wayland::shortcuts::MarkOp as Mode;

#[derive(Default)]
struct Mark(RefCell<Option<String>>);

pub fn label(window: &Window) -> Option<String> {
    window.user_data().get::<Mark>()?.0.borrow().clone()
}

pub fn set_label(window: &Window, label: Option<String>) {
    *window
        .user_data()
        .get_or_insert(Mark::default)
        .0
        .borrow_mut() = label;
}

// GetCanonicalShortcutLabel uses XLookupKeysym(..., 0), i.e. the base
// symbol even with Shift held. The capture survives modifier-only presses.
pub fn canonical(mods: &ModifiersState, key: Keysym) -> Option<String> {
    if key == Keysym::NoSymbol || key.is_modifier_key() {
        return None;
    }
    let name = xkb::keysym_get_name(key);
    if name.is_empty() || name.starts_with("0x") {
        return Some("?".into());
    }
    let mut label = String::new();
    for (active, prefix) in [
        (mods.shift, "Shift+"),
        (mods.ctrl, "Control+"),
        (mods.alt, "Mod1+"),
        (mods.iso_level5_shift, "Mod3+"),
        (mods.logo, "Mod4+"),
        (mods.iso_level3_shift, "Mod5+"),
    ] {
        if active {
            label.push_str(prefix);
        }
    }
    label.push_str(&name);
    label.truncate(63); // MAX_SHORTCUT_LENGTH includes the terminating NUL.
    Some(label)
}

// GetShortcutKey formats each member of a key chain independently.
pub fn short_label(key: &str, labels: &[Value]) -> String {
    key.split_ascii_whitespace()
        .map(|chord| short_chord(chord, labels))
        .collect::<Vec<_>>()
        .join(" ")
}

// GetShortcutString / wXModifierToShortcutLabel. AltMask is checked
// before Mod1Mask in xmodifier.c. Keep the saved label independent of this.
fn short_chord(mut key: &str, labels: &[Value]) -> String {
    let mut text = String::new();
    let mut active = [false; 9];
    while let Some((modifier, rest)) = key.split_once('+') {
        let i = match modifier.to_ascii_lowercase().as_str() {
            "shift" => 0,
            "control" | "ctrl" => 1,
            "mod1" | "alt" => 8,
            "mod2" => 3,
            "mod3" => 4,
            "mod4" | "super" | "logo" => 5,
            "mod5" => 6,
            "meta" => 7,
            _ => return "bug".into(),
        };
        active[i] = true;
        key = rest;
    }
    let defaults = ["Sh+", "^", "M1+", "M2+", "M3+", "M4+", "M5+", "M+", "A+"];
    for i in [0, 1, 8, 3, 4, 5, 6, 7] {
        if !active[i] {
            continue;
        }
        let custom = labels
            .get(i)
            .and_then(Value::string)
            .filter(|s| labels.len() == 9 && !s.is_empty());
        text.push_str(custom.unwrap_or(defaults[i]));
    }
    if key.len() == 1 {
        text.push_str(&key.to_ascii_lowercase());
    } else {
        text.push_str(key);
    }
    text
}

pub fn switch_text(window: &Window, workspace: &str, wm: &Value) -> String {
    let workspace = if crate::stacking::omnipresent(window) {
        "*"
    } else {
        workspace
    };
    match label(window) {
        Some(key) => {
            let mark = short_label(&key, wm.get("ModifierKeyShortLabels").array());
            format!("[{mark}] [{workspace}]")
        }
        None => format!("[{workspace}]"),
    }
}

type Rect = Rectangle<i32, Logical>;

// The original swaps frame origins and *client* sizes. Space stores
// client origins, so adjust only the origin when decorations differ.
fn swap_target(mut from: Rect, source_frame: bool, dest_frame: bool) -> Rect {
    if source_frame {
        from.loc = frame::outer_rect(from).loc;
    }
    if dest_frame {
        from.loc = frame::client_rect(from).loc;
    }
    from
}

fn configure(space: &mut Space<Window>, window: &Window, target: Rect) {
    space.map_element(window.clone(), target.loc, false);
    let top = window.toplevel().unwrap();
    top.with_pending_state(|s| s.size = Some(target.size));
    top.send_pending_configure();
}

impl WindowMaker {
    fn mark_focus(&self) -> Option<Window> {
        let surface = self.seat.get_keyboard()?.current_focus()?;
        desktop::window_for(&self.space, &surface).filter(frame::shown)
    }

    pub fn start_mark(&mut self, mode: Mode) {
        match mode {
            Mode::Unset => {
                if let Some(window) = self.mark_focus() {
                    set_label(&window, None);
                }
            }
            Mode::Set | Mode::Swap if self.mark_focus().is_none() => (),
            _ => self.mark_capture = Some(mode),
        }
    }

    fn marked_window(&self, key: &str) -> Option<(usize, Window)> {
        self.inactive.iter().enumerate().find_map(|(i, inactive)| {
            let space = if i == self.workspace {
                &self.space
            } else {
                inactive
            };
            space
                .elements()
                .rev()
                .find(|w| desktop::mapped(w) && label(w).as_deref() == Some(key))
                .map(|w| (i, w.clone()))
        })
    }

    pub fn finish_mark(&mut self, key: String, serial: Serial, time: u32) {
        let Some(mode) = self.mark_capture.take() else {
            return;
        };
        if mode == Mode::Set {
            let Some(window) = self.mark_focus() else {
                return;
            };
            if self.preferences.shortcuts.bound(&key) {
                eprintln!("window mark: '{key}' is already a wmaker binding, mark not assigned");
            } else if self.marked_window(&key).is_some_and(|(_, w)| w != window) {
                eprintln!("window mark: label '{key}' is already used by another window, mark not assigned");
            } else {
                set_label(&window, Some(key));
            }
            return;
        }
        let Some((workspace, window)) = self.marked_window(&key) else {
            eprintln!("window mark: no window labelled '{key}'");
            return;
        };
        match mode {
            Mode::Bring => self.bring_to_current(&window, workspace),
            Mode::Jump => {
                if workspace != self.workspace {
                    self.switch_workspace(workspace, serial, time);
                }
            }
            Mode::Swap => return self.swap_mark(&window, workspace, serial, time),
            Mode::Set | Mode::Unset => return,
        }
        frame::set_shaded(&window, false);
        self.focus(Some(window), serial);
    }

    pub fn bring_to_current(&mut self, window: &Window, workspace: usize) {
        if workspace == self.workspace {
            return;
        }
        let Some(loc) = self.inactive[workspace].element_location(window) else {
            return;
        };
        self.inactive[workspace].unmap_elem(window);
        self.release_icon(window, &self.inactive[workspace]);
        self.space.map_element(window.clone(), loc, false);
        crate::stacking::restack(&mut self.space);
    }

    fn swap_mark(&mut self, marked: &Window, workspace: usize, serial: Serial, time: u32) {
        let Some(focused) = self.mark_focus().filter(|w| w != marked) else {
            return;
        };
        let across = workspace != self.workspace;
        let other = if across {
            &self.inactive[workspace]
        } else {
            &self.space
        };
        let (Some(f), Some(m)) = (
            self.space.element_geometry(&focused),
            other.element_geometry(marked),
        ) else {
            return;
        };
        let ff = frame::decorated(focused.toplevel().unwrap());
        let mf = frame::decorated(marked.toplevel().unwrap());
        if across {
            self.space.unmap_elem(&focused);
            self.inactive[workspace].unmap_elem(marked);
            if self.release_icon(marked, &self.inactive[workspace]) {
                self.place_icon(marked, &self.space, self.output_rect());
            }
        }
        configure(&mut self.space, marked, swap_target(f, ff, mf));
        crate::stacking::restack(&mut self.space);
        let destination = if across {
            &mut self.inactive[workspace]
        } else {
            &mut self.space
        };
        configure(destination, &focused, swap_target(m, mf, ff));
        if across {
            self.switch_workspace(workspace, serial, time);
        }
        self.focus(Some(focused), serial);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_skips_modifiers_and_accepts_escape() {
        let mods = ModifiersState::default();
        for key in [
            Keysym::NoSymbol,
            Keysym::Shift_L,
            Keysym::Control_R,
            Keysym::Super_L,
        ] {
            assert_eq!(canonical(&mods, key), None);
        }
        assert_eq!(canonical(&mods, Keysym::Escape).as_deref(), Some("Escape"));
    }

    #[test]
    fn canonical_label_preserves_base_symbol_and_ignores_locks() {
        let mods = ModifiersState {
            shift: true,
            ctrl: true,
            alt: true,
            logo: true,
            caps_lock: true,
            num_lock: true,
            iso_level3_shift: true,
            iso_level5_shift: true,
            ..Default::default()
        };
        assert_eq!(
            canonical(&mods, Keysym::a).as_deref(),
            Some("Shift+Control+Mod1+Mod3+Mod4+Mod5+a")
        );
    }

    #[test]
    fn menu_uses_short_modifier_labels() {
        let key = "Shift+Control+Mod1+Mod4+F3";
        assert_eq!(short_label(key, &[]), "Sh+^A+M4+F3");
        assert_eq!(short_label("mod1+Control+M Shift+F4", &[]), "^A+m Sh+F4");
        let mut labels = vec![Value::String(String::new()); 9];
        labels[8] = Value::String("Alt+".into());
        assert_eq!(short_label(key, &labels), "Sh+^Alt+M4+F3");
        assert_eq!(short_label(key, &labels[..8]), "Sh+^A+M4+F3");
    }

    #[test]
    fn swap_preserves_frame_origin_and_client_size() {
        let source = Rect::new((-30, 150).into(), (600, 400).into());
        let target = swap_target(source, true, false);
        assert_eq!(target.loc, frame::outer_rect(source).loc);
        assert_eq!(target.size, source.size);
        assert_eq!(swap_target(target, false, true), source);
        assert_eq!(swap_target(source, true, true), source);
        assert_eq!(swap_target(source, false, false), source);
    }
}
