// SPDX-License-Identifier: GPL-2.0-or-later
//! Snap direction and preview geometry shared by moveres.c and the Wayland compositor.
#![forbid(unsafe_code)]
use crate::SnapRect;

// Values follow MoveData.snap in moveres.c. The order of comparisons is
// significant for narrow displays where corner detection zones overlap.
pub const NONE: i32 = 0;
pub const LEFT: i32 = 1;
pub const RIGHT: i32 = 2;
pub const TOP: i32 = 3;
pub const BOTTOM: i32 = 4;
pub const TOPLEFT: i32 = 5;
pub const TOPRIGHT: i32 = 6;
pub const BOTTOMLEFT: i32 = 7;
pub const BOTTOMRIGHT: i32 = 8;

pub fn wm_snap_direction(x: i32, y: i32, width: i32, height: i32, edge: i32, corner: i32) -> i32 {
    let right = width.wrapping_sub(corner);
    let bottom = height.wrapping_sub(corner);
    if x < corner && y < corner {
        TOPLEFT
    } else if x < corner && y >= bottom {
        BOTTOMLEFT
    } else if x < edge {
        LEFT
    } else if x >= right && y < corner {
        TOPRIGHT
    } else if x >= right && y >= bottom {
        BOTTOMRIGHT
    } else if x >= width.wrapping_sub(edge) {
        RIGHT
    } else if y < edge {
        TOP
    } else if y >= height.wrapping_sub(edge) {
        BOTTOM
    } else {
        NONE
    }
}

pub fn wm_snap_rect(
    direction: i32,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximize: i32,
) -> SnapRect {
    let mut rect = SnapRect {
        x,
        y,
        width,
        height,
    };
    if matches!(
        direction,
        LEFT | RIGHT | TOPLEFT | TOPRIGHT | BOTTOMLEFT | BOTTOMRIGHT
    ) {
        rect.width /= 2;
    }
    if matches!(
        direction,
        BOTTOM | TOPLEFT | TOPRIGHT | BOTTOMLEFT | BOTTOMRIGHT
    ) || (direction == TOP && maximize == 0)
    {
        rect.height /= 2;
    }
    if matches!(direction, RIGHT | TOPRIGHT | BOTTOMRIGHT) {
        rect.x = x.wrapping_add(rect.width as i32);
    }
    if matches!(direction, BOTTOM | BOTTOMLEFT | BOTTOMRIGHT) {
        rect.y = y.wrapping_add(rect.height as i32);
    }
    rect
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corners_take_precedence() {
        let direction = |x, y| wm_snap_direction(x, y, 1920, 1080, 1, 10);
        assert_eq!(direction(1910, 1070), BOTTOMRIGHT);
        assert_eq!(direction(1919, 1069), RIGHT);
        assert_eq!(direction(1, 10), NONE);
        assert_eq!(direction(9, 0), TOPLEFT);
        assert_eq!(direction(10, 0), TOP);
    }
    #[test]
    fn halves_truncate_and_top_can_maximize() {
        let rect = wm_snap_rect(BOTTOMRIGHT, -1365, 24, 1365, 767, 1);
        assert_eq!(
            (rect.x, rect.y, rect.width, rect.height),
            (-683, 407, 682, 383)
        );
        assert_eq!(wm_snap_rect(TOP, 0, 0, 1024, 768, 1).height, 768);
        assert_eq!(wm_snap_rect(TOP, 0, 0, 1024, 768, 0).height, 384);
    }
}
