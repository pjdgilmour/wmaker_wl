use smithay::{
    backend::input::{
        AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent,
        KeyState, KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent,
    },
    input::{
        keyboard::{FilterResult, Keysym},
        pointer::{AxisFrame, ButtonEvent, MotionEvent},
    },
    utils::SERIAL_COUNTER,
};

use crate::state::WindowMaker;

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
                                || !mods.alt
                                || mods.ctrl
                                || mods.logo
                                || mods.shift
                                || state.seat.get_pointer().is_some_and(|p| p.is_grabbed())
                            {
                                return FilterResult::Forward;
                            }
                            let sym = key.modified_sym();
                            if sym == Keysym::Tab || (Keysym::_0..=Keysym::_9).contains(&sym) {
                                state.intercepted.insert(code);
                                FilterResult::Intercept(Some(sym))
                            } else {
                                FilterResult::Forward
                            }
                        },
                    )
                    .flatten();
                if let Some(sym) = action {
                    if sym == Keysym::Tab {
                        let next = self
                            .space
                            .elements()
                            .find(|w| crate::desktop::mapped(w))
                            .cloned();
                        self.focus(next, serial);
                    } else {
                        let index = (sym.raw() - Keysym::_0.raw() + 9) % 10;
                        self.switch_workspace(index as usize, serial, time);
                    }
                }
            }
            InputEvent::PointerMotion { .. } => {}
            InputEvent::PointerMotionAbsolute { event, .. } => {
                let output = self.space.outputs().next().unwrap();

                let output_geo = self.space.output_geometry(output).unwrap();

                let pos = event.position_transformed(output_geo.size) + output_geo.loc.to_f64();

                let serial = SERIAL_COUNTER.next_serial();

                let pointer = self.seat.get_pointer().unwrap();

                let under = self.surface_under(pos);

                pointer.motion(
                    self,
                    under,
                    &MotionEvent {
                        location: pos,
                        serial,
                        time: event.time_msec(),
                    },
                );
                pointer.frame(self);
            }
            InputEvent::PointerButton { event, .. } => {
                let pointer = self.seat.get_pointer().unwrap();

                let serial = SERIAL_COUNTER.next_serial();

                let button = event.button_code();

                let button_state = event.state();

                let target = self.target(pointer.current_location());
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
                            if button != 0x110 {
                                return;
                            }
                            if part != Part::Restore {
                                self.focus(Some(window.clone()), serial);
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
                                            top.with_pending_state(|s| {
                                                s.states.set(State::Resizing);
                                            });
                                            top.send_pending_configure();
                                            let grab = crate::grabs::ResizeSurfaceGrab::start(
                                                start, window, edges, rect,
                                            );
                                            pointer.set_grab(self, grab, serial, Focus::Clear);
                                        } else {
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
                        Some(crate::frame::Target::Surface(w, _, _)) => self.focus(Some(w), serial),
                        None => self.focus(None, serial),
                    }
                }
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
                let horizontal_amount_discrete = event.amount_v120(Axis::Horizontal);
                let vertical_amount_discrete = event.amount_v120(Axis::Vertical);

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

                let pointer = self.seat.get_pointer().unwrap();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            _ => {}
        }
    }
}
