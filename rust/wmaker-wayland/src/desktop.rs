//! Window management for the nested output.
use std::cell::Cell;

use geometry_rs::port::calcIntersectionArea;
use smithay::{
    desktop::{Space, Window},
    input::pointer::MotionEvent,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, Rectangle, Serial, Size, SERIAL_COUNTER},
};

use crate::WindowMaker;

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

impl WindowMaker {
    pub fn update_mapping(&mut self, window: &Window, visible: bool, buffered: bool) {
        window.user_data().insert_if_missing(Mapped::default);
        let previously = window
            .user_data()
            .get::<Mapped>()
            .unwrap()
            .0
            .replace(buffered);
        if buffered == previously || !visible {
            return;
        }
        let serial = SERIAL_COUNTER.next_serial();
        if !buffered {
            crate::frame::restore(window);
            self.focus_top(serial);
            return;
        }
        let output = self
            .space
            .outputs()
            .next()
            .and_then(|o| self.space.output_geometry(o));
        if let Some(output) = output {
            let occupied: Vec<_> = self
                .space
                .elements()
                .filter(|w| *w != window && crate::frame::shown(w))
                .filter_map(|w| {
                    self.space.element_geometry(w).map(|r| {
                        if crate::frame::decorated(w.toplevel().unwrap()) {
                            crate::frame::outer_rect(r)
                        } else {
                            r
                        }
                    })
                })
                .collect();
            let obstacles = if self.preferences.center_windows {
                &[][..]
            } else {
                &occupied
            };
            let size = window.geometry().size;
            let location = if crate::frame::decorated(window.toplevel().unwrap()) {
                let outer_size = crate::frame::outer_rect(Rect::from_size(size)).size;
                crate::frame::client_rect(Rect::new(
                    place(output, outer_size, obstacles),
                    outer_size,
                ))
                .loc
            } else {
                place(output, size, obstacles)
            };
            self.space.map_element(window.clone(), location, true);
        }
        self.focus(Some(window.clone()), serial);
    }

    pub fn focus(&mut self, window: Option<Window>, serial: Serial) {
        if let Some(w) = &window {
            crate::frame::restore(w);
            self.space.raise_element(w, true);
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

    pub fn switch_workspace(&mut self, target: usize, serial: Serial, time: u32) {
        if target == self.workspace {
            return;
        }
        let output = self.space.outputs().next().cloned();
        self.focus(None, serial);
        if let Some(output) = &output {
            self.space.unmap_output(output);
        }
        self.space.refresh();
        std::mem::swap(&mut self.space, &mut self.inactive[self.workspace]);
        std::mem::swap(&mut self.space, &mut self.inactive[target]);
        self.workspace = target;
        if let Some(output) = &output {
            self.space.map_output(output, (0, 0));
        }
        self.space.refresh();
        self.focus_top(serial);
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
    fn oversized_window_starts_on_output() {
        let screen = Rect::new((100, 70).into(), (640, 480).into());
        assert_eq!(place(screen, (800, 600).into(), &[]), screen.loc);
    }
}
