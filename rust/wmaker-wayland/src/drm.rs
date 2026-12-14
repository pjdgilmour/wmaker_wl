//! KMS backend. Only libseat opens devices. The compositor
//! draws into a Pixman image per output and scans out alternating dumb buffers.
use crate::{
    software::{self, Canvas, Result, Target},
    CalloopData, WindowMaker,
};
use smithay::{
    backend::{
        input::{ButtonState, InputEvent, KeyState, KeyboardKeyEvent, PointerButtonEvent},
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        session::{libseat::LibSeatSession, Event as SessionEvent, Session},
        udev::{all_gpus, primary_gpu},
    },
    input::{keyboard::FilterResult, pointer::ButtonEvent},
    output::Mode,
    reexports::{
        calloop::{generic::Generic, EventLoop, Interest, Mode as Trigger, PostAction},
        drm::{
            self,
            buffer::{Buffer, DrmFourcc},
            control::{
                self, connector, crtc, dumbbuffer::DumbBuffer, framebuffer, Device, ModeTypeFlags,
                PageFlipFlags,
            },
        },
        input::Libinput,
        rustix::fs::OFlags,
    },
    utils::SERIAL_COUNTER,
};
use std::{
    cell::{Cell, RefCell},
    io,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};

struct Card {
    fd: Option<OwnedFd>,
    session: LibSeatSession,
}
impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_ref().unwrap().as_fd()
    }
}
impl drm::Device for Card {}
impl Device for Card {}
impl Drop for Card {
    fn drop(&mut self) {
        if let Some(fd) = self.fd.take() {
            let _ = self.session.close(fd);
        }
    }
}

struct Display {
    card: Rc<Card>,
    old: crtc::Info,
    old_connectors: Vec<connector::Handle>,
    active_connectors: Vec<connector::Handle>,
    connector: connector::Info,
    mode: control::Mode,
    buffers: Vec<(DumbBuffer, framebuffer::Handle)>,
    back: usize,
    flip: Rc<Cell<Flip>>,
    installed: bool,
    busy_since: Option<Instant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flip {
    Modeset,
    Ready,
    Pending(Instant),
    Paused,
}

const FLIP_TIMEOUT: Duration = Duration::from_secs(2);

impl Flip {
    fn can_draw(self, now: Instant) -> bool {
        match self {
            Self::Paused => false,
            Self::Pending(start) => now.duration_since(start) >= FLIP_TIMEOUT,
            Self::Modeset | Self::Ready => true,
        }
    }
}

fn retryable(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::WouldBlock
        || e.raw_os_error() == Some(smithay::reexports::rustix::io::Errno::BUSY.raw_os_error())
}

impl Display {
    fn modeset(&mut self, index: usize) -> io::Result<()> {
        self.card.set_crtc(
            self.old.handle(),
            Some(self.buffers[index].1),
            (0, 0),
            &self.active_connectors,
            Some(self.mode),
        )?;
        self.installed = true;
        self.flip.set(Flip::Ready);
        self.busy_since = None;
        Ok(())
    }

    fn open(mut session: LibSeatSession, path: &Path) -> Result<Vec<Self>> {
        let fd = session.open(path, OFlags::RDWR | OFlags::CLOEXEC | OFlags::NONBLOCK)?;
        let card = Rc::new(Card {
            fd: Some(fd),
            session,
        });
        let resources = card.resource_handles()?;
        let connectors: Vec<_> = resources
            .connectors()
            .iter()
            .filter_map(|&h| card.get_connector(h, true).ok())
            .collect();
        // Snapshot routing before the first modeset changes encoder state.
        let routes: Vec<_> = connectors
            .iter()
            .filter_map(|con| {
                let crtc = card.get_encoder(con.current_encoder()?).ok()?.crtc()?;
                Some((con.handle(), crtc))
            })
            .collect();
        let current = |con: &connector::Info| {
            routes
                .iter()
                .find(|(h, _)| *h == con.handle())
                .map(|&(_, crtc)| crtc)
        };
        let mut choices: Vec<_> = connectors
            .iter()
            .filter(|c| c.state() == connector::State::Connected && !c.modes().is_empty())
            .collect();
        choices.sort_by_key(|c| current(c).is_none());
        let mut displays: Vec<Self> = Vec::new();
        for con in choices {
            // A mirrored pair shares one CRTC. Never program that CRTC twice.
            let used = |handle| displays.iter().any(|d| d.old.handle() == handle);
            let Some(controller) = current(con).or_else(|| {
                con.encoders()
                    .iter()
                    .filter_map(|&h| card.get_encoder(h).ok())
                    .flat_map(|e| resources.filter_crtcs(e.possible_crtcs()))
                    .find(|h| !used(*h) && !connectors.iter().any(|c| current(c) == Some(*h)))
            }) else {
                continue;
            };
            if used(controller) {
                continue;
            }
            let enable = || -> Result<Self> {
                let old = card.get_crtc(controller)?;
                let old_connectors: Vec<_> = connectors
                    .iter()
                    .filter(|c| current(c) == Some(controller))
                    .map(|c| c.handle())
                    .collect();
                // Keep an existing hardware mirror on its proven common timing.
                let mut active_connectors: Vec<_> = connectors
                    .iter()
                    .filter(|c| {
                        c.state() == connector::State::Connected && current(c) == Some(controller)
                    })
                    .map(|c| c.handle())
                    .collect();
                if active_connectors.is_empty() {
                    active_connectors.push(con.handle());
                }
                let mode = if active_connectors.len() > 1 {
                    old.mode()
                        .ok_or("mirrored connectors lack a common active mode")?
                } else {
                    *con.modes()
                        .iter()
                        .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
                        .unwrap_or(&con.modes()[0])
                };
                let (w, h) = mode.size();
                let mut display = Self {
                    card: card.clone(),
                    old,
                    old_connectors,
                    active_connectors,
                    connector: con.clone(),
                    mode,
                    buffers: Vec::new(),
                    back: 0,
                    flip: Rc::new(Cell::new(Flip::Modeset)),
                    installed: false,
                    busy_since: None,
                };
                for _ in 0..2 {
                    let buffer =
                        card.create_dumb_buffer((w.into(), h.into()), DrmFourcc::Xrgb8888, 32)?;
                    let fb = card.add_framebuffer(&buffer, 24, 32).inspect_err(|_| {
                        let _ = card.destroy_dumb_buffer(buffer);
                    })?;
                    display.buffers.push((buffer, fb));
                }
                // Establish a working CRTC before advertising a socket or starting clients.
                // A card that can allocate buffers may still be unable to drive this head.
                card.map_dumb_buffer(&mut display.buffers[0].0)?.fill(0);
                display.modeset(0)?;
                display.back = 1;
                Ok(display)
            };
            match enable() {
                Ok(display) => displays.push(display),
                Err(e) => eprintln!("Cannot enable {:?}: {e}", con.handle()),
            }
        }
        if displays.is_empty() {
            return Err("no connected monitor with an available display controller".into());
        }
        Ok(displays)
    }
}

fn copy_rows(
    src: &[u8],
    stride: usize,
    dst: &mut [u8],
    pitch: usize,
    width: usize,
    height: usize,
) -> io::Result<()> {
    if width == 0
        || width > stride
        || width > pitch
        || src.len() / stride < height
        || dst.len() / pitch < height
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid scanout buffer layout",
        ));
    }
    for (from, to) in src
        .chunks_exact(stride)
        .zip(dst.chunks_exact_mut(pitch))
        .take(height)
    {
        to[..width].copy_from_slice(&from[..width]);
    }
    Ok(())
}

impl Target for Display {
    fn mode(&self) -> Mode {
        let (w, h) = self.mode.size();
        let hz = match self.mode.vrefresh() {
            0 => 60,
            hz => hz,
        };
        Mode {
            size: (w as i32, h as i32).into(),
            refresh: hz as i32 * 1000,
        }
    }
    fn name(&self) -> String {
        format!(
            "{}-{}",
            self.connector.interface().as_str(),
            self.connector.interface_id()
        )
    }
    fn ready(&self) -> bool {
        self.card.session.is_active() && self.flip.get().can_draw(Instant::now())
    }
    fn present(&mut self, image: &Canvas, changed: bool) -> Result<bool> {
        if self.flip.get() != Flip::Ready {
            // Resume or lost completion. Re-establish which buffer is on screen
            // before writing to the other one.
            self.modeset(self.back ^ 1)?;
        } else if !changed && self.busy_since.is_none() {
            return Ok(true);
        }
        let (buffer, fb) = &mut self.buffers[self.back];
        let pitch = buffer.pitch() as usize;
        {
            let mut map = self.card.map_dumb_buffer(buffer)?;
            // SAFETY: this is the initialized, owned XRGB8888 Pixman canvas.
            // Drawing has finished and the image stays borrowed throughout the copy.
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    image.data().cast::<u8>(),
                    image.height() * image.stride(),
                )
            };
            copy_rows(
                bytes,
                image.stride(),
                map.as_mut(),
                pitch,
                image.width() * 4,
                image.height(),
            )?;
        }
        let now = Instant::now();
        match self
            .card
            .page_flip(self.old.handle(), *fb, PageFlipFlags::EVENT, None)
        {
            Ok(()) => self.flip.set(Flip::Pending(now)),
            Err(e) if retryable(&e) => {
                if self.busy_since.get_or_insert(now).elapsed() < FLIP_TIMEOUT {
                    return Ok(false);
                }
                self.modeset(self.back)?;
            }
            Err(e) => return Err(e.into()),
        }
        self.busy_since = None;
        self.back ^= 1;
        Ok(true)
    }
}
impl Drop for Display {
    fn drop(&mut self) {
        if self.installed && self.card.session.is_active() {
            let old = self.old;
            if let Err(e) = self.card.set_crtc(
                old.handle(),
                old.framebuffer(),
                old.position(),
                &self.old_connectors,
                old.mode(),
            ) {
                eprintln!("Unable to restore {}: {e}", self.name());
            }
        }
        for (buffer, fb) in self.buffers.drain(..) {
            let _ = self.card.destroy_framebuffer(fb);
            let _ = self.card.destroy_dumb_buffer(buffer);
        }
    }
}

// Releases can occur on another VT. Don't leave a shortcut modifier or a
// pointer grab active when the user comes back.
fn release_input(state: &mut WindowMaker) {
    let time = state.start_time.elapsed().as_millis() as u32;
    let kb = state.seat.get_keyboard().unwrap();
    for key in kb.pressed_keys() {
        kb.input(
            state,
            key,
            KeyState::Released,
            SERIAL_COUNTER.next_serial(),
            time,
            |s, _, _| {
                if s.intercepted.remove(&key) {
                    FilterResult::Intercept(())
                } else {
                    FilterResult::Forward
                }
            },
        );
    }
    state.intercepted.clear();
    state.pressed_frame = None;
    state.snap_preview = None;
    let ptr = state.seat.get_pointer().unwrap();
    state.shell.cancel_pointer_actions();
    if state.groups.selecting() {
        state.groups.clear();
    }
    for button in std::mem::take(&mut state.forwarded_buttons) {
        ptr.button(
            state,
            &ButtonEvent {
                button,
                state: ButtonState::Released,
                serial: SERIAL_COUNTER.next_serial(),
                time,
            },
        );
    }
    ptr.unset_grab(state, SERIAL_COUNTER.next_serial(), time);
    ptr.frame(state);
}

pub fn init(events: &mut EventLoop<CalloopData>, data: &mut CalloopData) -> Result<()> {
    let (session, notifier) = LibSeatSession::new()?;
    let flips = Rc::new(RefCell::new(Vec::<Rc<Cell<Flip>>>::new()));
    let status = flips.clone();
    let input = Rc::new(RefCell::new(None::<Libinput>));
    let context = input.clone();
    events
        .handle()
        .insert_source(notifier, move |event, _, data| match event {
            SessionEvent::PauseSession => {
                data.state.cancel_hot_corner();
                for flip in status.borrow().iter() {
                    flip.set(Flip::Paused);
                }
                if let Some(input) = context.borrow_mut().as_mut() {
                    input.suspend();
                }
                release_input(&mut data.state);
            }
            SessionEvent::ActivateSession => {
                if let Some(input) = context.borrow_mut().as_mut() {
                    if input.resume().is_err() {
                        data.failure = Some("cannot resume libinput".into());
                        data.state.loop_signal.stop();
                        return;
                    }
                }
                for flip in status.borrow().iter() {
                    flip.set(Flip::Modeset);
                }
                data.state.needs_redraw = true;
            }
        })?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !session.is_active() {
        if Instant::now() >= deadline {
            return Err("timed out waiting for libseat activation".into());
        }
        events.dispatch(Duration::from_millis(100), data)?;
    }
    let seat = session.seat();
    let mut cards = all_gpus(&seat)?;
    let primary = primary_gpu(&seat)?;
    cards.sort_by_key(|p| Some(p) != primary.as_ref());
    let displays = cards
        .iter()
        .find_map(|path| match Display::open(session.clone(), path) {
            Ok(display) => Some(display),
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                None
            }
        })
        .ok_or_else(|| format!("no usable KMS output on {seat}"))?;
    let card = displays[0].card.clone();
    let controllers: Vec<_> = displays
        .iter()
        .map(|d| (d.old.handle(), d.flip.clone()))
        .collect();
    flips
        .borrow_mut()
        .extend(displays.iter().map(|d| d.flip.clone()));
    events.handle().insert_source(
        Generic::new(card, Interest::READ, Trigger::Level),
        move |_, card, _| {
            for event in card.receive_events()? {
                if let control::Event::PageFlip(e) = event {
                    if let Some((_, flip)) =
                        controllers.iter().find(|(handle, _)| *handle == e.crtc)
                    {
                        if matches!(flip.get(), Flip::Pending(_)) {
                            flip.set(Flip::Ready);
                        }
                    }
                }
            }
            Ok(PostAction::Continue)
        },
    )?;
    let mut libinput = Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()));
    libinput
        .udev_assign_seat(&seat)
        .map_err(|_| "cannot assign libinput seat")?;
    *input.borrow_mut() = Some(libinput.clone());
    data.state.session = Some(session.clone());
    events.handle().insert_source(
        LibinputInputBackend::new(libinput),
        move |event, _, data| {
            if !session.is_active() {
                return;
            }
            // One Wayland seat may have multiple physical keyboards and mice.
            // Forward only the first press and the last release for each code.
            match &event {
                InputEvent::Keyboard { event }
                    if event.seat_key_count() != u32::from(event.state() == KeyState::Pressed) =>
                {
                    return
                }
                InputEvent::PointerButton { event }
                    if event.seat_button_count()
                        != u32::from(event.state() == ButtonState::Pressed) =>
                {
                    return
                }
                _ => (),
            }
            data.state.process_input_event(event);
            data.state.needs_redraw = true;
        },
    )?;
    software::init(events, data, displays)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flip_waits_for_completion_and_recovers_after_timeout() {
        let t = Instant::now();
        assert!(Flip::Modeset.can_draw(t));
        assert!(Flip::Ready.can_draw(t));
        assert!(!Flip::Paused.can_draw(t + FLIP_TIMEOUT));
        assert!(!Flip::Pending(t).can_draw(t));
        assert!(Flip::Pending(t).can_draw(t + FLIP_TIMEOUT));
        assert!(retryable(&io::ErrorKind::WouldBlock.into()));
        assert!(retryable(
            &smithay::reexports::rustix::io::Errno::BUSY.into()
        ));
        assert!(!retryable(&io::ErrorKind::PermissionDenied.into()));
    }
    #[test]
    fn different_row_padding_is_not_copied() {
        let mut fb = [9u8; 12];
        copy_rows(&[1, 2, 3, 4, 0, 5, 6, 7, 8, 0], 5, &mut fb, 6, 4, 2).unwrap();
        assert_eq!(fb, [1, 2, 3, 4, 9, 9, 5, 6, 7, 8, 9, 9]);
        assert!(copy_rows(&[1; 7], 4, &mut fb, 6, 4, 2).is_err());
        assert!(copy_rows(&[1; 8], 4, &mut fb, 3, 4, 2).is_err());
    }
}
