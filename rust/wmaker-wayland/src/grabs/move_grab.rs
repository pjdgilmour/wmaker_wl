use crate::WindowMaker;
use smithay::{
    desktop::Window,
    input::pointer::{
        AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent,
        GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent,
        GestureSwipeEndEvent, GestureSwipeUpdateEvent, GrabStartData as PointerGrabStartData,
        MotionEvent, PointerGrab, PointerInnerHandle, RelativeMotionEvent,
    },
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Point, Rectangle},
    wayland::{compositor::with_states, shell::xdg::SurfaceCachedState},
};

type Rect = Rectangle<i32, Logical>;

pub struct Snapping {
    pub edge: i32,
    pub corner: i32,
    pub maximize: bool,
}

impl Snapping {
    fn preview(&self, output: Rect, area: Rect, pointer: Point<i32, Logical>) -> Option<Rect> {
        use snap_rs::port::{wm_snap_direction, wm_snap_rect, NONE};
        if !output.contains(pointer) || area.size.w < 2 || area.size.h < 2 {
            return None;
        }
        let local = pointer - output.loc;
        let direction = wm_snap_direction(
            local.x,
            local.y,
            output.size.w,
            output.size.h,
            self.edge,
            self.corner,
        );
        if direction == NONE {
            return None;
        }
        let r = wm_snap_rect(
            direction,
            area.loc.x,
            area.loc.y,
            area.size.w as u32,
            area.size.h as u32,
            self.maximize.into(),
        );
        Some(Rect::new(
            (r.x, r.y).into(),
            (r.width as i32, r.height as i32).into(),
        ))
    }
}

pub struct MoveSurfaceGrab {
    pub start_data: PointerGrabStartData<WindowMaker>,
    pub window: Window,
    pub initial_window_location: Point<i32, Logical>,
}

fn resist(
    requested: Rect,
    actual: Rect,
    delta: Point<i32, Logical>,
    area: Rect,
    neighbors: &[Rect],
    resistance: i32,
    attract: bool,
) -> Point<i32, Logical> {
    use resistance_rs::{port::wm_resist_axis, AxisEdges};
    let axis = |horizontal: bool| {
        let bounds = |r: Rect| {
            if horizontal {
                (r.loc.x, r.size.w, r.loc.y, r.loc.y + r.size.h)
            } else {
                (r.loc.y, r.size.h, r.loc.x, r.loc.x + r.size.w)
            }
        };
        let (start, len, _, _) = bounds(area);
        let (current, _, low, high) = bounds(actual);
        let (wanted, length, _, _) = bounds(requested);
        let change = if horizontal { delta.x } else { delta.y };
        let mut edges = AxisEdges {
            start_before: start,
            start_after: start + len + resistance,
            end_before: start - resistance,
            end_after: start + len,
        };
        for &r in neighbors {
            let (before, w, bottom, top) = bounds(r);
            if bottom >= high || top <= low {
                continue;
            }
            let after = before + w;
            if after <= current && (attract || (change < 0 && current <= after + 1)) {
                edges.start_before = edges.start_before.max(after);
            } else if after > current && attract {
                edges.start_after = edges.start_after.min(after);
            }
            if before >= current + length
                && (attract || (change > 0 && current + length >= before - 1))
            {
                edges.end_after = edges.end_after.min(before);
            } else if before < current + length && attract {
                edges.end_before = edges.end_before.max(before);
            }
        }
        wm_resist_axis(
            wanted,
            length,
            current,
            change,
            edges,
            resistance,
            attract.into(),
        )
    };
    (axis(true), axis(false)).into()
}

pub(crate) fn bounds(data: &WindowMaker, w: &Window) -> Option<Rect> {
    let r = data.space.element_geometry(w)?;
    if crate::frame::decorated(w.toplevel()?) {
        let mut frame = crate::frame::outer_rect(r);
        if crate::frame::shaded(w) {
            frame.size.h = r.loc.y - frame.loc.y;
        }
        Some(frame)
    } else {
        Some(r)
    }
}

// src/moveres.c doWindowMove keeps 20 pixels of each selected frame reachable.
fn group_delta(frame: Rect, screen: Rect, delta: Point<i32, Logical>) -> Point<i32, Logical> {
    let axis = |pos: i32, size: i32, start: i32, length: i32, offset: i32| {
        let target = pos + offset;
        if target + size < start + 20 {
            start + 20 - size - pos
        } else if target + 20 > start + length {
            start + length - 20 - pos
        } else {
            offset
        }
    };
    (
        axis(
            frame.loc.x,
            frame.size.w,
            screen.loc.x,
            screen.size.w,
            delta.x,
        ),
        axis(
            frame.loc.y,
            frame.size.h,
            screen.loc.y,
            screen.size.h,
            delta.y,
        ),
    )
        .into()
}

fn move_selection(data: &mut WindowMaker, delta: Point<i32, Logical>) {
    let Some(screen) = data.outputs_layout().reduce(Rect::merge) else {
        return;
    };
    // Smithay raises each mapped element. Replay the original order from
    // the first moved frame up so moving a group does not raise its peers.
    let stack: Vec<_> = data
        .space
        .elements()
        .skip_while(|w| !data.groups.selected(w))
        .cloned()
        .collect();
    for window in stack {
        if data.groups.selected(&window) {
            if let (Some(loc), Some(frame)) =
                (data.space.element_location(&window), bounds(data, &window))
            {
                data.space
                    .map_element(window, loc + group_delta(frame, screen, delta), false);
            }
        } else {
            data.space.raise_element(&window, false);
        }
    }
}

impl MoveSurfaceGrab {
    fn preview(&self, data: &WindowMaker, event: &MotionEvent) -> Option<Rect> {
        let snapping = data.preferences.snapping.as_ref()?;
        if data.classic || crate::frame::shaded(&self.window) {
            return None;
        }
        let output = data.output_at(event.location.to_i32_floor());
        let outer = snapping.preview(
            output,
            data.work_area(output),
            event.location.to_i32_floor(),
        )?;
        let top = self.window.toplevel()?;
        let size = if crate::frame::decorated(top) {
            crate::frame::client_rect(outer).size
        } else {
            outer.size
        };
        with_states(top.wl_surface(), |states| {
            let mut guard = states.cached_state.get::<SurfaceCachedState>();
            let state = guard.current();
            let min = state.min_size;
            let max = state.max_size;
            (size.w >= min.w
                && size.h >= min.h
                && (max.w == 0 || size.w <= max.w)
                && (max.h == 0 || size.h <= max.h))
                .then_some(outer)
        })
    }

    fn snap(&self, data: &mut WindowMaker, outer: Rect) {
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State;
        let Some(top) = self.window.toplevel() else {
            return;
        };
        if data.space.element_location(&self.window).is_none() {
            return;
        }
        let output = data.output_for(outer);
        if outer == data.work_area(output) {
            data.space
                .map_element(self.window.clone(), self.initial_window_location, false);
            data.expand_on(top, State::Maximized, true, Some(output));
        } else {
            let rect = if crate::frame::decorated(top) {
                crate::frame::client_rect(outer)
            } else {
                outer
            };
            data.space.map_element(self.window.clone(), rect.loc, true);
            top.with_pending_state(|s| s.size = Some(rect.size));
            top.send_pending_configure();
        }
    }
}

impl PointerGrab<WindowMaker> for MoveSurfaceGrab {
    fn motion(
        &mut self,
        data: &mut WindowMaker,
        handle: &mut PointerInnerHandle<'_, WindowMaker>,
        _focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &MotionEvent,
    ) {
        let step = event.location.to_i32_round() - handle.current_location().to_i32_round();
        handle.motion(data, None, event);
        data.snap_preview = self.preview(data, event);
        let delta = event.location - self.start_data.location;
        let mut location = (self.initial_window_location.to_f64() + delta).to_i32_round();
        if data.groups.selected(&self.window) {
            if let Some(current) = data.space.element_location(&self.window) {
                move_selection(data, location - current);
            }
            return;
        }
        let r = data.preferences.resistance;
        if r > 0 && !data.classic {
            let Some(frame) = bounds(data, &self.window) else {
                return;
            };
            let offset = self
                .window
                .toplevel()
                .filter(|t| crate::frame::decorated(t))
                .map_or(Point::default(), |_| {
                    crate::frame::client_rect(frame).loc - frame.loc
                });
            let neighbors: Vec<_> = data
                .space
                .elements()
                .filter(|w| **w != self.window && crate::frame::shown(w))
                .filter_map(|w| bounds(data, w))
                .collect();
            location = resist(
                Rect::new(location - offset, frame.size),
                frame,
                step,
                data.work_area(data.output_at(event.location.to_i32_floor())),
                &neighbors,
                r,
                data.preferences.attraction,
            ) + offset;
        }
        data.space.map_element(self.window.clone(), location, true);
        crate::stacking::restack(&mut data.space);
    }

    fn relative_motion(
        &mut self,
        data: &mut WindowMaker,
        handle: &mut PointerInnerHandle<'_, WindowMaker>,
        focus: Option<(WlSurface, Point<f64, Logical>)>,
        event: &RelativeMotionEvent,
    ) {
        handle.relative_motion(data, focus, event);
    }

    fn button(
        &mut self,
        data: &mut WindowMaker,
        handle: &mut PointerInnerHandle<'_, WindowMaker>,
        event: &ButtonEvent,
    ) {
        handle.button(data, event);

        if !handle.current_pressed().contains(&self.start_data.button) {
            if let Some(rect) = data.snap_preview.take() {
                self.snap(data, rect);
                crate::stacking::restack(&mut data.space);
            }
            handle.unset_grab(self, data, event.serial, event.time, true);
        }
    }

    fn axis(
        &mut self,
        data: &mut WindowMaker,
        handle: &mut PointerInnerHandle<'_, WindowMaker>,
        details: AxisFrame,
    ) {
        handle.axis(data, details)
    }

    fn frame(&mut self, data: &mut WindowMaker, handle: &mut PointerInnerHandle<'_, WindowMaker>) {
        handle.frame(data);
    }

    fn gesture_swipe_begin(
        &mut self,
        data: &mut WindowMaker,
        handle: &mut PointerInnerHandle<'_, WindowMaker>,
        event: &GestureSwipeBeginEvent,
    ) {
        handle.gesture_swipe_begin(data, event)
    }

    fn gesture_swipe_update(
        &mut self,
        data: &mut WindowMaker,
        handle: &mut PointerInnerHandle<'_, WindowMaker>,
        event: &GestureSwipeUpdateEvent,
    ) {
        handle.gesture_swipe_update(data, event)
    }

    fn gesture_swipe_end(
        &mut self,
        data: &mut WindowMaker,
        handle: &mut PointerInnerHandle<'_, WindowMaker>,
        event: &GestureSwipeEndEvent,
    ) {
        handle.gesture_swipe_end(data, event)
    }

    fn gesture_pinch_begin(
        &mut self,
        data: &mut WindowMaker,
        handle: &mut PointerInnerHandle<'_, WindowMaker>,
        event: &GesturePinchBeginEvent,
    ) {
        handle.gesture_pinch_begin(data, event)
    }

    fn gesture_pinch_update(
        &mut self,
        data: &mut WindowMaker,
        handle: &mut PointerInnerHandle<'_, WindowMaker>,
        event: &GesturePinchUpdateEvent,
    ) {
        handle.gesture_pinch_update(data, event)
    }

    fn gesture_pinch_end(
        &mut self,
        data: &mut WindowMaker,
        handle: &mut PointerInnerHandle<'_, WindowMaker>,
        event: &GesturePinchEndEvent,
    ) {
        handle.gesture_pinch_end(data, event)
    }

    fn gesture_hold_begin(
        &mut self,
        data: &mut WindowMaker,
        handle: &mut PointerInnerHandle<'_, WindowMaker>,
        event: &GestureHoldBeginEvent,
    ) {
        handle.gesture_hold_begin(data, event)
    }

    fn gesture_hold_end(
        &mut self,
        data: &mut WindowMaker,
        handle: &mut PointerInnerHandle<'_, WindowMaker>,
        event: &GestureHoldEndEvent,
    ) {
        handle.gesture_hold_end(data, event)
    }

    fn start_data(&self) -> &PointerGrabStartData<WindowMaker> {
        &self.start_data
    }

    fn unset(&mut self, data: &mut WindowMaker) {
        data.snap_preview = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grouped_drag_clamps_each_frame_against_the_whole_screen() {
        let screen = Rect::new((-640, 0).into(), (1280, 480).into());
        let frame = Rect::new((40, 60).into(), (100, 80).into());
        let moved = |dx, dy| frame.loc + group_delta(frame, screen, (dx, dy).into());
        assert_eq!(moved(-100, 20), (-60, 80).into());
        assert_eq!(moved(-1000, -200), (-720, -60).into());
        assert_eq!(moved(1000, 500), (620, 460).into());
    }
    #[test]
    fn resistance_respects_dock_and_neighbor_span() {
        let area = Rect::new((64, 0).into(), (640, 480).into());
        let rect = |x, y| Rect::new((x, y).into(), (100, 100).into());
        assert_eq!(
            resist(
                rect(53, 50),
                rect(65, 50),
                (-12, 0).into(),
                area,
                &[],
                20,
                false
            )
            .x,
            64
        );
        assert_eq!(
            resist(
                rect(208, 50),
                rect(216, 50),
                (-8, 0).into(),
                area,
                &[rect(100, 50)],
                20,
                true
            )
            .x,
            200
        );
        assert_eq!(
            resist(
                rect(208, 50),
                rect(216, 50),
                (-8, 0).into(),
                area,
                &[rect(100, 160)],
                20,
                true
            )
            .x,
            208
        );
    }
    #[test]
    fn snap_detects_screen_edges_but_reserves_the_dock() {
        let output = Rect::from_size((1280, 720).into());
        let area = Rect::new((64, 0).into(), (1216, 720).into());
        let s = Snapping {
            edge: 1,
            corner: 10,
            maximize: true,
        };
        assert_eq!(
            s.preview(output, area, (0, 20).into()),
            Some(Rect::new((64, 0).into(), (608, 720).into()))
        );
        assert_eq!(s.preview(output, area, (64, 20).into()), None);
        assert_eq!(
            s.preview(output, area, (1279, 719).into()),
            Some(Rect::new((672, 360).into(), (608, 360).into()))
        );
        assert_eq!(s.preview(output, area, (640, 0).into()), Some(area));
    }
}
