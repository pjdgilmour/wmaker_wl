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
        selection::data_device::DataDeviceState,
        shell::xdg::XdgShellState,
        shm::ShmState,
        socket::ListeningSocketSource,
    },
};

use crate::CalloopData;

pub struct WindowMaker {
    pub kde_decoration: smithay::wayland::shell::kde::decoration::KdeDecorationState,
    pub pressed_frame: Option<(Window, crate::frame::Part)>,
    pub start_time: std::time::Instant,
    pub socket_name: OsString,
    pub display_handle: DisplayHandle,

    pub preferences: crate::preferences::Preferences,
    pub classic: bool,
    pub needs_redraw: bool,
    pub space: Space<Window>,
    pub inactive: [Space<Window>; 10],
    pub workspace: usize,
    pub intercepted: std::collections::HashSet<smithay::backend::input::Keycode>,
    pub loop_signal: LoopSignal,

    // Smithay State
    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub shm_state: ShmState,
    pub output_manager_state: OutputManagerState,
    pub seat_state: SeatState<WindowMaker>,
    pub data_device_state: DataDeviceState,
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
        let compositor_state = CompositorState::new::<Self>(&dh);
        use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::WmCapabilities;
        let xdg_shell_state = XdgShellState::new_with_capabilities::<Self>(
            &dh,
            [
                WmCapabilities::Fullscreen,
                WmCapabilities::Maximize,
                WmCapabilities::Minimize,
            ],
        );
        let shm_state = ShmState::new::<Self>(&dh, vec![]);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Self>(&dh);
        let mut seat_state = SeatState::new();
        let data_device_state = DataDeviceState::new::<Self>(&dh);
        let popups = PopupManager::default();

        let mut seat: Seat<Self> = seat_state.new_wl_seat(&dh, "wmaker");
        seat.add_keyboard(Default::default(), 200, 25)?;
        seat.add_pointer();
        let space = Space::default();
        let socket_name = Self::init_wayland_listener(display, event_loop)?;
        let loop_signal = event_loop.get_signal();

        Ok(Self {
            kde_decoration,
            pressed_frame: None,
            start_time,
            display_handle: dh,

            preferences: crate::preferences::Preferences::load(),
            classic,
            needs_redraw: true,
            space,
            inactive: Default::default(),
            workspace: 0,
            intercepted: Default::default(),
            loop_signal,
            socket_name,

            compositor_state,
            xdg_shell_state,
            shm_state,
            output_manager_state,
            seat_state,
            data_device_state,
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
