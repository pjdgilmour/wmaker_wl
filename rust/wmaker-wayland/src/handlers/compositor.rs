use crate::{grabs::resize_grab, state::ClientState, WindowMaker};
use smithay::{
    backend::renderer::utils::{on_commit_buffer_handler, with_renderer_surface_state},
    delegate_compositor, delegate_shm,
    reexports::wayland_server::{
        protocol::{wl_buffer, wl_surface::WlSurface},
        Client,
    },
    wayland::{
        buffer::BufferHandler,
        compositor::{
            get_parent, is_sync_subsurface, CompositorClientState, CompositorHandler,
            CompositorState,
        },
        shm::{ShmHandler, ShmState},
    },
};

use super::xdg_shell;

impl CompositorHandler for WindowMaker {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<ClientState>().unwrap().compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            let visible = crate::desktop::window_for(&self.space, &root);
            let window = visible.clone().or_else(|| {
                self.inactive
                    .iter()
                    .find_map(|space| crate::desktop::window_for(space, &root))
            });
            if let Some(window) = window {
                window.on_commit();
                if &root == surface {
                    let buffered = with_renderer_surface_state(surface, |s| s.buffer().is_some())
                        .unwrap_or(false);
                    self.update_mapping(&window, visible.is_some(), buffered);
                }
            }
        }
        let space = if crate::desktop::window_for(&self.space, surface).is_some() {
            &mut self.space
        } else {
            self.inactive
                .iter_mut()
                .find(|s| crate::desktop::window_for(s, surface).is_some())
                .unwrap_or(&mut self.space)
        };
        xdg_shell::handle_commit(&mut self.popups, space, surface);
        resize_grab::handle_commit(space, surface);
    }
}

impl BufferHandler for WindowMaker {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for WindowMaker {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

delegate_compositor!(WindowMaker);
delegate_shm!(WindowMaker);
