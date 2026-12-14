//! Window management across outputs.
use std::cell::Cell;

use geometry_rs::port::calcIntersectionArea;
use smithay::{
    desktop::{Space, Window},
    input::pointer::MotionEvent,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, Rectangle, Serial, Size, SERIAL_COUNTER},
};

use crate::WindowMaker;
use wmaker_wayland::session::MAX_WORKSPACES;

type Rect = Rectangle<i32, Logical>;

/// Prefer the centre, then try free space along existing window edges.
fn place(output: Rect, size: Size<i32, Logical>, occupied: &[Rect]) -> Point<i32, Logical> {
    let max_x = output.loc.x + (output.size.w - size.w).max(0);
    let max_y = output.loc.y + (output.size.h - size.h).max(0);
    let centre = Point::from(((output.loc.x + max_x) / 2, (output.loc.y + max_y) / 2));
    let overlap = |pos: Point<i32, Logical>| -> i64 {
        occupied
            .iter()
            .map(|r| {
                i64::from(calcIntersectionArea(
                    pos.x, pos.y, size.w, size.h, r.loc.x, r.loc.y, r.size.w, r.size.h,
                ))
            })
            .sum()
    };
    let mut best = (overlap(centre), centre);
    if best.0 == 0 {
        return centre;
    }
    let mut xs = vec![output.loc.x, max_x];
    let mut ys = vec![output.loc.y, max_y];
    for rect in occupied {
        xs.extend([
            rect.loc.x.saturating_sub(size.w),
            rect.loc.x.saturating_add(rect.size.w),
        ]);
        ys.extend([
            rect.loc.y.saturating_sub(size.h),
            rect.loc.y.saturating_add(rect.size.h),
        ]);
    }
    xs.retain(|&x| (output.loc.x..=max_x).contains(&x));
    ys.retain(|&y| (output.loc.y..=max_y).contains(&y));
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    for y in ys {
        for &x in &xs {
            let point = Point::from((x, y));
            let area = overlap(point);
            if area == 0 {
                return point;
            }
            if area < best.0 {
                best = (area, point);
            }
        }
    }
    best.1
}

#[derive(Default)]
struct Mapped(Cell<bool>);

// Like cascadeWindow and randomPlaceWindow in src/placement.c,
// clip the requested origin to the working area of the selected output.
fn initial_position(
    area: Rect,
    size: Size<i32, Logical>,
    origin: Point<i32, Logical>,
    mode: &str,
    occupied: &[Rect],
    index: &mut i32,
) -> Point<i32, Logical> {
    let end =
        area.loc + Point::from(((area.size.w - size.w).max(0), (area.size.h - size.h).max(0)));
    let start = Point::from((
        origin.x.clamp(area.loc.x, end.x),
        origin.y.clamp(area.loc.y, end.y),
    ));
    let room = end - start;
    match mode {
        "cascade" => {
            let step = 25;
            if *index > room.x.min(room.y) / step {
                *index = 0;
            }
            let delta = *index * step;
            *index += 1;
            start + Point::from((delta, delta))
        }
        "random" => {
            start
                + Point::from((
                    rand::random_range(0..room.x.max(1)),
                    rand::random_range(0..room.y.max(1)),
                ))
        }
        "center" => place(area, size, &[]),
        _ => place(area, size, occupied),
    }
}

pub fn app_id(window: &Window) -> String {
    use smithay::wayland::{compositor::with_states, shell::xdg::XdgToplevelSurfaceData};
    window
        .toplevel()
        .and_then(|top| {
            with_states(top.wl_surface(), |s| {
                s.data_map
                    .get::<XdgToplevelSurfaceData>()?
                    .lock()
                    .ok()?
                    .app_id
                    .clone()
            })
        })
        .unwrap_or_default()
}

#[derive(Default)]
struct LastFocus(Cell<Option<std::time::Instant>>);

pub fn last_focus(w: &Window) -> Option<std::time::Instant> {
    w.user_data().get::<LastFocus>().and_then(|t| t.0.get())
}

pub fn mapped(window: &Window) -> bool {
    window
        .user_data()
        .get::<Mapped>()
        .is_some_and(|m| m.0.get())
}

pub fn window_for(space: &Space<Window>, surface: &WlSurface) -> Option<Window> {
    space
        .elements()
        .find(|w| w.toplevel().is_some_and(|t| t.wl_surface() == surface))
        .cloned()
}

// src/event.c groups the ten numbered shortcuts into rows. The next
// row can be incomplete: changing to it creates the missing workspaces,
// while sending a window only accepts an already existing destination.
struct Workspaces {
    current: usize,
    count: usize,
    advance: bool,
    cycle: bool,
}

impl Workspaces {
    fn layer(&self, forward: bool) -> Option<usize> {
        if forward {
            let row = self.current / 10 + 1;
            (row * 10 < self.count).then_some(self.current + 10)
        } else {
            self.current.checked_sub(10)
        }
    }

    fn number(&self, slot: usize) -> Option<usize> {
        if slot >= 10 {
            return None;
        }
        let target = self.current / 10 * 10 + slot;
        (self.advance || target < self.count).then_some(target)
    }

    fn relative(&self, forward: bool) -> Option<usize> {
        if !forward {
            self.current
                .checked_sub(1)
                .or_else(|| self.cycle.then_some(self.count - 1))
        } else if self.current + 1 < self.count || self.advance {
            Some((self.current + 1).min(MAX_WORKSPACES - 1))
        } else {
            self.cycle.then_some(0)
        }
    }
}

impl WindowMaker {
    fn workspaces(&self) -> Workspaces {
        Workspaces {
            current: self.workspace,
            count: self.inactive.len(),
            advance: self.preferences.advance_workspace,
            cycle: self.preferences.cycle_workspaces,
        }
    }

    pub fn workspace_layer(&self, forward: bool) -> Option<usize> {
        self.workspaces().layer(forward)
    }

    pub fn workspace_number(&self, slot: usize) -> Option<usize> {
        self.workspaces().number(slot)
    }

    pub fn relative_workspace(&self, forward: bool) -> Option<usize> {
        self.workspaces().relative(forward)
    }

    pub fn move_relative_workspace(&mut self, forward: bool) -> Option<usize> {
        let target = self.relative_workspace(forward)?;
        if target >= self.inactive.len() {
            // src/window.c wWindowChangeWorkspaceRelative passes the
            // destination index as the count to wWorkspaceMake.
            for _ in 0..target {
                if !self.new_workspace() {
                    break;
                }
            }
        }
        Some(target)
    }

    pub fn new_workspace(&mut self) -> bool {
        if self.inactive.len() >= MAX_WORKSPACES {
            return false;
        }
        self.inactive.push(Space::default());
        self.preferences
            .workspace_names
            .push(format!("Workspace {}", self.inactive.len()));
        self.needs_redraw = true;
        true
    }

    pub fn delete_last_workspace(&mut self, serial: Serial, time: u32) -> bool {
        let last = self.inactive.len() - 1;
        if last == 0 {
            return false;
        }
        let space = if last == self.workspace {
            &self.space
        } else {
            &self.inactive[last]
        };
        if space
            .elements()
            .any(|w| mapped(w) && !crate::stacking::omnipresent(w))
        {
            return false;
        }
        if last == self.workspace {
            self.switch_workspace(last - 1, serial, time);
        }
        self.shell.tile_stack.forget_clip(last);
        self.inactive.pop();
        self.preferences.workspace_names.pop();
        if self.last_workspace == last {
            self.last_workspace = 0;
        }
        self.needs_redraw = true;
        true
    }

    // Keep runtime workspaces and their windows when reloading WPrefs.
    pub fn sync_workspace_names(&self, names: &mut Vec<String>) {
        if names.len() < self.inactive.len() {
            names.extend_from_slice(&self.preferences.workspace_names[names.len()..]);
        } else {
            names.truncate(self.inactive.len());
        }
    }

    pub fn send_to_workspace(&mut self, window: &Window, target: usize, serial: Serial) {
        if target == self.workspace
            || target >= self.inactive.len()
            || crate::stacking::omnipresent(window)
        {
            return;
        }
        let Some(loc) = self.space.element_location(window) else {
            return;
        };
        self.groups.deselect(window);
        self.space.unmap_elem(window);
        if self.release_icon(window, &self.space) {
            self.place_icon(window, &self.inactive[target], self.output_rect());
        }
        window.set_activated(false);
        window.toplevel().unwrap().send_pending_configure();
        self.inactive[target].map_element(window.clone(), loc, false);
        crate::stacking::restack(&mut self.inactive[target]);
        self.focus_top(serial);
    }

    pub fn remove_toplevel(&mut self, surface: &WlSurface) {
        if let Some(window) = window_for(&self.space, surface) {
            self.groups.remove(&window);
            self.space.unmap_elem(&window);
            self.release_icon(&window, &self.space);
            self.focus_top(SERIAL_COUNTER.next_serial());
            return;
        }
        for i in 0..self.inactive.len() {
            if let Some(window) = window_for(&self.inactive[i], surface) {
                self.groups.remove(&window);
                self.inactive[i].unmap_elem(&window);
                self.release_icon(&window, &self.inactive[i]);
                break;
            }
        }
    }

    pub fn update_mapping(&mut self, window: &Window, visible: bool, buffered: bool) {
        window.user_data().insert_if_missing(Mapped::default);
        let previously = window
            .user_data()
            .get::<Mapped>()
            .unwrap()
            .0
            .replace(buffered);
        if buffered == previously {
            return;
        }
        if !buffered {
            self.groups.remove(window);
            crate::marks::set_label(window, None);
        }
        if !visible {
            if !buffered {
                if let Some(space) = self
                    .inactive
                    .iter()
                    .find(|s| s.element_location(window).is_some())
                {
                    self.release_icon(window, space);
                }
            }
            return;
        }
        let serial = SERIAL_COUNTER.next_serial();
        if !buffered {
            self.release_icon(window, &self.space);
            self.focus_top(serial);
            return;
        }
        let saved = if self.classic {
            None
        } else {
            self.saved_window(window)
        };
        if let Some(s) = &saved {
            self.groups.restore(window, s.shortcut_mask);
            crate::marks::set_label(window, s.mark.clone());
        }
        if self.space.outputs().next().is_some() {
            let expanded = crate::handlers::xdg_shell::expanded(window.toplevel().unwrap());
            let output = if expanded {
                self.output_at(self.space.element_location(window).unwrap_or_default())
            } else if let Some(state) = &saved {
                self.output_for(state.rect)
            } else {
                self.pointer_output()
            };
            let fullscreen=window.toplevel().unwrap().current_state().states.contains(
                smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State::Fullscreen
            );
            let head = output.loc;
            let output = if fullscreen {
                output
            } else {
                self.work_area(output)
            };
            let occupied: Vec<_> = self
                .space
                .elements()
                .filter(|w| *w != window && crate::frame::shown(w))
                .filter_map(|w| {
                    self.space.element_geometry(w).map(|r| {
                        if crate::frame::decorated(w.toplevel().unwrap()) {
                            let mut outer = crate::frame::outer_rect(r);
                            if crate::frame::shaded(w) {
                                outer.size.h = r.loc.y - outer.loc.y;
                            }
                            outer
                        } else {
                            r
                        }
                    })
                })
                .collect();
            let size = window.geometry().size;
            let decorated = crate::frame::decorated(window.toplevel().unwrap());
            let outer_size = if decorated {
                crate::frame::outer_rect(Rect::from_size(size)).size
            } else {
                size
            };
            let mode = if expanded || self.classic || saved.is_some() {
                "auto"
            } else {
                &self.preferences.placement
            };
            let initial = initial_position(
                output,
                outer_size,
                head + Point::from(self.preferences.place_origin),
                mode,
                &occupied,
                &mut self.cascade_index,
            );
            let location = if decorated {
                crate::frame::client_rect(Rect::new(initial, outer_size)).loc
            } else {
                initial
            };
            let top = window.toplevel().unwrap();
            let framed = crate::frame::decorated(top);
            let restore = saved
                .as_ref()
                .filter(|_| !expanded)
                .map(|s| crate::restore::fit(s.rect, output, framed));
            if !expanded && restore.is_none() && !self.classic {
                let limit = if framed {
                    crate::frame::client_rect(output)
                } else {
                    output
                };
                let fitted = Size::from((
                    size.w.min(limit.size.w).max(1),
                    size.h.min(limit.size.h).max(1),
                ));
                if fitted != size {
                    top.with_pending_state(|s| s.size = Some(fitted));
                    top.send_pending_configure();
                }
            }
            let location = if expanded {
                self.space.element_location(window).unwrap_or(location)
            } else {
                restore.map_or(location, |r| r.loc)
            };
            crate::stacking::move_in_level(window, false);
            self.space.map_element(window.clone(), location, true);
            if let (Some(state), Some(bounds)) = (&saved, restore) {
                if state.maximized{
                    self.expand(top,smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State::Maximized,true);
                    crate::handlers::xdg_shell::set_normal_geometry(window,bounds);
                }else if !top.current_state().states.contains(smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State::Maximized){
                    if bounds.size!=size {
                        top.with_pending_state(|s|s.size=Some(bounds.size));
                        top.send_pending_configure();
                    }
                    if framed && state.shaded {crate::frame::set_shaded(window,true)}
                }
            }
        }
        if !self.classic {
            let id = app_id(window);
            crate::stacking::initialize(&self.space, window, &self.preferences.icons, &id);
            crate::stacking::restack(&mut self.space);
            let target = saved.as_ref().map(|s| s.workspace).or_else(|| {
                self.preferences
                    .icons
                    .workspace(&id, &self.preferences.workspace_names)
            });
            let mini = saved.as_ref().map_or_else(
                || self.preferences.icons.flag(&id, "StartMiniaturized"),
                |s| s.mini,
            );
            if mini {
                self.miniaturize(window, serial);
            }
            if let Some(i) =
                target.filter(|&i| i != self.workspace && !crate::stacking::omnipresent(window))
            {
                self.send_to_workspace(window, i, serial);
                return;
            }
            if mini {
                return;
            }
            if !self.preferences.auto_focus
                && self
                    .space
                    .elements()
                    .any(|w| w != window && crate::frame::shown(w))
            {
                window.set_activated(false);
                window.toplevel().unwrap().send_pending_configure();
                return;
            }
        }
        self.focus(Some(window.clone()), serial);
    }

    pub fn focus(&mut self, window: Option<Window>, serial: Serial) {
        if let Some(w) = &window {
            w.user_data()
                .get_or_insert(LastFocus::default)
                .0
                .set(Some(std::time::Instant::now()));
            self.release_icon(w, &self.space);
            crate::stacking::move_in_level(w, false);
            self.space.raise_element(w, true);
            crate::stacking::restack(&mut self.space);
        } else {
            for w in self.space.elements() {
                w.set_activated(false);
            }
        }
        for w in self.space.elements().filter(|w| mapped(w)) {
            w.toplevel().unwrap().send_pending_configure();
        }
        let surface = window.and_then(|w| w.toplevel().map(|t| t.wl_surface().clone()));
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.set_focus(self, surface, serial);
        }
    }

    pub fn focus_top(&mut self, serial: Serial) {
        let window = self
            .space
            .elements()
            .rev()
            .find(|w| crate::frame::shown(w))
            .cloned();
        self.focus(window, serial);
    }

    // Like switchpanel.c, determine the active head from the pointer. A
    // workspace has its own stacking order, so compare focus times across
    // spaces to avoid alternating forever between two nonempty desktops.
    pub fn cycle_window(
        &mut self,
        forward: bool,
        current: Option<Window>,
        serial: Serial,
        time: u32,
    ) {
        let prefs = &self.preferences;
        let head = prefs.cycle_active_head_only.then(|| self.pointer_output());
        let mut candidates = Vec::new();
        for (index, inactive) in self.inactive.iter().enumerate() {
            let space = if index == self.workspace {
                &self.space
            } else if prefs.cycle_all_workspaces {
                inactive
            } else {
                continue;
            };
            for window in space.elements() {
                if Some(window) == current.as_ref()
                    || !mapped(window)
                    || (prefs.cycle_ignore_minimized && !crate::frame::shown(window))
                {
                    continue;
                }
                if let Some(head) = head {
                    if space.element_geometry(window).map(|r| self.output_for(r)) != Some(head) {
                        continue;
                    }
                }
                candidates.push((index, window.clone()));
            }
        }
        if prefs.cycle_all_workspaces {
            candidates.sort_by_key(|(_, w)| last_focus(w));
        }
        let selected = if forward {
            candidates.into_iter().next()
        } else {
            candidates.pop()
        };
        if let Some((workspace, window)) = selected {
            if workspace == self.workspace {
                self.focus(Some(window), serial);
            } else {
                self.activate_workspace(workspace, Some(window), serial, time);
            }
        }
    }

    pub fn switch_workspace(&mut self, target: usize, serial: Serial, time: u32) {
        self.activate_workspace(target, None, serial, time);
    }

    fn activate_workspace(
        &mut self,
        target: usize,
        focus: Option<Window>,
        serial: Serial,
        time: u32,
    ) {
        self.shell.menu = None;
        if target == self.workspace || target >= MAX_WORKSPACES {
            return;
        }
        while target >= self.inactive.len() {
            self.new_workspace();
        }
        let outputs: Vec<_> = self
            .space
            .outputs()
            .map(|o| (o.clone(), self.space.output_geometry(o).unwrap().loc))
            .collect();
        let focus = focus.or_else(|| {
            let surface = self.seat.get_keyboard()?.current_focus()?;
            window_for(&self.space, &surface).filter(|w| {
                (crate::stacking::omnipresent(w) || self.groups.selected(w))
                    && crate::frame::shown(w)
            })
        });
        self.focus(None, serial);
        for (output, _) in &outputs {
            self.space.unmap_output(output);
        }
        self.space.refresh();
        std::mem::swap(&mut self.space, &mut self.inactive[self.workspace]);
        std::mem::swap(&mut self.space, &mut self.inactive[target]);
        self.last_workspace = self.workspace;
        self.workspace = target;
        for (output, loc) in outputs {
            self.space.map_output(&output, loc);
        }
        self.carry_selection();
        crate::stacking::restack(&mut self.space);
        self.space.refresh();
        let focus = focus.or_else(|| {
            self.space
                .elements()
                .rev()
                .find(|w| {
                    crate::frame::shown(w)
                        && (!crate::stacking::omnipresent(w) || self.groups.selected(w))
                })
                .cloned()
        });
        if focus.is_some() {
            self.focus(focus, serial);
        } else {
            self.focus_top(serial);
        }
        if let Some(pointer) = self.seat.get_pointer() {
            let location = pointer.current_location();
            pointer.motion(
                self,
                self.surface_under(location),
                &MotionEvent {
                    location,
                    serial,
                    time,
                },
            );
            pointer.frame(self);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_layers_preserve_columns_and_allow_a_partial_last_row() {
        let mut ws = Workspaces {
            current: 8,
            count: 11,
            advance: false,
            cycle: false,
        };
        assert_eq!(ws.layer(true), Some(18));
        assert_eq!(ws.layer(false), None);
        ws.current = 10;
        assert_eq!(ws.layer(true), None);
        assert_eq!(ws.layer(false), Some(0));
        assert_eq!(ws.number(0), Some(10));
        assert_eq!(ws.number(1), None);
        ws.advance = true;
        assert_eq!(ws.number(9), Some(19));
        assert_eq!(ws.number(10), None);
    }

    #[test]
    fn workspace_advance_takes_precedence_over_wrapping_only_when_forward() {
        let mut ws = Workspaces {
            current: 0,
            count: 1,
            advance: false,
            cycle: false,
        };
        assert_eq!(ws.relative(false), None);
        assert_eq!(ws.relative(true), None);
        ws.count = 5;
        ws.cycle = true;
        assert_eq!(ws.relative(false), Some(4));
        ws.current = 4;
        assert_eq!(ws.relative(true), Some(0));
        ws.advance = true;
        assert_eq!(ws.relative(true), Some(5));
        ws.current = 99;
        ws.count = 100;
        assert_eq!(ws.relative(true), Some(99));
        assert_eq!(ws.layer(true), None);
        assert_eq!(ws.layer(false), Some(89));
    }

    #[test]
    fn centres_first_window_and_avoids_occupied_space() {
        let screen = Rect::new((0, 0).into(), (1200, 800).into());
        let size = (320, 200).into();
        let first = place(screen, size, &[]);
        assert_eq!(first, (440, 300).into());
        let occupied = Rect::new(first, size);
        let second = Rect::new(place(screen, size, &[occupied]), size);
        assert!(!second.overlaps(occupied));
    }
    #[test]
    fn placement_respects_origin_and_wraps_inside_the_head() {
        let area = Rect::new((960, 0).into(), (300, 220).into());
        let origin = (1024, 10).into();
        let mut index = 0;
        for expected in [(1024, 10), (1049, 35), (1024, 10)] {
            assert_eq!(
                initial_position(area, (200, 160).into(), origin, "cascade", &[], &mut index),
                expected.into()
            );
        }
        for _ in 0..32 {
            let pos = initial_position(area, (200, 160).into(), origin, "random", &[], &mut index);
            assert!((1024..1060).contains(&pos.x) && (10..60).contains(&pos.y));
        }
        assert_eq!(
            initial_position(area, (400, 260).into(), origin, "cascade", &[], &mut index),
            area.loc
        );
    }
    #[test]
    fn oversized_window_starts_on_output() {
        let screen = Rect::new((100, 70).into(), (640, 480).into());
        assert_eq!(place(screen, (800, 600).into(), &[]), screen.loc);
    }
}
