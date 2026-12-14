use std::{ffi::OsString, sync::Arc};

use smithay::{
    desktop::{PopupManager, Space, Window},
    input::{Seat, SeatState},
    reexports::{
        calloop::{generic::Generic, EventLoop, Interest, LoopSignal, Mode, PostAction},
        wayland_server::{
            backend::{ClientData, ClientId, DisconnectReason},
            protocol::wl_surface::WlSurface,
            Display, DisplayHandle,
        },
    },
    utils::{Logical, Point},
    wayland::{
        compositor::{CompositorClientState, CompositorState},
        output::OutputManagerState,
        selection::{data_device::DataDeviceState, primary_selection::PrimarySelectionState},
        shell::xdg::XdgShellState,
        shm::ShmState,
        socket::ListeningSocketSource,
    },
};

use crate::CalloopData;

pub struct WindowMaker {
    pub kde_decoration: smithay::wayland::shell::kde::decoration::KdeDecorationState,
    pub snap_preview: Option<smithay::utils::Rectangle<i32, Logical>>,
    pub pressed_frame: Option<(Window, crate::frame::Part)>,
    pub start_time: std::time::Instant,
    pub socket_name: OsString,
    pub display_handle: DisplayHandle,

    pub cascade_index: i32,
    pub pending_raise: Option<(Window, std::time::Instant)>,
    pub groups: crate::groups::Groups,
    pub mark_capture: Option<crate::marks::Mode>,
    pub shell: crate::shell::Shell,
    pub saved: crate::restore::Session,
    pub preferences: crate::preferences::Preferences,
    pub classic: bool,
    pub cursor: smithay::input::pointer::CursorImageStatus,
    #[cfg(feature = "drm")]
    pub session: Option<smithay::backend::session::libseat::LibSeatSession>,
    pub needs_redraw: bool,
    pub space: Space<Window>,
    pub inactive: Vec<Space<Window>>,
    pub workspace: usize,
    pub last_workspace: usize,
    #[cfg(feature = "drm")]
    pub forwarded_buttons: std::collections::HashSet<u32>,
    pub intercepted: std::collections::HashSet<smithay::backend::input::Keycode>,
    pub loop_signal: LoopSignal,

    // Smithay State
    pub compositor_state: CompositorState,
    pub surfaces:
        std::collections::HashMap<smithay::reexports::wayland_server::backend::ObjectId, WlSurface>,
    pub xdg_shell_state: XdgShellState,
    pub shm_state: ShmState,
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<WindowMaker>,
    pub data_device_state: DataDeviceState,
    pub primary_selection_state: PrimarySelectionState,
    pub popups: PopupManager,

    pub seat: Seat<Self>,
}

smithay::delegate_viewporter!(WindowMaker);

impl WindowMaker {
    pub fn new(
        event_loop: &mut EventLoop<CalloopData>,
        display: Display<Self>,
        classic: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let start_time = std::time::Instant::now();

        let dh = display.handle();

        use smithay::wayland::shell::{kde::decoration::KdeDecorationState, xdg::decoration::XdgDecorationState};
        use smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration_manager::Mode;
        if !classic {
            XdgDecorationState::new::<Self>(&dh);
        }
        let kde_decoration =
            KdeDecorationState::new::<Self>(&dh, if classic { Mode::Client } else { Mode::Server });
        smithay::wayland::viewporter::ViewporterState::new::<Self>(&dh);
        smithay::wayland::fractional_scale::FractionalScaleManagerState::new::<Self>(&dh);
        let compositor_state = CompositorState::new_v6::<Self>(&dh);
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::WmCapabilities;
        let xdg_shell_state = XdgShellState::new_with_capabilities::<Self>(
            &dh,
            [
                WmCapabilities::Fullscreen,
                WmCapabilities::Maximize,
                WmCapabilities::Minimize,
                WmCapabilities::WindowMenu,
            ],
        );
        let shm_state = ShmState::new::<Self>(&dh, vec![]);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&dh);
        let mut seat_state = SeatState::new();
        let data_device_state = DataDeviceState::new::<Self>(&dh);
        let primary_selection_state = PrimarySelectionState::new::<Self>(&dh);
        let popups = PopupManager::default();

        let mut seat: Seat<Self> = seat_state.new_wl_seat(&dh, "wmaker");
        seat.add_keyboard(Default::default(), 200, 25)?;
        seat.add_pointer();
        let space = Space::default();
        let socket_name = Self::init_wayland_listener(display, event_loop)?;
        let loop_signal = event_loop.get_signal();

        let mut shell = crate::shell::Shell::default();
        if !classic {
            shell.scan_applications();
        }
        let preferences = crate::preferences::Preferences::load();
        let inactive = std::iter::repeat_with(Space::default)
            .take(preferences.workspace_names.len())
            .collect();
        Ok(Self {
            kde_decoration,
            pressed_frame: None,
            snap_preview: None,
            start_time,
            display_handle: dh,

            cascade_index: 0,
            pending_raise: None,
            shell,
            saved: Default::default(),
            preferences,
            classic,
            cursor: smithay::input::pointer::CursorImageStatus::default_named(),
            #[cfg(feature = "drm")]
            session: None,
            needs_redraw: true,
            space,
            inactive,
            workspace: 0,
            last_workspace: 0,
            #[cfg(feature = "drm")]
            forwarded_buttons: Default::default(),
            groups: Default::default(),
            mark_capture: None,
            intercepted: Default::default(),
            loop_signal,
            socket_name,

            compositor_state,
            surfaces: Default::default(),
            xdg_shell_state,
            shm_state,
            output_manager_state,
            seat_state,
            data_device_state,
            primary_selection_state,
            popups,
            seat,
        })
    }

    fn init_wayland_listener(
        display: Display<WindowMaker>,
        event_loop: &mut EventLoop<CalloopData>,
    ) -> Result<OsString, Box<dyn std::error::Error>> {
        let listening_socket = ListeningSocketSource::new_auto()?;
        let socket_name = listening_socket.socket_name().to_os_string();
        let loop_handle = event_loop.handle();
        loop_handle.insert_source(listening_socket, |stream, _, data| {
            if let Err(error) = data
                .display_handle
                .insert_client(stream, Arc::new(ClientState::default()))
            {
                eprintln!("Accepting Wayland client: {error}");
            }
        })?;
        loop_handle.insert_source(
            Generic::new(display, Interest::READ, Mode::Level),
            |_, display, state| {
                // SAFETY: dispatch leaves the registered display in place.
                unsafe {
                    display.get_mut().dispatch_clients(&mut state.state)?;
                }
                state.state.needs_redraw = true;
                Ok(PostAction::Continue)
            },
        )?;

        Ok(socket_name)
    }

    pub fn finish_frame(&mut self, output: &smithay::output::Output) {
        use std::time::Duration;
        let Some(geo) = self.logical_output(output) else {
            return;
        };
        if let smithay::input::pointer::CursorImageStatus::Surface(s) = &self.cursor {
            if geo == self.pointer_output() {
                smithay::desktop::utils::send_frames_surface_tree(
                    s,
                    output,
                    self.start_time.elapsed(),
                    Some(Duration::ZERO),
                    |_, _| Some(output.clone()),
                );
            }
        }
        self.space.elements().for_each(|window| {
            if let Some(rect) = self.space.element_geometry(window) {
                if self.output_for(rect) != geo {
                    return;
                }
            }
            window.send_frame(
                output,
                self.start_time.elapsed(),
                Some(Duration::ZERO),
                |_, _| Some(output.clone()),
            )
        });

        self.space.refresh();
        for space in &mut self.inactive {
            space.refresh();
        }
        self.popups.cleanup();
    }

    pub fn surface_under(
        &self,
        pos: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>)> {
        match self.target(pos) {
            Some(crate::frame::Target::Surface(_, surface, origin)) => Some((surface, origin)),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {}
    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {}
}
