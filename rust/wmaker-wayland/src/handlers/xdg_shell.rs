use smithay::{
    delegate_xdg_shell,
    desktop::{
        find_popup_root_surface, get_popup_toplevel_coords, PopupKind, PopupManager, Space, Window,
    },
    input::{
        pointer::{Focus, GrabStartData as PointerGrabStartData},
        Seat,
    },
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            protocol::{wl_seat, wl_surface::WlSurface},
            Resource,
        },
    },
    utils::{Rectangle, Serial},
    wayland::{
        compositor::with_states,
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
            XdgToplevelSurfaceData,
        },
    },
};

use crate::{
    grabs::{MoveSurfaceGrab, ResizeSurfaceGrab},
    WindowMaker,
};

impl XdgShellHandler for WindowMaker {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let window = Window::new_wayland_window(surface);
        self.space.map_element(window, (0, 0), false);
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        if let Some(window) = crate::desktop::window_for(&self.space, surface.wl_surface()) {
            self.space.unmap_elem(&window);
            self.focus_top(smithay::utils::SERIAL_COUNTER.next_serial());
        } else {
            for space in &mut self.inactive {
                if let Some(window) = crate::desktop::window_for(space, surface.wl_surface()) {
                    space.unmap_elem(&window);
                    break;
                }
            }
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        self.unconstrain_popup(&surface);
        let _ = self.popups.track_popup(PopupKind::Xdg(surface));
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|state| {
            let geometry = positioner.get_geometry();
            state.geometry = geometry;
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }

    fn minimize_request(&mut self, surface: ToplevelSurface) {
        if let Some(w) = crate::desktop::window_for(&self.space, surface.wl_surface()) {
            self.miniaturize(&w, smithay::utils::SERIAL_COUNTER.next_serial());
        }
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        self.expand(&surface, xdg_toplevel::State::Maximized, true);
    }
    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        self.expand(&surface, xdg_toplevel::State::Maximized, false);
    }
    fn fullscreen_request(
        &mut self,
        surface: ToplevelSurface,
        _: Option<smithay::reexports::wayland_server::protocol::wl_output::WlOutput>,
    ) {
        self.expand(&surface, xdg_toplevel::State::Fullscreen, true);
    }
    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        self.expand(&surface, xdg_toplevel::State::Fullscreen, false);
    }

    fn move_request(&mut self, surface: ToplevelSurface, seat: wl_seat::WlSeat, serial: Serial) {
        let seat = Seat::from_resource(&seat).unwrap();

        let wl_surface = surface.wl_surface();

        if let Some(start_data) = check_grab(&seat, wl_surface, serial) {
            let pointer = seat.get_pointer().unwrap();

            let Some(window) = crate::desktop::window_for(&self.space, wl_surface) else {
                return;
            };
            if expanded(&surface) {
                return;
            }
            let initial_window_location = self.space.element_location(&window).unwrap();

            let grab = MoveSurfaceGrab {
                start_data,
                window,
                initial_window_location,
            };

            pointer.set_grab(self, grab, serial, Focus::Clear);
        }
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        seat: wl_seat::WlSeat,
        serial: Serial,
        edges: xdg_toplevel::ResizeEdge,
    ) {
        let seat = Seat::from_resource(&seat).unwrap();

        let wl_surface = surface.wl_surface();

        if let Some(start_data) = check_grab(&seat, wl_surface, serial) {
            let pointer = seat.get_pointer().unwrap();

            let Some(window) = crate::desktop::window_for(&self.space, wl_surface) else {
                return;
            };
            if expanded(&surface) {
                return;
            }
            let initial_window_location = self.space.element_location(&window).unwrap();
            let initial_window_size = window.geometry().size;

            surface.with_pending_state(|state| {
                state.states.set(xdg_toplevel::State::Resizing);
            });

            surface.send_pending_configure();

            let grab = ResizeSurfaceGrab::start(
                start_data,
                window,
                edges.into(),
                Rectangle::new(initial_window_location, initial_window_size),
            );

            pointer.set_grab(self, grab, serial, Focus::Clear);
        }
    }

    fn grab(&mut self, surface: PopupSurface, seat: wl_seat::WlSeat, serial: Serial) {
        use smithay::desktop::{PopupKeyboardGrab, PopupPointerGrab, PopupUngrabStrategy};
        let seat = Seat::from_resource(&seat).unwrap();
        let popup = PopupKind::Xdg(surface);
        let Ok(root) = find_popup_root_surface(&popup) else {
            return;
        };
        if crate::desktop::window_for(&self.space, &root).is_none() {
            return;
        }
        let Ok(mut grab) = self.popups.grab_popup(root, popup, &seat, serial) else {
            return;
        };
        let previous = grab.previous_serial().unwrap_or(serial);
        let keyboard = seat.get_keyboard().unwrap();
        let pointer = seat.get_pointer().unwrap();
        if (pointer.is_grabbed() && !(pointer.has_grab(serial) || pointer.has_grab(previous)))
            || (keyboard.is_grabbed()
                && !(keyboard.has_grab(serial) || keyboard.has_grab(previous)))
        {
            grab.ungrab(PopupUngrabStrategy::All);
            return;
        }
        keyboard.set_focus(self, grab.current_grab(), serial);
        keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
        pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
    }
}

// Xdg Shell
delegate_xdg_shell!(WindowMaker);

fn check_grab(
    seat: &Seat<WindowMaker>,
    surface: &WlSurface,
    serial: Serial,
) -> Option<PointerGrabStartData<WindowMaker>> {
    let pointer = seat.get_pointer()?;

    // Check that this surface has a click grab.
    if !pointer.has_grab(serial) {
        return None;
    }

    let start_data = pointer.grab_start_data()?;

    let (focus, _) = start_data.focus.as_ref()?;
    // If the focus was for a different surface, ignore the request.
    if !focus.id().same_client_as(&surface.id()) {
        return None;
    }

    Some(start_data)
}

/// Should be called on `WlSurface::commit`
pub fn handle_commit(popups: &mut PopupManager, space: &Space<Window>, surface: &WlSurface) {
    // Handle toplevel commits.
    if let Some(window) = space
        .elements()
        .find(|w| w.toplevel().unwrap().wl_surface() == surface)
        .cloned()
    {
        let initial_configure_sent = with_states(surface, |states| {
            states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .unwrap()
                .lock()
                .unwrap()
                .initial_configure_sent
        });

        if !initial_configure_sent {
            window.toplevel().unwrap().send_configure();
        }
    }

    // Handle popup commits.
    popups.commit(surface);
    if let Some(popup) = popups.find_popup(surface) {
        match popup {
            PopupKind::Xdg(ref xdg) => {
                if !xdg.is_initial_configure_sent() {
                    // NOTE: This should never fail as the initial configure is always
                    // allowed.
                    xdg.send_configure().expect("initial configure failed");
                }
            }
            PopupKind::InputMethod(ref _input_method) => {}
        }
    }
}

fn expanded(surface: &ToplevelSurface) -> bool {
    surface.with_pending_state(|s| {
        s.states.contains(xdg_toplevel::State::Fullscreen)
            || s.states.contains(xdg_toplevel::State::Maximized)
    })
}

#[derive(Default)]
struct RestoreGeometry(std::cell::Cell<Option<Rectangle<i32, smithay::utils::Logical>>>);

impl WindowMaker {
    pub fn output_resized(&self, size: smithay::utils::Size<i32, smithay::utils::Logical>) {
        for window in self
            .space
            .elements()
            .chain(self.inactive.iter().flat_map(Space::elements))
        {
            let top = window.toplevel().unwrap();
            if expanded(top) {
                let has_frame = super::decoration::server_frame(top);
                top.with_pending_state(|s| {
                    let framed = has_frame && !s.states.contains(xdg_toplevel::State::Fullscreen);
                    s.size = Some(if framed {
                        crate::frame::client_rect(Rectangle::from_size(size)).size
                    } else {
                        size
                    });
                });
                top.send_pending_configure();
            }
        }
    }

    fn expand(&mut self, surface: &ToplevelSurface, flag: xdg_toplevel::State, enable: bool) {
        let Some(output) = self
            .space
            .outputs()
            .next()
            .and_then(|o| self.space.output_geometry(o))
        else {
            return;
        };
        let space = if crate::desktop::window_for(&self.space, surface.wl_surface()).is_some() {
            &mut self.space
        } else if let Some(space) = self
            .inactive
            .iter_mut()
            .find(|s| crate::desktop::window_for(s, surface.wl_surface()).is_some())
        {
            space
        } else {
            return;
        };
        let window = crate::desktop::window_for(space, surface.wl_surface()).unwrap();
        window
            .user_data()
            .insert_if_missing(RestoreGeometry::default);
        let restore = &window.user_data().get::<RestoreGeometry>().unwrap().0;
        let was_expanded = expanded(surface);
        if enable && !was_expanded && crate::desktop::mapped(&window) {
            // Query window geometry before locking the same surface's pending state.
            restore.set(space.element_geometry(&window));
        }
        let has_frame = super::decoration::server_frame(surface);
        let location = surface.with_pending_state(|s| {
            if enable {
                s.states.set(flag);
            } else {
                s.states.unset(flag);
            }
            if s.states.contains(xdg_toplevel::State::Fullscreen)
                || s.states.contains(xdg_toplevel::State::Maximized)
            {
                let area = if has_frame && !s.states.contains(xdg_toplevel::State::Fullscreen) {
                    crate::frame::client_rect(output)
                } else {
                    output
                };
                s.size = Some(area.size);
                Some(area.loc)
            } else if was_expanded {
                let old = restore.take();
                s.size = old.map(|r| r.size);
                old.map(|r| r.loc)
            } else {
                None
            }
        });
        if let Some(loc) = location {
            space.map_element(window, loc, false);
        }
        surface.send_configure();
    }

    fn unconstrain_popup(&self, popup: &PopupSurface) {
        let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else {
            return;
        };
        let Some(window) = self
            .space
            .elements()
            .find(|w| w.toplevel().unwrap().wl_surface() == &root)
        else {
            return;
        };

        let output = self.space.outputs().next().unwrap();
        let output_geo = self.space.output_geometry(output).unwrap();
        let window_geo = self.space.element_geometry(window).unwrap();

        // The target geometry for the positioner should be relative to its parent's geometry, so
        // we will compute that here.
        let mut target = output_geo;
        target.loc -= get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
        target.loc -= window_geo.loc;

        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }
}
