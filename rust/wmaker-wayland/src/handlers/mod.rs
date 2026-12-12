mod compositor;
pub mod decoration;
pub(crate) mod xdg_shell;

use crate::WindowMaker;

//
// Wl Seat
//

use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::Resource;
use smithay::wayland::output::OutputHandler;
use smithay::wayland::selection::data_device::{
    set_data_device_focus, ClientDndGrabHandler, DataDeviceHandler, DataDeviceState,
    ServerDndGrabHandler,
};
use smithay::wayland::selection::primary_selection::{
    set_primary_focus, PrimarySelectionHandler, PrimarySelectionState,
};
use smithay::wayland::selection::SelectionHandler;
use smithay::{delegate_data_device, delegate_output, delegate_seat};

impl SeatHandler for WindowMaker {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<WindowMaker> {
        &mut self.seat_state
    }

    fn cursor_image(
        &mut self,
        _seat: &Seat<Self>,
        image: smithay::input::pointer::CursorImageStatus,
    ) {
        self.cursor = image;
        self.needs_redraw = true;
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let dh = &self.display_handle;
        let client = focused.and_then(|s| dh.get_client(s.id()).ok());
        set_primary_focus(dh, seat, client.clone());
        set_data_device_focus(dh, seat, client);
    }
}

delegate_seat!(WindowMaker);

//
// Wl Data Device
//

impl SelectionHandler for WindowMaker {
    type SelectionUserData = ();
}

impl DataDeviceHandler for WindowMaker {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl ClientDndGrabHandler for WindowMaker {}
impl ServerDndGrabHandler for WindowMaker {}

delegate_data_device!(WindowMaker);

impl PrimarySelectionHandler for WindowMaker {
    fn primary_selection_state(&self) -> &PrimarySelectionState {
        &self.primary_selection_state
    }
}

smithay::delegate_primary_selection!(WindowMaker);

//
// Wl Output & Xdg Output
//

impl OutputHandler for WindowMaker {}
delegate_output!(WindowMaker);
