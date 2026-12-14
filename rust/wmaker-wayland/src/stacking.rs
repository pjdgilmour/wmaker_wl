// SPDX-License-Identifier: GPL-2.0-or-later
//! Window options in src/winmenu.c and the matching src/event.c shortcuts.
use crate::{desktop, frame, WindowMaker};
use smithay::{
    desktop::{Space, Window},
    reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State,
};
use std::{cell::Cell, cmp::Reverse, collections::HashMap, time::Instant};
use wmaker_wayland::{icons::Icons, shortcuts::WindowOption};

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
enum Level {
    Sunken,
    #[default]
    Normal,
    Floating,
    Dock,
    Fullscreen,
}

#[derive(Clone, Copy, Default)]
struct Options {
    level: Level,
    after_fullscreen: Level,
    always_omnipresent: bool,
    omnipresent: bool,
}

impl Options {
    fn from_attributes(icons: &Icons, id: &str) -> Self {
        let floating = icons.flag(id, "KeepOnTop");
        let sunken = icons.flag(id, "KeepOnBottom");
        // manageWindow and wUnfullscreenWindow consult the flags in
        // opposite order when both attributes are set.
        let level = if floating {
            Level::Floating
        } else if sunken {
            Level::Sunken
        } else {
            Level::Normal
        };
        Self {
            level,
            after_fullscreen: if sunken { Level::Sunken } else { level },
            always_omnipresent: icons.flag(id, "Omnipresent"),
            omnipresent: false,
        }
    }

    fn fullscreen(&mut self, enable: bool) {
        if enable {
            self.level = Level::Fullscreen;
        } else if self.level == Level::Fullscreen {
            self.level = self.after_fullscreen;
        }
    }

    fn toggle(&mut self, option: WindowOption) {
        let level = match option {
            WindowOption::Omnipresent => {
                self.omnipresent = !self.omnipresent;
                return;
            }
            WindowOption::KeepOnTop => Level::Floating,
            WindowOption::KeepAtBottom => Level::Sunken,
        };
        self.level = if self.level == level {
            Level::Normal
        } else {
            level
        };
    }

    fn checked(self, option: WindowOption) -> bool {
        match option {
            WindowOption::Omnipresent => self.always_omnipresent || self.omnipresent,
            WindowOption::KeepOnTop => self.level == Level::Floating,
            WindowOption::KeepAtBottom => self.level == Level::Sunken,
        }
    }
}

fn options(window: &Window) -> &Cell<Options> {
    window.user_data().get_or_insert(Cell::default)
}

pub fn initialize(space: &Space<Window>, window: &Window, icons: &Icons, id: &str) {
    let mut settings = Options::from_attributes(icons, id);
    if let Some(top) = window.toplevel() {
        if let Some(parent) = top.parent().and_then(|s| desktop::window_for(space, &s)) {
            settings.level = settings.level.max(level(&parent));
        }
        if top.with_pending_state(|s| s.states.contains(State::Fullscreen)) {
            settings.fullscreen(true);
        }
    }
    options(window).set(settings);
}

pub fn fullscreen(window: &Window, enable: bool) {
    let state = options(window);
    let mut settings = state.get();
    settings.fullscreen(enable);
    state.set(settings);
}

pub fn checked(window: &Window, option: WindowOption) -> bool {
    options(window).get().checked(option)
}

pub fn omnipresent(window: &Window) -> bool {
    checked(window, WindowOption::Omnipresent)
}

fn level(window: &Window) -> Level {
    options(window).get().level
}

pub fn same_level(a: &Window, b: &Window) -> bool {
    level(a) == level(b)
}

// Find the lowest level with a lower-level window in front of it. On
// normal drags this avoids re-raising every other normal window per pixel.
fn displaced(levels: impl DoubleEndedIterator<Item = Level>) -> Option<Level> {
    let mut lowest = Level::Fullscreen;
    levels
        .rev()
        .filter(|&current| {
            lowest = lowest.min(current);
            current > lowest
        })
        .min()
}

// Space keeps a single back-to-front list. A stable sort preserves the
// ordering within each level and reproduces ChangeStackingLevel: a window
// moving up enters the bottom of the new level, one moving down its top.
pub fn restack(space: &mut Space<Window>) {
    let Some(first) = displaced(space.elements().map(level)) else {
        return;
    };
    let mut windows: Vec<_> = space
        .elements()
        .filter(|w| level(w) >= first)
        .cloned()
        .collect();
    windows.sort_by_key(level);
    for window in &windows {
        space.raise_element(window, false);
    }
}

impl WindowMaker {
    pub fn toggle_window_option(&mut self, window: &Window, option: WindowOption) {
        if option != WindowOption::Omnipresent && !frame::shown(window) {
            return;
        }
        let state = options(window);
        let mut settings = state.get();
        settings.toggle(option);
        state.set(settings);
        restack(&mut self.space);
        self.needs_redraw = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plist::{parse, Value};
    use WindowOption::*;

    #[test]
    fn raising_displaced_levels_preserves_order_within_each_level() {
        use Level::*;
        let levels = [Sunken, Normal, Floating, Fullscreen];
        assert_eq!(displaced(levels.into_iter()), None);
        assert_eq!(
            displaced([Floating, Normal, Normal].into_iter()),
            Some(Floating)
        );
        // Keep a unique identity for every window in all 4^5 stacks.
        for mut sequence in 0..1024 {
            let mut stack = Vec::new();
            for id in 0..5 {
                stack.push((levels[sequence % 4], id));
                sequence /= 4;
            }
            let mut expected = stack.clone();
            expected.sort_by_key(|w| w.0);
            if let Some(first) = displaced(stack.iter().map(|w| w.0)) {
                let mut raised: Vec<_> = stack.extract_if(.., |w| w.0 >= first).collect();
                raised.sort_by_key(|w| w.0);
                stack.extend(raised);
            }
            assert_eq!(stack, expected);
        }
    }

    #[test]
    fn toggles_change_level_and_omnipresence_independently() {
        let mut settings = Options::default();
        settings.toggle(KeepOnTop);
        assert!(settings.checked(KeepOnTop));
        settings.toggle(Omnipresent);
        settings.toggle(KeepAtBottom);
        assert!(!settings.checked(KeepOnTop));
        assert!(settings.checked(KeepAtBottom));
        assert!(settings.checked(Omnipresent));
        settings.toggle(KeepAtBottom);
        settings.toggle(Omnipresent);
        assert_eq!(settings.level, Level::Normal);
        assert!(!settings.checked(Omnipresent));
    }

    #[test]
    fn attributes_override_dynamic_omnipresence_and_set_fullscreen_exit_level() {
        let attrs =
            parse(r#"{ a={ KeepOnTop=Yes; KeepOnBottom=Yes; Omnipresent=Yes; }; }"#).unwrap();
        let icons = Icons::new(attrs, &Value::Empty);
        let mut settings = Options::from_attributes(&icons, "a");
        assert!(settings.checked(KeepOnTop));
        settings.toggle(Omnipresent);
        settings.toggle(Omnipresent);
        assert!(settings.checked(Omnipresent));
        settings.fullscreen(true);
        assert_eq!(settings.level, Level::Fullscreen);
        settings.fullscreen(false);
        assert!(settings.checked(KeepAtBottom));
    }

    #[test]
    fn changing_the_level_in_fullscreen_survives_exit() {
        let mut settings = Options::default();
        settings.fullscreen(true);
        settings.toggle(KeepOnTop);
        settings.fullscreen(false);
        assert!(settings.checked(KeepOnTop));
    }
}

// src/dock.c wDockRaiseLower moves the icons as a block *within* their
// configured level. It never changes the persisted Lowered preference.
// Smithay Space stores clients only, so merge the two tile blocks into
// that order for both rendering and hit testing.

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Lowered(Reverse<Instant>),
    #[default]
    Initial,
    Raised(Instant),
}
impl Rank {
    fn moved(lower: bool) -> Self {
        let now = Instant::now();
        if lower {
            Self::Lowered(Reverse(now))
        } else {
            Self::Raised(now)
        }
    }
}
pub fn move_in_level(window: &Window, lower: bool) {
    window
        .user_data()
        .get_or_insert(Cell::<Rank>::default)
        .set(Rank::moved(lower));
}
#[derive(Default)]
pub struct TileStack {
    dock: Rank,
    clips: HashMap<usize, Rank>,
}
impl TileStack {
    pub fn forget_clip(&mut self, index: usize) {
        self.clips.remove(&index);
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
pub struct Position(Level, Rank, bool);
impl Position {
    pub fn clip(self) -> bool {
        self.2
    }
    pub fn above(self, window: &Window) -> bool {
        let pos = client_position(window);
        (self.0, self.1) > (pos.0, pos.1)
    }
    fn covered(self, other: Self) -> bool {
        self.0 == other.0 && other > self
    }
}
fn client_position(w: &Window) -> Position {
    Position(
        level(w),
        w.user_data()
            .get::<Cell<Rank>>()
            .map_or(Rank::Initial, Cell::get),
        false,
    )
}
impl WindowMaker {
    pub fn tile_positions(&self) -> impl Iterator<Item = Position> + use<> {
        let prefs = &self.preferences;
        let stack = &self.shell.tile_stack;
        let layer = |lowered| if lowered { Level::Normal } else { Level::Dock };
        let clip_layer = layer(
            prefs
                .clip_lowered
                .get(self.workspace)
                .copied()
                .unwrap_or(true),
        );
        let mut tiles = [
            (prefs.dock && !self.classic).then_some(Position(
                layer(prefs.dock_lowered),
                stack.dock,
                false,
            )),
            (prefs.clip && !self.classic).then_some(Position(
                clip_layer,
                stack
                    .clips
                    .get(&self.workspace)
                    .copied()
                    .unwrap_or_default(),
                true,
            )),
        ];
        tiles.sort_by_key(|p| Reverse(*p));
        tiles.into_iter().flatten()
    }
    pub fn toggle_tile_stack(&mut self, clip: bool) {
        let Some(pos) = self.tile_positions().find(|p| p.clip() == clip) else {
            return;
        };
        let covered = self.tile_positions().any(|p| pos.covered(p))
            || self
                .space
                .elements()
                .filter(|w| desktop::mapped(w))
                .any(|w| pos.covered(client_position(w)));
        let stack = &mut self.shell.tile_stack;
        let rank = Rank::moved(!covered);
        if clip {
            stack.clips.insert(self.workspace, rank);
        } else {
            stack.dock = rank;
        }
        self.needs_redraw = true;
    }
    pub fn tile_above(&self, w: &Window) -> bool {
        let pos = client_position(w);
        self.tile_positions().any(|tile| pos.covered(tile))
    }
}

#[test]
fn dock_and_clip_raise_lower_only_inside_the_same_level() {
    let top = Position(Level::Dock, Rank::Initial, false);
    let raised = Position(Level::Normal, Rank::moved(false), true);
    let covered = Position(Level::Normal, Rank::moved(true), false);
    assert!(raised < top && covered < raised);
    assert!(!raised.covered(top));
    assert!(covered.covered(raised));
    assert!(!top.covered(Position(Level::Fullscreen, Rank::Initial, false)));
    let other = Position(Level::Dock, Rank::moved(false), true);
    assert!(top.covered(other));
    let mut stack = TileStack::default();
    stack.clips.insert(2, raised.1);
    stack.clips.insert(3, covered.1);
    stack.forget_clip(3);
    assert!(stack.clips.contains_key(&2) && !stack.clips.contains_key(&3));
}
