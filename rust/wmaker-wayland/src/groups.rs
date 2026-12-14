// SPDX-License-Identifier: GPL-2.0-or-later
//! src/actions.c wSelectWindow and src/event.c WKBD_WINDOW1..10.
//! The selection and the ten shortcut lists are ordered independently.
use crate::{frame, WindowMaker};
use smithay::{
    desktop::Window,
    utils::{Logical, Point, Rectangle, Serial},
};
use std::time::{Duration, Instant};

type Pos = Point<i32, Logical>;
type Rect = Rectangle<i32, Logical>;

fn drag_rect(a: Pos, b: Pos) -> Rect {
    Rect::new(
        (a.x.min(b.x), a.y.min(b.y)).into(),
        ((a.x - b.x).abs(), (a.y - b.y).abs()).into(),
    )
}

pub struct Groups<W = Window> {
    selection: Vec<W>,
    shortcuts: [Vec<W>; 10],
    flash: Option<(W, Instant)>,
    origin: Option<Pos>,
    icons: Vec<(W, Instant, Option<i32>)>,
}

impl<W> Default for Groups<W> {
    fn default() -> Self {
        Self {
            selection: Vec::new(),
            shortcuts: Default::default(),
            flash: None,
            origin: None,
            icons: Vec::new(),
        }
    }
}

impl<W: Clone + PartialEq> Groups<W> {
    pub fn occupied(&self, slot: usize) -> bool {
        self.shortcuts
            .get(slot)
            .is_some_and(|list| !list.is_empty())
    }

    pub fn start_rectangle(&mut self, origin: Pos) {
        self.clear();
        self.origin = Some(origin);
    }

    pub fn selecting(&self) -> bool {
        self.origin.is_some()
    }

    pub fn rectangle(&self, end: Pos) -> Option<Rect> {
        self.origin.map(|origin| drag_rect(origin, end))
    }

    pub fn selected(&self, window: &W) -> bool {
        self.selection.contains(window)
    }

    pub fn border_selected(&self, window: &W) -> bool {
        self.selected(window) ^ self.flash.as_ref().is_some_and(|(w, _)| w == window)
    }

    pub fn finish_flash(&mut self, now: Instant) -> bool {
        self.flash
            .take_if(|(_, deadline)| now >= *deadline)
            .is_some()
    }

    fn toggle(&mut self, window: &W) {
        if self.selected(window) {
            self.deselect(window);
        } else {
            self.selection.push(window.clone());
        }
    }

    pub fn deselect(&mut self, window: &W) {
        self.selection.retain(|w| w != window);
        self.icons.retain(|(w, _, _)| w != window);
    }

    pub fn clear(&mut self) {
        self.selection.clear();
        self.icons.clear();
        self.flash = None;
        self.origin = None;
    }

    pub fn begin_move(&mut self, window: &W) {
        if !self.selected(window) {
            self.clear();
        }
    }

    // src/icon.c wIconSelect schedules the first cycle after 10 ms,
    // then decrements the offset every COLOR_CYCLE_DELAY (200 ms).
    pub fn tick_icons(&mut self, now: Instant, disabled: bool, mini: impl Fn(&W) -> bool) -> bool {
        self.icons.retain(|(w, _, _)| mini(w));
        for w in &self.selection {
            if mini(w) && !self.icons.iter().any(|(item, _, _)| item == w) {
                self.icons.push((w.clone(), now, None));
            }
        }
        let mut changed = false;
        for (_, start, phase) in &mut self.icons {
            let ms = now.duration_since(*start).as_millis();
            let next = if disabled {
                Some(0)
            } else if ms < 10 {
                None
            } else {
                Some(7 - (((ms - 10) / 200) % 8) as i32)
            };
            changed |= *phase != next;
            *phase = next;
        }
        changed
    }

    pub fn icon_phase(&self, window: &W) -> Option<i32> {
        self.icons.iter().find(|(w, _, _)| w == window)?.2
    }

    pub fn remove(&mut self, window: &W) {
        self.deselect(window);
        self.flash.take_if(|(w, _)| w == window);
        for list in &mut self.shortcuts {
            list.retain(|w| w != window);
        }
    }

    pub fn mask(&self, window: &W) -> u16 {
        let mut mask = 0;
        for (i, list) in self.shortcuts.iter().enumerate() {
            if list.contains(window) {
                mask |= 1 << i;
            }
        }
        mask
    }

    pub fn restore(&mut self, window: &W, mask: u16) {
        for (i, list) in self.shortcuts.iter_mut().enumerate() {
            if mask & (1 << i) != 0 && !list.contains(window) {
                list.push(window.clone());
            }
        }
    }

    fn assign(&mut self, slot: usize, window: &W, now: Instant) {
        let Some(list) = self.shortcuts.get_mut(slot) else {
            return;
        };
        if self.selection.contains(window) {
            list.clone_from(&self.selection);
        } else {
            list.clear();
            list.push(window.clone());
        }
        // wSelectWindow toggles twice, moving a selected window to the tail.
        // Show the temporary border without blocking the compositor for 3 ms.
        self.toggle(window);
        self.toggle(window);
        self.flash = Some((window.clone(), now + Duration::from_micros(3000)));
    }

    fn recall(&mut self, slot: usize) -> Option<Vec<W>> {
        let list = self.shortcuts.get_mut(slot).filter(|l| !l.is_empty())?;
        // WM_ETARETI_ARRAY visits the last window first. Raise the first
        // window last, then rotate that entry to the end for the next press.
        let windows = list.iter().rev().cloned().collect();
        list.rotate_left(1);
        self.clear();
        Some(windows)
    }
}

impl WindowMaker {
    // src/moveres.c selectWindowsInside walks from the focused window
    // backwards and requires the entire visible frame to fit.
    pub fn end_rectangle(&mut self, pos: Pos) {
        let Some(rect) = self.groups.rectangle(pos) else {
            return;
        };
        self.groups.origin = None;
        self.groups.selection = self
            .space
            .elements()
            .rev()
            .filter(|w| frame::shown(w))
            .filter(|w| {
                crate::grabs::move_grab::bounds(self, w)
                    .is_some_and(|frame| rect.contains_rect(frame))
            })
            .cloned()
            .collect();
        self.groups
            .selection
            .sort_by_key(|w| std::cmp::Reverse(crate::desktop::last_focus(w)));
        self.needs_redraw = true;
    }

    pub fn toggle_selection(&mut self, window: &Window) {
        self.groups.toggle(window);
        self.needs_redraw = true;
    }

    pub fn assign_shortcut(&mut self, slot: usize, window: &Window) {
        self.groups.assign(slot, window, Instant::now());
        self.needs_redraw = true;
    }

    pub fn window_shortcut(
        &mut self,
        slot: usize,
        focused: Option<Window>,
        serial: Serial,
        time: u32,
    ) {
        let Some(windows) = self.groups.recall(slot) else {
            if let Some(window) = focused.filter(frame::shown) {
                self.assign_shortcut(slot, &window);
            }
            return;
        };
        let multiple = windows.len() > 1;
        for window in windows {
            if let Some(i) = self
                .inactive
                .iter()
                .position(|s| s.element_location(&window).is_some())
            {
                if multiple {
                    self.bring_to_current(&window, i);
                } else {
                    self.switch_workspace(i, serial, time);
                }
            }
            frame::set_shaded(&window, false);
            self.focus(Some(window.clone()), serial);
            if multiple {
                self.groups.selection.push(window);
            }
        }
        self.needs_redraw = true;
    }

    // src/workspace.c wWorkspaceForceChange moves selected windows with
    // the user, retaining their stacking order and miniaturized state.
    pub fn carry_selection(&mut self) {
        let from = self.last_workspace;
        let windows: Vec<_> = self.inactive[from]
            .elements()
            .filter(|w| self.groups.selected(w) || crate::stacking::omnipresent(w))
            .cloned()
            .collect();
        for window in windows {
            let Some(loc) = self.inactive[from].element_location(&window) else {
                continue;
            };
            self.inactive[from].unmap_elem(&window);
            if self.release_icon(&window, &self.inactive[from]) {
                self.place_icon(&window, &self.space, self.output_rect());
            }
            self.space.map_element(window, loc, false);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn selected_icons_start_after_ten_ms_and_cycle_every_two_hundred_ms() {
        let mut groups = Groups::default();
        groups.toggle(&5);
        groups.toggle(&6);
        let now = Instant::now();
        for (ms, phase) in [
            (0, None),
            (9, None),
            (10, Some(7)),
            (209, Some(7)),
            (210, Some(6)),
            (1610, Some(7)),
        ] {
            groups.tick_icons(now + Duration::from_millis(ms), false, |&w| w == 5);
            assert_eq!(groups.icon_phase(&5), phase);
            assert_eq!(groups.icon_phase(&6), None);
        }
        assert!(groups.tick_icons(now + Duration::from_secs(2), true, |_| true));
        assert_eq!(groups.icon_phase(&5), Some(0));
        assert!(!groups.tick_icons(now + Duration::from_secs(3), true, |_| true));
        groups.deselect(&5);
        assert_eq!(groups.icon_phase(&5), None);
    }

    use super::*;

    #[test]
    fn shortcut_copies_selection_then_cycles_in_original_order() {
        let mut groups = Groups::default();
        for n in [7, 5, 2] {
            groups.toggle(&n);
        }
        let now = Instant::now();
        groups.assign(9, &5, now);
        assert!(groups.occupied(9));
        assert!(!groups.occupied(8));
        assert_eq!(groups.selection, [7, 2, 5]);
        assert!(!groups.border_selected(&5));
        assert!(!groups.finish_flash(now + Duration::from_micros(2999)));
        assert!(groups.finish_flash(now + Duration::from_micros(3000)));
        assert!(groups.border_selected(&5));
        assert_eq!(groups.recall(9), Some(vec![2, 5, 7]));
        assert!(groups.selection.is_empty());
        assert_eq!(groups.recall(9), Some(vec![7, 2, 5]));
        assert_eq!(groups.recall(9), Some(vec![5, 7, 2]));
        assert_eq!(groups.recall(9), Some(vec![2, 5, 7]));
    }

    #[test]
    fn unselected_target_replaces_only_its_slot_and_removal_releases_it() {
        let mut groups = Groups::default();
        groups.toggle(&3);
        groups.assign(0, &3, Instant::now());
        groups.assign(2, &3, Instant::now());
        groups.assign(0, &4, Instant::now());
        assert_eq!(groups.selection, [3]);
        assert_eq!(groups.mask(&3), 4);
        assert_eq!(groups.mask(&4), 1);
        assert_eq!(groups.recall(0), Some(vec![4]));
        groups.remove(&4);
        assert_eq!(groups.recall(0), None);
        assert_eq!(groups.recall(2), Some(vec![3]));
    }

    #[test]
    fn moving_an_unselected_window_clears_selection_but_keeps_shortcuts() {
        let mut groups = Groups::default();
        groups.toggle(&4);
        groups.toggle(&7);
        groups.assign(1, &7, Instant::now());
        groups.begin_move(&4);
        assert_eq!(groups.selection, [4, 7]);
        groups.begin_move(&1);
        assert!(groups.selection.is_empty());
        assert_eq!(groups.recall(1), Some(vec![7, 4]));
    }

    #[test]
    fn session_masks_restore_membership_without_selecting_or_duplicating() {
        let mut groups = Groups::default();
        groups.restore(&1, 0xffff);
        groups.restore(&2, 513);
        groups.restore(&2, 513);
        assert_eq!(groups.mask(&1), 1023);
        assert_eq!(groups.mask(&2), 513);
        assert!(!groups.selected(&1));
        assert_eq!(groups.recall(9), Some(vec![2, 1]));
        groups.remove(&1);
        assert_eq!(groups.recall(9), Some(vec![2]));
        assert_eq!(groups.recall(0), Some(vec![2]));
        assert_eq!(groups.recall(8), None);
    }
}
#[test]
fn rectangle_works_in_both_directions_and_excludes_partial_windows() {
    let a = (-30, 10).into();
    let b = (100, 40).into();
    let area = drag_rect(a, b);
    assert_eq!(area, drag_rect(b, a));
    assert!(area.contains_rect(Rect::new(a, (130, 30).into())));
    assert!(!area.contains_rect(Rect::new(a, (131, 30).into())));
    assert!(!area.contains_rect(Rect::new((-31, 11).into(), (40, 20).into())));
}
