// SPDX-License-Identifier: GPL-2.0-or-later
//! Delayed raise for focus-follows-pointer, matching src/event.c.
use crate::{
    frame::{shown, Target},
    WindowMaker,
};
use smithay::desktop::Window;
use std::time::{Duration, Instant};

/// Start once on entry, keep the original deadline during motion and
/// invalidate it on leave. Zero is the OFF button in WPrefs.app/Focus.c.
fn update<T: PartialEq>(
    pending: &mut Option<(T, Instant)>,
    candidate: Option<T>,
    delay_ms: u32,
    now: Instant,
) -> Option<T> {
    let Some(window) = candidate.filter(|_| delay_ms != 0) else {
        *pending = None;
        return None;
    };
    match pending {
        Some((last, entered)) if *last == window => {
            if now.duration_since(*entered) >= Duration::from_millis(u64::from(delay_ms)) {
                *pending = None;
                return Some(window);
            }
        }
        _ => *pending = Some((window, now)),
    }
    None
}

impl WindowMaker {
    fn raise_candidate(&self) -> Option<Window> {
        if self.classic
            || !self.preferences.sloppy_focus
            || self.preferences.raise_delay == 0
            || self.shell.menu.is_some()
            || self.shell.captured.is_some()
            || self.pressed_frame.is_some()
        {
            return None;
        }
        #[cfg(feature = "drm")]
        {
            use smithay::backend::session::Session;
            if self.session.as_ref().is_some_and(|s| !s.is_active()) {
                return None;
            }
        }
        let pointer = self.seat.get_pointer()?;
        let keyboard = self.seat.get_keyboard()?;
        if pointer.is_grabbed() || keyboard.is_grabbed() {
            return None;
        }
        let focus = keyboard.current_focus()?;
        // Most often the focused window is already on top; avoid walking
        // surface trees on every frame in that case.
        let top = self.space.elements().rev().find(|w| shown(w))?;
        if top.toplevel()?.wl_surface() == &focus {
            return None;
        }
        let window = match self.target(pointer.current_location())? {
            Target::Frame(w, _) | Target::Surface(w, ..) => w,
        };
        (shown(&window) && window.toplevel()?.wl_surface() == &focus).then_some(window)
    }

    pub(crate) fn raise_tick(&mut self) {
        let now = Instant::now();
        self.needs_redraw |= self.groups.finish_flash(now);
        self.needs_redraw |= self
            .groups
            .tick_icons(now, self.preferences.disable_blinking, |w| {
                !self.preferences.disable_miniwindows && !shown(w)
            });
        let candidate = self.raise_candidate();
        if let Some(window) = update(
            &mut self.pending_raise,
            candidate,
            self.preferences.raise_delay,
            Instant::now(),
        ) {
            // Sloppy focus already delivered keyboard activation. Stacking
            // should not change focus, unshade, or restore a miniature.
            crate::stacking::move_in_level(&window, false);
            self.space.raise_element(&window, false);
            crate::stacking::restack(&mut self.space);
            self.needs_redraw = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_or_interrupted_raise_forgets_the_previous_window() {
        let start = Instant::now();
        let later = start + Duration::from_millis(100);
        let mut pending = None;
        assert_eq!(update(&mut pending, Some(1), 0, start), None);
        assert!(pending.is_none());
        update(&mut pending, Some(1), 100, start);
        assert_eq!(update(&mut pending, None, 100, later), None);
        assert!(pending.is_none());
        assert_eq!(update(&mut pending, Some(1), 100, later), None);
    }

    #[test]
    fn switching_windows_restarts_the_timer_but_motion_does_not() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut pending = None;
        assert_eq!(update(&mut pending, Some(1), 350, at(0)), None);
        assert_eq!(update(&mut pending, Some(2), 350, at(300)), None);
        assert_eq!(update(&mut pending, Some(2), 350, at(649)), None);
        assert_eq!(update(&mut pending, Some(2), 350, at(650)), Some(2));
        assert!(pending.is_none());
    }
}
