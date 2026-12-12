// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright (c) 1997-2003 Alfredo K. Kojima, 1998-2003 Dan Pascu,
// 2009-2023 Window Maker Team.
//! Clip workspace buttons in local icon coordinates.
#![forbid(unsafe_code)]

use crate::{ClipLine, ClipTriangle};

pub const CLIP_IDLE: i32 = 0;
pub const CLIP_REWIND: i32 = 1;
pub const CLIP_FORWARD: i32 = 2;
pub const CLIP_BUTTON_SIZE: i32 = 23;

fn scaled(size: i32, value: i32) -> i32 {
    (i64::from(size) * i64::from(value) / 64) as i32
}

/// Corner extent and x offset of the workspace title.
pub fn wm_clip_size(size: i32) -> i32 {
    scaled(size, CLIP_BUTTON_SIZE)
}

/// Both diagonals include the boundary. The two extra units in the hit
/// area are applied before scaling, independently of the bevel geometry.
pub fn wm_clip_button(size: i32, px: i32, py: i32) -> i32 {
    if px < 0 || py < 0 || px >= size || py >= size {
        return CLIP_IDLE;
    }
    let threshold = size - 1 - scaled(size, CLIP_BUTTON_SIZE + 2);
    if px - py >= threshold {
        CLIP_FORWARD
    } else if py - px >= threshold {
        CLIP_REWIND
    } else {
        CLIP_IDLE
    }
}

/// Three vertices in drawing order. A nonzero background selects the
/// white highlight beneath a pressed button instead of the arrow itself.
pub fn wm_clip_triangle(size: i32, direction: i32, background: i32) -> ClipTriangle {
    if size <= 0 {
        return ClipTriangle::default();
    }
    let extent = wm_clip_size(size);
    let arrow = extent - 15;
    let (x0, y0, x1, y1, x2, y2) = match (direction, background != 0) {
        (CLIP_FORWARD, true) => (size - extent + 1, 1, size - 2, 1, size - 2, extent - 1),
        (CLIP_REWIND, true) => (1, size - extent, extent, size - 2, 1, size - 2),
        (CLIP_FORWARD, false) => (size - 5 - arrow, 5, size - 6, 5, size - 6, 4 + arrow),
        (CLIP_REWIND, false) => (5, size - 5 - arrow, 5, size - 6, 4 + arrow, size - 6),
        _ => return ClipTriangle::default(),
    };
    ClipTriangle {
        x0,
        y0,
        x1,
        y1,
        x2,
        y2,
    }
}

/// Twelve bevel lines in wClipMakeTile order. Negative effects subtract,
/// positive effects add, and zero selects a solid black line.
#[inline(always)]
pub fn wm_clip_bevel(size: i32, index: i32) -> ClipLine {
    if size <= 0 {
        return ClipLine::default();
    }
    let pt = wm_clip_size(size);
    let tp = size - 1 - pt;
    let arrow = pt - 15;
    let (x0, y0, x1, y1, effect) = match index {
        0 => (tp, 0, size - 2, pt - 1, -60),
        1 => (tp - 1, 0, size - 1, pt + 1, 0),
        2 => (tp, 2, size - 3, pt, 80),
        3 => (size - 7 - arrow, 4, size - 5, 4, -60),
        4 => (size - 6 - arrow, 5, size - 5, 6 + arrow, -60),
        5 => (size - 5, 4, size - 5, 6 + arrow, 80),
        6 => (2, tp + 2, pt - 2, size - 3, 60),
        7 => (0, tp - 1, pt + 1, size - 1, 0),
        8 => (0, tp - 2, pt + 1, size - 2, -80),
        9 => (4, size - 7 - arrow, 4, size - 5, -60),
        10 => (5, size - 6 - arrow, 6 + arrow, size - 5, -60),
        11 => (4, size - 5, 6 + arrow, size - 5, 80),
        _ => return ClipLine::default(),
    };
    ClipLine {
        x0,
        y0,
        x1,
        y1,
        effect,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_boundaries_and_outer_edges() {
        for size in 16..=512 {
            let corner = size - 1 - 25 * size / 64;
            assert_eq!(wm_clip_button(size, corner, 0), CLIP_FORWARD);
            assert_eq!(wm_clip_button(size, 0, corner), CLIP_REWIND);
            assert_eq!(wm_clip_button(size, corner, 1), CLIP_IDLE);
            assert_eq!(wm_clip_button(size, 1, corner), CLIP_IDLE);
            assert_eq!(wm_clip_button(size, size, 0), CLIP_IDLE);
            assert_eq!(wm_clip_button(size, -1, size - 1), CLIP_IDLE);
        }
    }

    #[test]
    fn default_arrows_and_pressed_backgrounds() {
        let points = |direction, bg| {
            let t = wm_clip_triangle(64, direction, bg);
            [t.x0, t.y0, t.x1, t.y1, t.x2, t.y2]
        };
        assert_eq!(points(CLIP_FORWARD, 0), [51, 5, 58, 5, 58, 12]);
        assert_eq!(points(CLIP_REWIND, 0), [5, 51, 5, 58, 12, 58]);
        assert_eq!(points(CLIP_FORWARD, 1), [42, 1, 62, 1, 62, 22]);
        assert_eq!(points(CLIP_REWIND, 1), [1, 41, 23, 62, 1, 62]);
    }

    #[test]
    fn asymmetric_bevel_and_small_icon_offsets() {
        assert_eq!(wm_clip_size(64), 23);
        assert_eq!(wm_clip_size(48), 17);
        assert_eq!(wm_clip_triangle(32, CLIP_REWIND, 0).x2, 0);
        assert_eq!(wm_clip_bevel(64, 6).effect, 60);
        assert_eq!(wm_clip_bevel(64, 8).effect, -80);
        assert_eq!(wm_clip_bevel(64, 7).y0, 39);
    }
}
