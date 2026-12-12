// SPDX-License-Identifier: GPL-2.0-or-later
//! HotCornerShortcuts.c and src/event.c, in per-output logical coordinates.
use crate::{plist::Value, WindowMaker};
use smithay::utils::{Logical, Point, Rectangle};
use std::time::{Duration, Instant};

type Pos = Point<i32, Logical>;
type Rect = Rectangle<i32, Logical>;

/// The pending action belongs to this preferences snapshot. Reloading
/// preferences drops it, even if the new command uses the same corner.
pub struct Corners {
    actions: [Option<String>; 4],
    edge: i32,
    delay: Duration,
    active: Option<(Rect, usize)>,
    deadline: Option<Instant>,
}

impl Corners {
    pub fn load(wm: &Value) -> Self {
        let enabled = wm
            .get("HotCorners")
            .string()
            .is_some_and(|s| matches!(s.to_ascii_lowercase().as_str(), "yes" | "true" | "1"));
        let commands = wm.get("HotCornerActions").array();
        let actions = if enabled && commands.len() == 4 {
            std::array::from_fn(|i| {
                commands[i]
                    .string()
                    .filter(|s| !s.trim().is_empty() && !s.eq_ignore_ascii_case("None"))
                    .map(str::to_owned)
            })
        } else {
            Default::default()
        };
        let number = |key| wm.get(key).string()?.parse::<u32>().ok();
        Self {
            actions,
            edge: number("HotCornerEdge").unwrap_or(2).clamp(2, 10) as i32,
            delay: Duration::from_millis(number("HotCornerDelay").unwrap_or(250).into()),
            active: None,
            deadline: None,
        }
    }

    fn corner(&self, rect: Rect, pos: Pos) -> Option<usize> {
        if !rect.contains(pos) {
            return None;
        }
        // Match get_corner exactly, including its inclusive left/top limits.
        let local = pos - rect.loc;
        let right = local.x > self.edge;
        let bottom = local.y > self.edge;
        if (right && local.x < rect.size.w - self.edge)
            || (bottom && local.y < rect.size.h - self.edge)
        {
            return None;
        }
        Some(usize::from(right) + 2 * usize::from(bottom))
    }

    fn motion(&mut self, rect: Rect, pos: Pos, now: Instant) {
        let next = self
            .corner(rect, pos)
            .filter(|&i| self.actions[i].is_some())
            .map(|i| (rect, i));
        if next != self.active {
            self.active = next;
            self.deadline = next.map(|_| now + self.delay);
        }
    }

    fn due(&mut self, rect: Rect, pos: Pos, now: Instant) -> Option<&str> {
        let (output, index) = self.active?;
        if now < self.deadline? {
            return None;
        }
        // Keep the active corner latched until the pointer leaves it.
        self.deadline = None;
        if rect != output || self.corner(rect, pos) != Some(index) {
            return None;
        }
        self.actions[index].as_deref()
    }
}

impl WindowMaker {
    fn corner_blocked(&self) -> bool {
        self.classic
            || self.shell.menu.is_some()
            || self.pressed_frame.is_some()
            || self.shell.captured.is_some()
            || self.seat.get_pointer().is_none_or(|p| p.is_grabbed())
    }

    pub(crate) fn cancel_hot_corner(&mut self) {
        self.preferences.corners.deadline = None;
    }

    /// Only actual pointer events arm an action. Output rescaling and focus
    /// changes can reposition the pointer without a physical movement.
    pub(crate) fn hot_corner_motion(&mut self, pos: Pos) {
        if self.preferences.corners.actions.iter().all(Option::is_none) {
            return;
        }
        let output = self.output_at(pos);
        self.preferences.corners.motion(output, pos, Instant::now());
        if self.corner_blocked() {
            self.cancel_hot_corner();
        }
    }

    /// All backends already wake calloop on each frame. Check elapsed time
    /// there, including when the pointer has stopped and no repaint is due.
    pub(crate) fn hot_corner_tick(&mut self) {
        if self.preferences.corners.deadline.is_none() {
            return;
        }
        if self.corner_blocked() {
            self.cancel_hot_corner();
            return;
        }
        let pos = self
            .seat
            .get_pointer()
            .unwrap()
            .current_location()
            .to_i32_floor();
        let rect = self.output_at(pos);
        if let Some(command) = self.preferences.corners.due(rect, pos, Instant::now()) {
            // Only user-configured commands, never data from a client surface.
            let args = ["/bin/sh".into(), "-c".into(), command.to_owned()];
            if let Err(e) = self.launch(&args, None) {
                eprintln!("Could not launch hot corner command: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config(s: &str) -> Corners {
        Corners::load(&crate::plist::parse(s).unwrap())
    }
    fn screen(x: i32) -> Rect {
        Rect::new((x, 0).into(), (800, 600).into())
    }

    #[test]
    fn disabled_by_default_and_invalid_lists_do_not_arm() {
        for s in [
            "{HotCornerActions=(a,b,c,d);}",
            "{HotCorners=YES;HotCornerActions=(one,two);}",
            r#"{HotCorners=YES;HotCornerActions=(NONE,"",nOnE,"  ");}"#,
        ] {
            let corners = config(s);
            assert!(corners.actions.iter().all(Option::is_none));
        }
    }

    #[test]
    fn classic_thresholds_are_relative_to_each_output() {
        let corners = config("{}");
        for x in [-800, 0, 800] {
            let rect = screen(x);
            for (px, py, index) in [(2, 2, 0), (798, 2, 1), (2, 598, 2), (798, 598, 3)] {
                assert_eq!(corners.corner(rect, (x + px, py).into()), Some(index));
            }
            for (px, py) in [(3, 2), (2, 3), (797, 0), (0, 597), (-1, 0), (800, 599)] {
                assert_eq!(corners.corner(rect, (x + px, py).into()), None);
            }
        }
    }

    #[test]
    fn dwell_once_per_visit_and_cancel_on_departure() {
        let mut c = config("{HotCorners=YES; HotCornerActions=(a,b,c,d);}");
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        let r = screen(0);
        let p = (0, 0).into();
        assert_eq!(c.due(r, p, at(0)), None);
        c.motion(r, p, at(0));
        c.motion(r, (1, 1).into(), at(220));
        assert_eq!(c.due(r, p, at(249)), None);
        assert_eq!(c.due(r, p, at(250)), Some("a"));
        c.motion(r, p, at(290));
        assert_eq!(c.due(r, p, at(700)), None);
        c.motion(r, (799, 0).into(), at(710));
        c.motion(r, (400, 300).into(), at(940));
        assert_eq!(c.due(r, (799, 0).into(), at(1000)), None);
        c.motion(r, p, at(1100));
        c.motion(screen(800), (800, 0).into(), at(1200));
        assert_eq!(c.due(screen(800), (800, 0).into(), at(1350)), None);
        assert_eq!(c.due(screen(800), (800, 0).into(), at(1450)), Some("a"));
    }
}
