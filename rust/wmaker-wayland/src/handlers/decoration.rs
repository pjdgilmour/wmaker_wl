use crate::WindowMaker;
use smithay::{
    delegate_kde_decoration, delegate_xdg_decoration,
    reexports::{
        wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode,
        wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration::{
            Mode as KdeMode, OrgKdeKwinServerDecoration,
        },
        wayland_server::{protocol::wl_surface::WlSurface, WEnum},
    },
    wayland::{
        compositor::with_states,
        shell::{
            kde::decoration::{KdeDecorationHandler, KdeDecorationState},
            xdg::{decoration::XdgDecorationHandler, ToplevelSurface},
        },
    },
};
use std::cell::Cell;

#[derive(Default)]
struct KdeFrame(Cell<bool>);

fn kde_frame(surface: &WlSurface, enabled: bool) {
    with_states(surface, |s| {
        s.data_map.insert_if_missing(KdeFrame::default);
        s.data_map.get::<KdeFrame>().unwrap().0.set(enabled);
    });
}

pub fn server_frame(top: &ToplevelSurface) -> bool {
    match top.current_state().decoration_mode {
        Some(mode) => mode == Mode::ServerSide,
        None => with_states(top.wl_surface(), |s| {
            s.data_map.get::<KdeFrame>().is_some_and(|v| v.0.get())
        }),
    }
}

fn negotiate(top: ToplevelSurface, mode: Mode) {
    top.with_pending_state(|s| s.decoration_mode = Some(mode));
    if top.is_initial_configure_sent() {
        top.send_pending_configure();
    }
}

impl XdgDecorationHandler for WindowMaker {
    fn new_decoration(&mut self, top: ToplevelSurface) {
        negotiate(top, Mode::ServerSide);
    }
    fn request_mode(&mut self, top: ToplevelSurface, mode: Mode) {
        negotiate(top, mode);
    }
    fn unset_mode(&mut self, top: ToplevelSurface) {
        negotiate(top, Mode::ServerSide);
    }
}
delegate_xdg_decoration!(WindowMaker);

impl KdeDecorationHandler for WindowMaker {
    fn kde_decoration_state(&self) -> &KdeDecorationState {
        &self.kde_decoration
    }
    fn new_decoration(&mut self, surface: &WlSurface, obj: &OrgKdeKwinServerDecoration) {
        kde_frame(surface, !self.classic);
        obj.mode(if self.classic {
            KdeMode::Client
        } else {
            KdeMode::Server
        });
    }
    fn request_mode(
        &mut self,
        surface: &WlSurface,
        obj: &OrgKdeKwinServerDecoration,
        mode: WEnum<KdeMode>,
    ) {
        if let WEnum::Value(mode) = mode {
            kde_frame(surface, mode == KdeMode::Server);
            obj.mode(mode);
        }
    }
    fn release(&mut self, _: &OrgKdeKwinServerDecoration, surface: &WlSurface) {
        kde_frame(surface, false);
    }
}
delegate_kde_decoration!(WindowMaker);
