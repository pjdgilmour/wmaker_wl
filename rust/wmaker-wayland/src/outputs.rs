//! Top-aligned horizontal layout shared by KMS and the virtual backend.
use crate::{frame, handlers::xdg_shell, WindowMaker};
use smithay::{
    desktop::Window,
    reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State,
    utils::{Logical, Point, Rectangle},
};
type Rect = Rectangle<i32, Logical>;

// src/event.c warpPointerToNextMonitor uses the center of the next
// head in enumeration order, wrapping at the end of the list.
pub fn next_monitor(outputs: &[Rect], pos: Point<i32, Logical>) -> Option<Point<i32, Logical>> {
    if outputs.len() < 2 {
        return None;
    }
    let i = outputs.iter().position(|r| r.contains(pos)).unwrap_or(0);
    let r = outputs[(i + 1) % outputs.len()];
    Some((r.loc.x + r.size.w / 2, r.loc.y + r.size.h / 2).into())
}
fn at_x(outputs: impl Iterator<Item = Rect>, x: i32) -> Rect {
    // Choose by horizontal distance so the pointer can cross to a shorter screen.
    outputs
        .min_by_key(|r| x.abs_diff(x.clamp(r.loc.x, r.loc.x + r.size.w - 1)))
        .unwrap_or_default()
}

pub fn best_output(outputs: impl Iterator<Item = Rect>, rect: Rect) -> Option<Rect> {
    let mut best = None;
    let mut area = 0;
    for r in outputs {
        if let Some(intersection) = r.intersection(rect) {
            let pixels = i64::from(intersection.size.w) * i64::from(intersection.size.h);
            if pixels > area {
                area = pixels;
                best = Some(r);
            }
        }
    }
    best
}

fn relocate(mut rect: Rect, from: Rect, to: Rect, decorated: bool) -> Rect {
    if decorated {
        rect.loc = frame::outer_rect(rect).loc;
    }
    rect.loc += to.loc - from.loc;
    crate::restore::fit(rect, to, decorated)
}

// Preserve the fraction of the free space on each side of a window.
// A centered window stays centered and an edge-aligned window stays put.
fn rescale_window(rect: Rect, from: Rect, to: Rect, framed: bool) -> Rect {
    let mut outer = if framed {
        frame::outer_rect(rect)
    } else {
        rect
    };
    let project = |offset: i32, old: i32, new: i32, length: i32| {
        if old <= length {
            return (new - length).max(0) / 2;
        }
        let ratio = (f64::from(offset) / f64::from(old - length)).clamp(0., 1.);
        (ratio * f64::from((new - length).max(0))).round() as i32
    };
    outer.loc = to.loc
        + Point::from((
            project(
                outer.loc.x - from.loc.x,
                from.size.w,
                to.size.w,
                outer.size.w,
            ),
            project(
                outer.loc.y - from.loc.y,
                from.size.h,
                to.size.h,
                outer.size.h,
            ),
        ));
    crate::restore::fit(Rect::new(outer.loc, rect.size), to, framed)
}

impl WindowMaker {
    // Space rounds outwards. Match xdg-output's nearest integer for desktop
    // geometry, so adjacent fractional outputs share a single boundary.
    pub fn logical_output(&self, output: &smithay::output::Output) -> Option<Rect> {
        let mut r = self.space.output_geometry(output)?;
        r.size = output
            .current_transform()
            .transform_size(output.current_mode()?.size)
            .to_f64()
            .to_logical(output.current_scale().fractional_scale())
            .to_i32_round();
        Some(r)
    }

    pub fn rescale_outputs(&mut self, previous: f64) {
        let scale = self.preferences.scale;
        let old: Vec<_> = self.outputs_layout().collect();
        let old_work: Vec<_> = old.iter().map(|&r| self.work_area(r)).collect();
        let outputs: Vec<_> = self.space.outputs().cloned().collect();
        let mut x = 0;
        for output in outputs {
            let origin = (x, 0);
            output.change_current_state(
                None,
                None,
                Some(smithay::output::Scale::Fractional(scale)),
                Some(origin.into()),
            );
            self.space.map_output(&output, origin);
            if let Some(r) = self.logical_output(&output) {
                x += r.size.w;
            }
        }
        for surface in self.surfaces.values() {
            self.send_scale(surface);
        }
        let areas: Vec<_> = self
            .outputs_layout()
            .map(|r| (r, self.work_area(r)))
            .collect();
        if old.is_empty() || old.len() != areas.len() {
            return;
        }
        // Resolve the old monitor first. A large window on an output that
        // shrinks may otherwise end up on the wrong side of the seam.
        for space in std::iter::once(&mut self.space).chain(&mut self.inactive) {
            let windows: Vec<_> = space.elements().cloned().collect();
            for window in windows {
                let Some(rect) = space.element_geometry(&window) else {
                    continue;
                };
                let top = window.toplevel().unwrap();
                let expanded = xdg_shell::expanded(top);
                if !expanded && !crate::desktop::mapped(&window) {
                    continue;
                }
                let index = |r| {
                    let from = best_output(old.iter().copied(), r);
                    old.iter().position(|a| Some(*a) == from).unwrap_or(0)
                };
                let framed = crate::handlers::decoration::server_frame(top);
                let fit = |r| {
                    let i = index(r);
                    rescale_window(r, old_work[i], areas[i].1, framed)
                };
                if expanded {
                    if let Some(normal) = xdg_shell::normal_geometry(&window) {
                        xdg_shell::set_normal_geometry(&window, fit(normal));
                    }
                    // output_resized configures the new fullscreen/work area next.
                    space.map_element(window, areas[index(rect)].0.loc, false);
                } else {
                    let moved = fit(rect);
                    if moved.size != rect.size {
                        top.with_pending_state(|s| s.size = Some(moved.size));
                        top.send_pending_configure();
                    }
                    space.map_element(window, moved.loc, false);
                }
            }
            crate::stacking::restack(space);
        }
        let pos = self.seat.get_pointer().unwrap().current_location();
        self.pointer_motion(
            pos.upscale(previous / scale),
            self.start_time.elapsed().as_millis() as u32,
        );
    }

    pub fn outputs_layout(&self) -> impl Iterator<Item = Rect> + '_ {
        self.space
            .outputs()
            .filter_map(|o| self.logical_output(o))
            .filter(|r| r.size.w > 0 && r.size.h > 0)
    }
    pub fn output_at(&self, pos: Point<i32, Logical>) -> Rect {
        at_x(self.outputs_layout(), pos.x)
    }
    pub fn pointer_output(&self) -> Rect {
        self.output_at(
            self.seat
                .get_pointer()
                .unwrap()
                .current_location()
                .to_i32_floor(),
        )
    }
    pub fn output_for(&self, rect: Rect) -> Rect {
        best_output(self.outputs_layout(), rect).unwrap_or_else(|| self.pointer_output())
    }
    pub fn move_to_monitor(&mut self, window: Window, right: bool) {
        let Some(rect) = self.space.element_geometry(&window) else {
            return;
        };
        let outputs: Vec<_> = self.outputs_layout().collect();
        let from = self.output_for(rect);
        let Some(index) = outputs.iter().position(|&r| r == from) else {
            return;
        };
        let next = if right {
            index + 1
        } else {
            index + outputs.len() - 1
        };
        let to = outputs[next % outputs.len()];
        if from == to {
            return;
        }
        let top = window.toplevel().unwrap();
        let framed = crate::handlers::decoration::server_frame(top);
        let translate = |r| relocate(r, self.work_area(from), self.work_area(to), framed);
        let flag = top.with_pending_state(|s| {
            [State::Fullscreen, State::Maximized]
                .into_iter()
                .find(|&flag| s.states.contains(flag))
        });
        if let Some(flag) = flag {
            if let Some(normal) = xdg_shell::normal_geometry(&window) {
                xdg_shell::set_normal_geometry(&window, translate(normal));
            }
            self.expand_on(top, flag, true, Some(to));
        } else {
            let moved = translate(rect);
            if moved.size != rect.size {
                top.with_pending_state(|s| s.size = Some(moved.size));
                top.send_pending_configure();
            }
            self.space.map_element(window, moved.loc, true);
            crate::stacking::restack(&mut self.space);
        }
        self.needs_redraw = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn screen_switch_wraps_and_rounds_down_at_the_center() {
        let screens = [
            Rect::new((-81, 0).into(), (81, 53).into()),
            Rect::new((0, 0).into(), (121, 99).into()),
        ];
        assert_eq!(
            next_monitor(&screens, (-1, 2).into()),
            Some((60, 49).into())
        );
        assert_eq!(
            next_monitor(&screens, (0, 2).into()),
            Some((-41, 26).into())
        );
        assert_eq!(
            next_monitor(&screens, (0, 120).into()),
            Some((60, 49).into())
        );
        assert!(next_monitor(&screens[..1], (0, 0).into()).is_none());
    }
    fn screens() -> [Rect; 2] {
        [
            Rect::from_size((1280, 720).into()),
            Rect::new((1280, 0).into(), (800, 600).into()),
        ]
    }
    #[test]
    fn centered_and_anchored_windows_survive_scale_changes() {
        let [a, b] = screens();
        let rect = Rect::new((480, 240).into(), (320, 240).into());
        assert_eq!(
            rescale_window(rect, a, b, false).loc,
            Point::from((1520, 180))
        );
        let corner = Rect::new((960, 480).into(), rect.size);
        assert_eq!(
            rescale_window(corner, a, b, false).loc,
            Point::from((1760, 360))
        );
        assert_eq!(frame::outer_rect(rescale_window(a, a, b, true)), b);
    }
    #[test]
    fn horizontal_boundary_and_gaps() {
        for (x, index) in [(-3, 0), (1279, 0), (1280, 1), (2100, 1)] {
            assert_eq!(at_x(screens().into_iter(), x), screens()[index]);
        }
    }
    #[test]
    fn straddling_windows_use_most_visible_pixels() {
        let best = |x, y| {
            best_output(
                screens().into_iter(),
                Rect::new((x, y).into(), (100, 100).into()),
            )
        };
        assert_eq!(best(1230, 0), Some(screens()[0]));
        assert_eq!(best(1231, 0), Some(screens()[1]));
        assert_eq!(best(1231, 599), Some(screens()[0]));
        assert_eq!(best(2200, 0), None);
    }
    #[test]
    fn move_preserves_offset_and_constrains_frame() {
        let [a, b] = screens();
        let r = Rect::new((15, 45).into(), (320, 240).into());
        assert_eq!(relocate(relocate(r, a, b, true), b, a, true), r);
        assert_eq!(frame::outer_rect(relocate(a, a, b, true)), b);
    }
    #[test]
    fn rejects_invalid_virtual_modes_before_allocating() {
        for layout in [
            "",
            "80x",
            "0x100",
            "80x80,",
            "8192x8192",
            "480x-1",
            &"80x80,".repeat(9),
        ] {
            assert!(crate::software::virtual_outputs(layout).is_err());
        }
        assert_eq!(
            crate::software::virtual_outputs("1280x720,800x600")
                .unwrap()
                .len(),
            2
        );
    }
}
