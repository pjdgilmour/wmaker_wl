//! Shared-memory xdg-shell window for Window Maker's native utilities.
//! Protocol handlers adapted from SCTK's simple_window example (LICENSE-SCTK).
use crate::widgets::Strip;
pub use smithay_client_toolkit::seat::keyboard::Keysym;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_keyboard, delegate_output, delegate_pointer, delegate_registry,
    delegate_seat, delegate_shm, delegate_subcompositor, delegate_xdg_shell, delegate_xdg_window,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        keyboard::{KeyEvent, KeyboardHandler, Modifiers, RawModifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
        Capability, SeatHandler, SeatState,
    },
    shell::{
        xdg::{
            window::{Window, WindowConfigure, WindowDecorations, WindowHandler},
            XdgShell, XdgSurface,
        },
        WaylandSurface,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
    subcompositor::SubcompositorState,
};
use wayland_client::{
    globals::registry_queue_init,
    protocol::{
        wl_keyboard::WlKeyboard,
        wl_output::{Transform, WlOutput},
        wl_pointer::WlPointer,
        wl_seat::WlSeat,
        wl_shm,
        wl_subsurface::WlSubsurface,
        wl_surface::WlSurface,
    },
    Connection, QueueHandle,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    Close,
    Key(Keysym),
    Click { x: i32, y: i32, button: u32 },
    Scroll(f64),
    Motion { x: i32, y: i32 },
    Release,
}

/// A child surface whose origin is relative to the content of its owner.
/// WPrefs uses this for the floating editable applications menu.
pub struct Auxiliary {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub image: Strip,
}

pub trait Application {
    fn auxiliary(&self, _w: i32, _h: i32, _density: i32, _output_width: i32) -> Option<Auxiliary> {
        None
    }

    fn title(&self) -> String;
    fn modifiers(&mut self, _ctrl: bool, _alt: bool, _shift: bool, _logo: bool) {}
    fn tracks_pointer(&self) -> bool {
        false
    }
    fn fullscreen(&self) -> bool {
        false
    }
    fn tick(&mut self) -> bool {
        false
    }
    fn draw(&self, w: i32, h: i32, density: i32) -> Strip;
    /// Return false to close the window.
    fn handle(&mut self, event: Event) -> bool;
}

struct Client {
    window: Window,
    auxiliary: Option<(WlSubsurface, WlSurface, i32, i32)>,
    app: Box<dyn Application>,
    normal_size: (i32, i32),
    size: (i32, i32),
    density: i32,
    initialized: bool,
    redraw: bool,
    running: bool,
    outputs: OutputState,
    seats: SeatState,
    registry: RegistryState,
    shm: Shm,
    pool: SlotPool,
    keyboard: Option<WlKeyboard>,
    pointer: Option<WlPointer>,
}

pub fn run(
    app: impl Application + 'static,
    id: &str,
    size: (i32, i32),
    limit_to_initial_size: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let conn = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<Client>(&conn)?;
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh)?;
    let children = SubcompositorState::bind(compositor.wl_compositor().clone(), &globals, &qh).ok();
    let xdg = XdgShell::bind(&globals, &qh)?;
    let shm = Shm::bind(&globals, &qh)?;
    let pool = SlotPool::new((size.0 * size.1 * 4) as usize, &shm)?;
    let window = xdg.create_window(
        compositor.create_surface(&qh),
        WindowDecorations::RequestServer,
        &qh,
    );
    window.set_app_id(id);
    window.set_title(app.title());
    if limit_to_initial_size {
        let maximum = Some((size.0 as u32, size.1 as u32));
        window.set_min_size(Some((320, 240)));
        window.set_max_size(maximum);
    } else {
        window.set_min_size(Some((160, 100)));
    }
    let mut fullscreen = app.fullscreen();
    if fullscreen {
        window.set_fullscreen(None);
    }
    window.commit();
    use smithay_client_toolkit::reexports::{
        calloop::{
            timer::{TimeoutAction, Timer},
            EventLoop,
        },
        calloop_wayland_source::WaylandSource,
    };
    let mut events = EventLoop::<Client>::try_new()?;
    WaylandSource::new(conn.clone(), queue).insert(events.handle())?;
    let interval = std::time::Duration::from_millis(250);
    events
        .handle()
        .insert_source(Timer::from_duration(interval), move |_, _, client| {
            client.redraw |= client.app.tick();
            TimeoutAction::ToDuration(interval)
        })?;
    let mut client = Client {
        auxiliary: None,
        window,
        app: Box::new(app),
        normal_size: size,
        size,
        density: 1,
        initialized: false,
        redraw: false,
        running: true,
        outputs: OutputState::new(&globals, &qh),
        seats: SeatState::new(&globals, &qh),
        registry: RegistryState::new(&globals),
        shm,
        pool,
        keyboard: None,
        pointer: None,
    };
    while client.running {
        events.dispatch(None, &mut client)?;
        if client.app.fullscreen() != fullscreen {
            fullscreen = client.app.fullscreen();
            if fullscreen {
                client.window.set_fullscreen(None);
            } else {
                client.window.unset_fullscreen();
            }
            client.window.commit();
        }
        if client.running && client.initialized && std::mem::take(&mut client.redraw) {
            let (w, h) = client.size;
            // Keep the same maximum SHM allocation as an 8192² buffer.
            let density =
                if i64::from(w) * i64::from(h) * i64::from(client.density).pow(2) <= 8192 * 8192 {
                    client.density
                } else {
                    1
                };
            let (pw, ph) = (w * density, h * density);
            let (buffer, canvas) =
                client
                    .pool
                    .create_buffer(pw, ph, pw * 4, wl_shm::Format::Xrgb8888)?;
            client.app.draw(w, h, density).copy_xrgb(canvas);
            client.window.set_title(client.app.title());
            let surface = client.window.wl_surface();
            surface.set_buffer_scale(density);
            surface.damage(0, 0, w, h);
            buffer.attach_to(surface)?;
            if let Some(children) = &children {
                // Geometry persists until explicitly changed, including after a
                // child has closed. Keep it in sync with the parent's buffer.
                client.window.set_window_geometry(0, 0, w as u32, h as u32);
                let output_width = client
                    .outputs
                    .outputs()
                    .filter_map(|o| client.outputs.info(&o)?.logical_size.map(|s| s.0))
                    .min()
                    .unwrap_or(w);
                if let Some(aux) = client.app.auxiliary(w, h, density, output_width) {
                    let (role, child, x, y) = client.auxiliary.get_or_insert_with(|| {
                        let (role, child) = children.create_subsurface(surface.clone(), &qh);
                        (role, child, 0, 0)
                    });
                    *x = aux.x;
                    *y = aux.y;
                    role.set_position(*x, *y);
                    let (pw, ph) = (aux.width * density, aux.height * density);
                    let (buffer, canvas) =
                        client
                            .pool
                            .create_buffer(pw, ph, 4 * pw, wl_shm::Format::Xrgb8888)?;
                    aux.image.copy_xrgb(canvas);
                    child.set_buffer_scale(density);
                    child.damage(0, 0, aux.width, aux.height);
                    buffer.attach_to(child)?;
                    child.commit();
                } else if let Some((role, child, _, _)) = client.auxiliary.take() {
                    role.destroy();
                    child.destroy();
                }
            }
            client.window.commit();
        }
    }
    Ok(())
}
impl Client {
    fn send(&mut self, event: Event) {
        if self.running {
            self.running = self.app.handle(event);
            self.redraw = true;
        }
    }
}
impl CompositorHandler for Client {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &WlSurface,
        factor: i32,
    ) {
        if surface == self.window.wl_surface() {
            self.density = factor.clamp(1, 2);
            self.redraw = true;
        }
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: u32) {}
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}
impl OutputHandler for Client {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
}
impl WindowHandler for Client {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.send(Event::Close);
    }
    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &Window,
        c: WindowConfigure,
        _: u32,
    ) {
        let (w, h) = c.new_size;
        let next = (
            w.map_or(self.normal_size.0, |n| n.get().min(8192) as i32),
            h.map_or(self.normal_size.1, |n| n.get().min(8192) as i32),
        );
        self.redraw |= !self.initialized || next != self.size;
        self.size = next;
        self.initialized = true;
    }
}
impl SeatHandler for Client {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: WlSeat,
        c: Capability,
    ) {
        match c {
            Capability::Keyboard if self.keyboard.is_none() => {
                self.keyboard = self.seats.get_keyboard(qh, &seat, None).ok()
            }
            Capability::Pointer if self.pointer.is_none() => {
                self.pointer = self.seats.get_pointer(qh, &seat).ok()
            }
            _ => (),
        }
    }
    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: WlSeat,
        c: Capability,
    ) {
        match c {
            Capability::Keyboard => {
                if let Some(k) = self.keyboard.take() {
                    k.release()
                }
            }
            Capability::Pointer => {
                if let Some(p) = self.pointer.take() {
                    p.release()
                }
            }
            _ => (),
        }
    }
}
impl KeyboardHandler for Client {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }
    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
    ) {
    }
    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.send(Event::Key(event.keysym));
    }
    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.send(Event::Key(event.keysym));
    }
    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }
    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        m: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        self.app.modifiers(m.ctrl, m.alt, m.shift, m.logo);
    }
}
impl PointerHandler for Client {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            let (dx, dy) = if event.surface == *self.window.wl_surface() {
                (0, 0)
            } else if let Some((_, _, x, y)) = self
                .auxiliary
                .as_ref()
                .filter(|(_, s, _, _)| *s == event.surface)
            {
                (*x, *y)
            } else {
                continue;
            };
            match event.kind {
                PointerEventKind::Motion { .. } | PointerEventKind::Enter { .. }
                    if self.app.tracks_pointer() =>
                {
                    self.send(Event::Motion {
                        x: event.position.0 as i32 + dx,
                        y: event.position.1 as i32 + dy,
                    })
                }
                PointerEventKind::Release { .. } | PointerEventKind::Leave { .. }
                    if self.app.tracks_pointer() =>
                {
                    self.send(Event::Release)
                }
                PointerEventKind::Press { button, .. } => self.send(Event::Click {
                    x: event.position.0 as i32 + dx,
                    y: event.position.1 as i32 + dy,
                    button,
                }),
                PointerEventKind::Axis { vertical, .. } if vertical.absolute != 0. => {
                    self.send(Event::Scroll(vertical.absolute))
                }
                _ => (),
            }
        }
    }
}
impl ShmHandler for Client {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}
delegate_compositor!(Client);
delegate_subcompositor!(Client);
delegate_output!(Client);
delegate_shm!(Client);
delegate_seat!(Client);
delegate_keyboard!(Client);
delegate_pointer!(Client);
delegate_xdg_shell!(Client);
delegate_xdg_window!(Client);
delegate_registry!(Client);
impl ProvidesRegistryState for Client {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}
