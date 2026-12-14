use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent,
        KeyState, KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
    },
    input::{
        keyboard::{FilterResult, Keysym},
        pointer::{AxisFrame, ButtonEvent, MotionEvent},
    },
    utils::{Serial, SERIAL_COUNTER},
};

use crate::{shell::Action, state::WindowMaker};
use wmaker_wayland::shortcuts::Shortcut;

type Rect = smithay::utils::Rectangle<i32, smithay::utils::Logical>;
#[derive(Clone, Copy)]
struct PartialState {
    normal: Rect,
    target: Rect,
    action: Shortcut,
}
#[derive(Default)]
struct PartialGeometry(std::cell::Cell<Option<PartialState>>);

fn resize_axis(origin: i32, size: i32, old: i32, len: i32, mode: i32) -> (i32, i32) {
    match mode {
        -1 => (origin, (size / 2).max(1)),
        1 => (origin + size / 2, (size / 2).max(1)),
        2 => (old, len),
        _ => (origin, size),
    }
}

// src/actions.c find_Maximus_geometry: extend vertically first, then
// query horizontal obstructions using the new vertical span.
fn maximus_bounds(area: Rect, origin: Rect, obstacles: &[Rect], decoration: i32) -> Rect {
    use geometry_rs::port::calcIntersectionLength;
    let (mut left, mut top) = (area.loc.x, area.loc.y);
    let (mut right, mut bottom) = (left + area.size.w, top + area.size.h);
    for r in obstacles {
        if calcIntersectionLength(origin.loc.x, origin.size.w, r.loc.x, r.size.w) == 0 {
            continue;
        }
        let edge = r.loc.y + r.size.h;
        if edge < origin.loc.y && edge > top {
            top = edge + 1;
        }
        if origin.loc.y + origin.size.h < r.loc.y && r.loc.y < bottom {
            bottom = r.loc.y - 1;
        }
    }
    for r in obstacles {
        if calcIntersectionLength(top, bottom - top - decoration, r.loc.y, r.size.h) == 0 {
            continue;
        }
        let edge = r.loc.x + r.size.w;
        if edge < origin.loc.x && edge > left {
            left = edge + 1;
        }
        if origin.loc.x + origin.size.w < r.loc.x && r.loc.x < right {
            right = r.loc.x - 1;
        }
    }
    Rect::new(
        (left, top).into(),
        ((right - left).max(1), (bottom - top - 1).max(1)).into(),
    )
}

// Score from wSetFocusToDirection in src/actions.c.
fn direction_score(dx: i32, dy: i32, x: i32, y: i32) -> Option<i64> {
    let (dx, dy, x, y) = (i64::from(dx), i64::from(dy), i64::from(x), i64::from(y));
    let distance = dx * x + dy * y;
    let offset = (dx * y - dy * x).abs();
    (distance > 0).then_some(distance + offset + if offset > distance { 1_000_000 } else { 0 })
}

enum KeyAction {
    Mark(String),
    Menu(Keysym),
    Global(Vec<Shortcut>),
}

#[derive(Clone, Copy)]
enum WheelAction {
    Workspaces,
    Windows,
}

pub(crate) struct DesktopWheel {
    actions: [Option<WheelAction>; 2],
    last_time: u32,
    remainder: [f64; 2],
}

impl DesktopWheel {
    pub(crate) fn new(vertical: Option<&str>, horizontal: Option<&str>) -> Self {
        let actions = [vertical, horizontal].map(|s| {
            match s.unwrap_or_default().to_ascii_lowercase().as_str() {
                "switchworkspaces" => Some(WheelAction::Workspaces),
                "switchwindows" => Some(WheelAction::Windows),
                _ => None,
            }
        });
        Self {
            actions,
            last_time: 0,
            remainder: [0.; 2],
        }
    }

    // Accumulate high-resolution events into detents. Ignore jitter on the
    // weaker axis, and discard partial gestures after a pause or reversal.
    fn step(&mut self, time: u32, mut delta: [f64; 2]) -> Option<Shortcut> {
        if time.wrapping_sub(self.last_time) > 400 || delta == [0., 0.] {
            self.remainder = [0.; 2];
        }
        self.last_time = time;
        for (d, a) in delta.iter_mut().zip(self.actions) {
            if a.is_none() {
                *d = 0.;
            }
        }
        let axis = usize::from(delta[1].abs() > delta[0].abs());
        let action = self.actions[axis]?;
        let d = delta[axis];
        let total = &mut self.remainder[axis];
        if d * *total < 0. {
            *total = 0.;
        }
        *total += d;
        if total.abs() < 120. {
            return None;
        }
        *total %= 120.;
        // executeWheelAction in src/event.c maps wheel up and tilt right to next.
        let forward = if axis == 0 { d < 0. } else { d > 0. };
        Some(match action {
            WheelAction::Workspaces => Shortcut::Step(forward),
            WheelAction::Windows if forward => Shortcut::FocusNext,
            WheelAction::Windows => Shortcut::FocusPrev,
        })
    }
}

impl WindowMaker {
    pub fn process_input_event<I: InputBackend>(&mut self, event: InputEvent<I>) {
        match event {
            InputEvent::Keyboard { event, .. } => {
                let serial = SERIAL_COUNTER.next_serial();
                let time = Event::time_msec(&event);

                let code = event.key_code();
                let pressed = event.state() == KeyState::Pressed;
                let action = self
                    .seat
                    .get_keyboard()
                    .unwrap()
                    .input(
                        self,
                        code,
                        event.state(),
                        serial,
                        time,
                        |state, mods, key| {
                            if !pressed && state.intercepted.remove(&code) {
                                return FilterResult::Intercept(None);
                            }
                            #[cfg(feature = "drm")]
                            if pressed && mods.ctrl && mods.alt {
                                if let Some(session) = &mut state.session {
                                    use smithay::backend::session::Session;
                                    if let Some(sym) = key
                                        .raw_syms()
                                        .into_iter()
                                        .find(|k| (Keysym::F1..=Keysym::F12).contains(k))
                                    {
                                        let vt = 1 + (sym.raw() - Keysym::F1.raw()) as i32;
                                        if let Err(e) = session.change_vt(vt) {
                                            eprintln!("Cannot switch to VT {vt}: {e}");
                                        }
                                        state.intercepted.insert(code);
                                        return FilterResult::Intercept(None);
                                    }
                                }
                            }
                            if pressed
                                && mods.ctrl
                                && mods.alt
                                && key.modified_sym() == Keysym::BackSpace
                            {
                                state.loop_signal.stop();
                                return FilterResult::Intercept(None);
                            }
                            if !pressed
                                || state.classic
                                || state.seat.get_pointer().is_some_and(|p| p.is_grabbed())
                            {
                                return FilterResult::Forward;
                            }
                            let action = if state.mark_capture.is_some() {
                                state.intercepted.insert(code);
                                let label = key
                                    .raw_syms()
                                    .into_iter()
                                    .find_map(|k| crate::marks::canonical(mods, k));
                                return FilterResult::Intercept(label.map(KeyAction::Mark));
                            } else if state.shell.menu.is_some() {
                                // Editing shell prompts needs the actual typed symbol.
                                KeyAction::Menu(key.modified_sym())
                            } else {
                                // Base symbols keep Shift+Tab and Shift+digit on their
                                // physical keys, as with Window Maker's XGrabKey.
                                let Some(binding) = key
                                    .raw_syms()
                                    .into_iter()
                                    .find_map(|sym| state.preferences.shortcuts.lookup(mods, sym))
                                else {
                                    return FilterResult::Forward;
                                };
                                if matches!(binding.as_slice(), [Shortcut::Monitor(_)])
                                    && state.space.outputs().nth(1).is_none()
                                {
                                    return FilterResult::Forward;
                                }
                                KeyAction::Global(binding)
                            };
                            state.intercepted.insert(code);
                            FilterResult::Intercept(Some(action))
                        },
                    )
                    .flatten();
                match action {
                    Some(KeyAction::Mark(label)) => self.finish_mark(label, serial, time),
                    Some(KeyAction::Menu(sym)) => self.shell_key(sym, serial, time),
                    Some(KeyAction::Global(shortcuts)) => {
                        for key in shortcuts {
                            self.run_shortcut(key, serial, time);
                        }
                    }
                    None => {}
                }
            }
            InputEvent::PointerMotion { event, .. } => {
                let pointer = self.seat.get_pointer().unwrap();
                self.pointer_motion(
                    pointer.current_location() + event.delta().downscale(self.preferences.scale),
                    event.time_msec(),
                );
                self.hot_corner_motion(pointer.current_location().to_i32_floor());
            }
            InputEvent::PointerMotionAbsolute { event, .. } => {
                let Some(geo) = self.outputs_layout().reduce(|a, b| a.merge(b)) else {
                    return;
                };
                self.pointer_motion(
                    event.position_transformed(geo.size) + geo.loc.to_f64(),
                    event.time_msec(),
                );
                let pointer = self.seat.get_pointer().unwrap();
                self.hot_corner_motion(pointer.current_location().to_i32_floor());
            }
            InputEvent::PointerButton { event, .. } => {
                self.cancel_hot_corner();
                let pointer = self.seat.get_pointer().unwrap();

                let serial = SERIAL_COUNTER.next_serial();

                let button = event.button_code();

                let button_state = event.state();
                if button_state == ButtonState::Released && self.shell.ignored_click == Some(button)
                {
                    self.shell.ignored_click = None;
                    return;
                }

                let target = self.target(pointer.current_location());
                if !pointer.is_grabbed()
                    && self.shell_button(
                        &target,
                        button,
                        button_state == ButtonState::Pressed,
                        serial,
                        event.time_msec(),
                    )
                {
                    return;
                }
                if button == 0x110 && button_state == ButtonState::Released {
                    if let Some((window, part)) = self.pressed_frame.take() {
                        if matches!(&target, Some(crate::frame::Target::Frame(w,p)) if *w == window && *p == part)
                        {
                            match part {
                                crate::frame::Part::Close => {
                                    window.toplevel().unwrap().send_close()
                                }
                                crate::frame::Part::Miniaturize => {
                                    self.miniaturize(&window, serial)
                                }
                                crate::frame::Part::Restore => self.focus(Some(window), serial),
                                _ => {}
                            }
                        }
                        return;
                    }
                }
                if button_state == ButtonState::Pressed && !pointer.is_grabbed() {
                    match target {
                        Some(crate::frame::Target::Frame(window, part)) => {
                            use crate::frame::Part;
                            if part == Part::Title && matches!(button, 0x110 | 0x112) {
                                let mods = self.seat.get_keyboard().unwrap().modifier_state();
                                if mods.shift && !mods.ctrl {
                                    self.focus(Some(window.clone()), serial);
                                    self.toggle_selection(&window);
                                    return;
                                }
                            }
                            if part == Part::Restore
                                && button == 0x110
                                && self.seat.get_keyboard().unwrap().modifier_state().shift
                            {
                                self.toggle_selection(&window);
                                self.shell.captured = Some(button);
                                return;
                            }
                            if button != 0x110 && !(button == 0x112 && part == Part::Title) {
                                return;
                            }
                            if part != Part::Restore {
                                self.focus(Some(window.clone()), serial);
                            }
                            if part == Part::Title
                                && self.title_click(&window, button, serial, event.time_msec())
                            {
                                return;
                            }
                            match part {
                                Part::Close | Part::Miniaturize | Part::Restore => {
                                    self.pressed_frame = Some((window, part));
                                    return;
                                }
                                Part::Title | Part::Resize(_) => {
                                    let top = window.toplevel().unwrap();
                                    use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State;
                                    if !top.current_state().states.contains(State::Maximized) {
                                        use smithay::input::pointer::{Focus, GrabStartData};
                                        let location = pointer.current_location();
                                        let start = GrabStartData {
                                            focus: None,
                                            button,
                                            location,
                                        };
                                        let rect = self.space.element_geometry(&window).unwrap();
                                        if let Part::Resize(edges) = part {
                                            self.groups.clear();
                                            top.with_pending_state(|s| {
                                                s.states.set(State::Resizing);
                                            });
                                            top.send_pending_configure();
                                            let grab = crate::grabs::ResizeSurfaceGrab::start(
                                                start, window, edges, rect,
                                            );
                                            pointer.set_grab(self, grab, serial, Focus::Clear);
                                        } else {
                                            self.groups.begin_move(&window);
                                            let grab = crate::grabs::MoveSurfaceGrab {
                                                start_data: start,
                                                window,
                                                initial_window_location: rect.loc,
                                            };
                                            pointer.set_grab(self, grab, serial, Focus::Clear);
                                        }
                                    }
                                }
                            }
                        }
                        Some(crate::frame::Target::Surface(w, _, _)) => {
                            let consume = !self.classic
                                && self.preferences.ignore_focus_click
                                && !self.preferences.sloppy_focus
                                && self.shell.ignored_click.is_none()
                                && !self.has_keyboard_focus(&w);
                            self.focus(Some(w), serial);
                            if consume {
                                self.shell.ignored_click = Some(button);
                                return;
                            }
                        }
                        None => self.focus(None, serial),
                    }
                }
                #[cfg(feature = "drm")]
                match button_state {
                    ButtonState::Pressed => self.forwarded_buttons.insert(button),
                    ButtonState::Released => self.forwarded_buttons.remove(&button),
                };
                pointer.button(
                    self,
                    &ButtonEvent {
                        button,
                        state: button_state,
                        serial,
                        time: event.time_msec(),
                    },
                );
                pointer.frame(self);
            }
            InputEvent::PointerAxis { event, .. } => {
                let source = event.source();

                let horizontal_amount = event.amount(Axis::Horizontal).unwrap_or_else(|| {
                    event.amount_v120(Axis::Horizontal).unwrap_or(0.0) * 15.0 / 120.
                });
                let vertical_amount = event.amount(Axis::Vertical).unwrap_or_else(|| {
                    event.amount_v120(Axis::Vertical).unwrap_or(0.0) * 15.0 / 120.
                });
                if let Some(menu) = &mut self.shell.menu {
                    if vertical_amount != 0.0 {
                        menu.step(vertical_amount > 0.0);
                    }
                    return;
                }
                let horizontal_amount_discrete = event.amount_v120(Axis::Horizontal);
                let vertical_amount_discrete = event.amount_v120(Axis::Vertical);
                let pointer = self.seat.get_pointer().unwrap();
                if !self.classic
                    && !pointer.is_grabbed()
                    && self.shell.captured.is_none()
                    && self.shell.ignored_click.is_none()
                    && self.pressed_frame.is_none()
                {
                    let pos = pointer.current_location();
                    match self.target(pos) {
                        Some(crate::frame::Target::Frame(window, crate::frame::Part::Title)) => {
                            if vertical_amount != 0. {
                                crate::frame::set_shaded(&window, vertical_amount < 0.);
                            }
                            return;
                        }
                        Some(crate::frame::Target::Surface(window, ..))
                            if self.preferences.wheel_focus
                                && (vertical_amount != 0. || horizontal_amount != 0.)
                                && !self.seat.get_keyboard().unwrap().modifier_state().ctrl
                                && !self.has_keyboard_focus(&window) =>
                        {
                            self.focus(Some(window), SERIAL_COUNTER.next_serial());
                        }
                        None if self.preferences.desktop_mouse
                            && !self.over_tile(pos.to_i32_floor()) =>
                        {
                            let delta = [
                                vertical_amount_discrete.unwrap_or(vertical_amount * 3.),
                                horizontal_amount_discrete.unwrap_or(horizontal_amount * 3.),
                            ];
                            if let Some(action) =
                                self.preferences.wheel.step(event.time_msec(), delta)
                            {
                                self.run_shortcut(
                                    action,
                                    SERIAL_COUNTER.next_serial(),
                                    event.time_msec(),
                                );
                            }
                            return;
                        }
                        _ => {}
                    }
                }
                let mut frame = AxisFrame::new(event.time_msec()).source(source);
                if horizontal_amount != 0.0 {
                    frame = frame.value(Axis::Horizontal, horizontal_amount);
                    if let Some(discrete) = horizontal_amount_discrete {
                        frame = frame.v120(Axis::Horizontal, discrete as i32);
                    }
                }
                if vertical_amount != 0.0 {
                    frame = frame.value(Axis::Vertical, vertical_amount);
                    if let Some(discrete) = vertical_amount_discrete {
                        frame = frame.v120(Axis::Vertical, discrete as i32);
                    }
                }

                if source == AxisSource::Finger {
                    if event.amount(Axis::Horizontal) == Some(0.0) {
                        frame = frame.stop(Axis::Horizontal);
                    }
                    if event.amount(Axis::Vertical) == Some(0.0) {
                        frame = frame.stop(Axis::Vertical);
                    }
                }

                pointer.axis(self, frame);
                pointer.frame(self);
            }
            _ => {}
        }
    }

    fn has_keyboard_focus(&self, window: &smithay::desktop::Window) -> bool {
        self.seat
            .get_keyboard()
            .and_then(|k| k.current_focus())
            .and_then(|s| crate::desktop::window_for(&self.space, &s))
            .as_ref()
            == Some(window)
    }

    pub(crate) fn run_shortcut(&mut self, shortcut: Shortcut, serial: Serial, time: u32) {
        use Shortcut::*;
        let focused = || {
            self.seat
                .get_keyboard()?
                .current_focus()
                .and_then(|s| crate::desktop::window_for(&self.space, &s))
        };
        let action = match shortcut {
            ToggleOption(which) => {
                if let Some(w) = focused() {
                    self.toggle_window_option(&w, which);
                }
                return;
            }
            Select => {
                if let Some(w) = focused() {
                    self.toggle_selection(&w);
                }
                return;
            }
            WindowShortcut(slot) => return self.window_shortcut(slot, focused(), serial, time),
            Mark(op) => return self.start_mark(op),
            DockRaiseLower | ClipRaiseLower => {
                self.toggle_tile_stack(shortcut == ClipRaiseLower);
                return;
            }
            SwitchScreen => {
                let pos = self.seat.get_pointer().unwrap().current_location();
                if let Some(next) = crate::outputs::next_monitor(
                    &self.outputs_layout().collect::<Vec<_>>(),
                    pos.to_i32_floor(),
                ) {
                    self.pointer_motion(next.to_f64(), time);
                }
                return;
            }
            RootMenu => Action::Applications,
            MenuEntry(i) => {
                let Some(action) = self.preferences.menu_shortcuts.get(i) else {
                    return;
                };
                action.clone()
            }
            WindowList => Action::Windows,
            Run => Action::Run,
            Exit => Action::ConfirmExit,
            Workspace(i) => {
                let Some(n) = self.workspace_number(i) else {
                    return;
                };
                Action::Workspace(n)
            }
            LastWorkspace => Action::Workspace(self.last_workspace),
            MoveLast => {
                let Some(w) = focused() else { return };
                Action::Send(w, self.last_workspace)
            }
            MinimizeAll => {
                let windows: Vec<_> = self
                    .space
                    .elements()
                    .rev()
                    .filter(|w| crate::frame::shown(w))
                    .cloned()
                    .collect();
                for window in windows {
                    self.miniaturize(&window, serial);
                }
                return;
            }
            RaiseLower => {
                use crate::frame::Target;
                let pos = self.seat.get_pointer().unwrap().current_location();
                if let Some(Target::Frame(w, _) | Target::Surface(w, ..)) = self.target(pos) {
                    if crate::frame::shown(&w) {
                        self.shortcut_stack(&w, shortcut);
                    }
                }
                return;
            }
            Lower | Raise => {
                if let Some(w) = focused() {
                    self.shortcut_stack(&w, shortcut);
                }
                return;
            }
            Directional(x, y) => {
                if let Some(w) = focused() {
                    self.focus_direction(&w, x, y, serial);
                }
                return;
            }
            Group(forward) => {
                let Some(w) = focused() else { return };
                let id = crate::desktop::app_id(&w);
                if id.is_empty() {
                    return;
                }
                let mut items = self.space.elements().filter(|item| {
                    **item != w
                        && crate::desktop::mapped(item)
                        && (!self.preferences.cycle_ignore_minimized || crate::frame::shown(item))
                        && crate::desktop::app_id(item) == id
                });
                let candidate = if forward {
                    items.next()
                } else {
                    items.next_back()
                }
                .cloned();
                drop(items);
                if candidate.is_some() {
                    self.focus(candidate, serial);
                }
                return;
            }
            Center | Maximus | Resize(..) => {
                if let Some(w) = focused() {
                    self.shortcut_geometry(&w, shortcut);
                    crate::stacking::restack(&mut self.space);
                }
                return;
            }
            Step(forward) => {
                let Some(target) = self.relative_workspace(forward) else {
                    return;
                };
                Action::Workspace(target)
            }
            MoveStep(forward) => {
                let Some(w) = focused() else { return };
                let Some(target) = self.move_relative_workspace(forward) else {
                    return;
                };
                Action::Send(w, target)
            }
            Layer(forward) | MoveLayer(forward) => {
                let Some(target) = self.workspace_layer(forward) else {
                    return;
                };
                if matches!(shortcut, MoveLayer(_)) {
                    let Some(w) = focused() else { return };
                    Action::Send(w, target)
                } else {
                    Action::Workspace(target)
                }
            }
            FocusNext | FocusPrev => {
                self.cycle_window(shortcut == FocusNext, focused(), serial, time);
                return;
            }
            Monitor(right) => {
                if let Some(w) = focused() {
                    self.move_to_monitor(w, right);
                }
                return;
            }
            _ => {
                let Some(w) = focused() else { return };
                match shortcut {
                    Relaunch => {
                        let Some(args) = self.relaunch_args(&w) else {
                            return;
                        };
                        Action::Launch(args)
                    }
                    WindowMenu => Action::WindowMenu(w),
                    Miniaturize => Action::Mini(w),
                    Maximize => Action::Maximize(w),
                    Close => Action::Close(w),
                    Shade => Action::Shade(w),
                    MoveTo(i) => {
                        let Some(n) = self.workspace_number(i) else {
                            return;
                        };
                        Action::Send(w, n)
                    }
                    _ => unreachable!(),
                }
            }
        };
        let pos = self
            .seat
            .get_pointer()
            .unwrap()
            .current_location()
            .to_i32_floor();
        self.run_action(action, pos, serial, time);
    }

    fn shortcut_stack(&mut self, window: &smithay::desktop::Window, action: Shortcut) {
        let lower =
            action == Shortcut::Lower
                || (action == Shortcut::RaiseLower
                    && !self.tile_above(window)
                    && self.space.elements().rev().find(|w| {
                        crate::frame::shown(w) && crate::stacking::same_level(w, window)
                    }) == Some(window));
        crate::stacking::move_in_level(window, lower);
        if lower {
            // Space keeps an ordered stack. Move only the entries that
            // used to be below this window to the top, then re-raise the
            // higher entries, keeping activation and relative order intact.
            let others: Vec<_> = self
                .space
                .elements()
                .filter(|w| *w != window)
                .cloned()
                .collect();
            for w in others {
                self.space.raise_element(&w, false);
            }
        } else {
            self.space.raise_element(window, false);
        }
        crate::stacking::restack(&mut self.space);
    }

    pub(crate) fn shortcut_geometry(
        &mut self,
        window: &smithay::desktop::Window,
        action: Shortcut,
    ) {
        let Some(top) = window.toplevel() else { return };
        if crate::handlers::xdg_shell::expanded(top) {
            return;
        }
        let Some(current) = self.space.element_geometry(window) else {
            return;
        };
        let area = self.work_area(self.output_for(current));
        let area = if crate::frame::decorated(top) {
            crate::frame::client_rect(area)
        } else {
            area
        };
        let saved = &window.user_data().get_or_insert(PartialGeometry::default).0;
        let previous = saved.get().filter(|s| s.target == current);
        let normal = previous.map_or(current, |s| s.normal);
        let target = if previous.is_some_and(|s| s.action == action) {
            saved.set(None);
            normal
        } else {
            let frame = crate::frame::decorated(top);
            let mut outer = if frame {
                crate::frame::outer_rect(area)
            } else {
                area
            };
            let old = if frame {
                crate::frame::outer_rect(normal)
            } else {
                normal
            };
            match action {
                Shortcut::Resize(x, y) => {
                    (outer.loc.x, outer.size.w) =
                        resize_axis(outer.loc.x, outer.size.w, old.loc.x, old.size.w, x);
                    (outer.loc.y, outer.size.h) =
                        resize_axis(outer.loc.y, outer.size.h, old.loc.y, old.size.h, y);
                }
                Shortcut::Maximus => {
                    let obstacles: Vec<_> = self
                        .space
                        .elements()
                        .filter(|w| *w != window && crate::frame::shown(w))
                        .filter_map(|w| {
                            let rect = self.space.element_geometry(w)?;
                            Some(if crate::frame::decorated(w.toplevel()?) {
                                crate::frame::outer_rect(rect)
                            } else {
                                rect
                            })
                        })
                        .collect();
                    outer = maximus_bounds(outer, old, &obstacles, old.size.h - normal.size.h);
                }
                Shortcut::Center => {
                    let width = old.size.w.min(outer.size.w);
                    let height = old.size.h.min(outer.size.h);
                    outer.loc.x += outer.size.w / 2 - width / 2;
                    outer.loc.y += outer.size.h / 2 - height / 2;
                    outer.size = (width, height).into();
                }
                _ => return,
            }
            let target = if frame {
                crate::frame::client_rect(outer)
            } else {
                outer
            };
            saved.set(Some(PartialState {
                normal,
                target,
                action,
            }));
            target
        };
        crate::frame::set_shaded(window, false);
        self.space.map_element(window.clone(), target.loc, true);
        top.with_pending_state(|s| s.size = Some(target.size));
        top.send_pending_configure();
    }

    fn focus_direction(
        &mut self,
        window: &smithay::desktop::Window,
        x: i32,
        y: i32,
        serial: Serial,
    ) {
        let bounds = |w: &smithay::desktop::Window| {
            let rect = self.space.element_geometry(w)?;
            Some(if crate::frame::decorated(w.toplevel()?) {
                crate::frame::outer_rect(rect)
            } else {
                rect
            })
        };
        let Some(origin) = bounds(window) else { return };
        let candidate = self
            .space
            .elements()
            .rev()
            .filter(|w| *w != window && crate::frame::shown(w))
            .filter_map(|w| {
                let r = bounds(w)?;
                let dx = r.loc.x + r.size.w / 2 - (origin.loc.x + origin.size.w / 2);
                let dy = r.loc.y + r.size.h / 2 - (origin.loc.y + origin.size.h / 2);
                let score = direction_score(dx, dy, x, y)?;
                if !self.preferences.circulate_raise
                    && self.space.elements().any(|other| {
                        other != w
                            && crate::frame::shown(other)
                            && bounds(other).is_some_and(|outer| outer.contains_rect(r))
                    })
                {
                    return None;
                }
                Some((score, w))
            })
            .min_by_key(|p| p.0)
            .map(|p| p.1.clone());
        if let Some(w) = candidate {
            if self.preferences.circulate_raise {
                self.focus(Some(w), serial);
            } else if let (Some(k), Some(top)) = (self.seat.get_keyboard(), w.toplevel()) {
                for item in self
                    .space
                    .elements()
                    .filter(|item| crate::desktop::mapped(item))
                {
                    item.set_activated(item == &w);
                    item.toplevel().unwrap().send_pending_configure();
                }
                k.set_focus(self, Some(top.wl_surface().clone()), serial);
            }
        }
    }

    pub(crate) fn pointer_motion(
        &mut self,
        pos: smithay::utils::Point<f64, smithay::utils::Logical>,
        time: u32,
    ) {
        let geo = self.output_at(pos.to_i32_floor());
        if geo.size.w <= 0 || geo.size.h <= 0 {
            return;
        }
        let mut limits = geo.to_f64();
        // The right and bottom edges are exclusive for hit testing.
        limits.size.w -= 1.0;
        limits.size.h -= 1.0;
        let pos = pos.constrain(limits);
        let serial = SERIAL_COUNTER.next_serial();

        let pointer = self.seat.get_pointer().unwrap();

        if self.preferences.sloppy_focus
            && !self.groups.selecting()
            && !self.classic
            && self.shell.menu.is_none()
            && !pointer.is_grabbed()
        {
            use crate::frame::{Part, Target};
            if let Some(window) = self.target(pos).and_then(|t| match t {
                Target::Frame(_, Part::Restore) => None,
                Target::Frame(w, _) | Target::Surface(w, ..) => Some(w),
            }) {
                let keyboard = self.seat.get_keyboard().unwrap();
                let top = window.toplevel().unwrap().wl_surface();
                if keyboard.current_focus().as_ref() != Some(top) {
                    // Sloppy focus changes keyboard delivery without changing stacking order.
                    for item in self.space.elements().filter(|w| crate::desktop::mapped(w)) {
                        item.set_activated(*item == window);
                        item.toplevel().unwrap().send_pending_configure();
                    }
                    keyboard.set_focus(self, Some(top.clone()), serial);
                }
            }
        }
        let under = if self.groups.selecting() {
            self.needs_redraw = true;
            None
        } else if self.shell.menu.is_some() {
            self.menu_motion(pos.to_i32_floor(), serial, time);
            None
        } else {
            self.surface_under(pos)
        };

        pointer.motion(
            self,
            under,
            &MotionEvent {
                location: pos,
                serial,
                time,
            },
        );
        pointer.frame(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maximus_uses_obstacles_in_vertical_then_horizontal_order() {
        let rect = |x, y, w, h| super::Rect::new((x, y).into(), (w, h).into());
        let area = rect(0, 0, 800, 600);
        let origin = rect(200, 200, 200, 200);
        let obstacles = [
            rect(250, 0, 150, 100),
            rect(250, 500, 150, 30),
            rect(0, 110, 120, 50),
            rect(700, 420, 90, 20),
            rect(420, 10, 80, 40),
        ];
        assert_eq!(
            super::maximus_bounds(area, origin, &obstacles, 0),
            rect(121, 101, 578, 397)
        );
    }
    #[test]
    fn focus_direction_excludes_the_opposite_side_and_penalizes_offsets() {
        assert_eq!(super::direction_score(-200, 10, 1, 0), None);
        assert_eq!(super::direction_score(-200, 10, -1, 0), Some(210));
        assert_eq!(super::direction_score(-10, 10, 0, 1), Some(20));
        assert_eq!(super::direction_score(-11, -10, 0, -1), Some(1_000_021));
    }

    #[test]
    fn split_rectangles_respect_secondary_output_origins() {
        assert_eq!(super::resize_axis(1200, 800, 50, 60, -1), (1200, 400));
        assert_eq!(super::resize_axis(1200, 800, 50, 60, 1), (1600, 400));
        assert_eq!(super::resize_axis(1200, 800, 50, 60, 2), (50, 60));
    }

    #[test]
    fn wheel_follows_classic_directions_and_accumulates_small_steps() {
        let mut wheel = DesktopWheel::new(Some("SwitchWorkspaces"), Some("SwitchWindows"));
        assert_eq!(wheel.step(1, [-60., 0.]), None);
        assert_eq!(wheel.step(2, [-60., 0.]), Some(Shortcut::Step(true)));
        assert_eq!(wheel.step(3, [120., 0.]), Some(Shortcut::Step(false)));
        assert_eq!(wheel.step(4, [0., 120.]), Some(Shortcut::FocusNext));
        assert_eq!(wheel.step(5, [0., -120.]), Some(Shortcut::FocusPrev));
        assert_eq!(wheel.step(6, [60., 0.]), None);
        assert_eq!(wheel.step(500, [60., 0.]), None);
        assert_eq!(wheel.step(501, [-60., 0.]), None);
        let mut disabled = DesktopWheel::new(None, Some("None"));
        assert_eq!(disabled.step(502, [120., 120.]), None);
    }
}
