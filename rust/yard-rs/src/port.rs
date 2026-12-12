// SPDX-License-Identifier: GPL-2.0-or-later
//! Window Maker's icon yard, extracted from placement.c and actions.c.
//! Coordinates refer to the head's usable area after reserving the Dock.
#![forbid(unsafe_code)]
use crate::{IconGrid, IconPoint};

pub const VERTICAL: i32 = 1;
pub const TOP: i32 = 2;
pub const RIGHT: i32 = 4;

pub fn wm_icon_grid(x1: i32, y1: i32, x2: i32, y2: i32, size: i32, yard: i32) -> IconGrid {
    if size <= 0 {
        return IconGrid::default();
    }
    let cols = x2.wrapping_sub(x1) / size;
    let rows = y2.wrapping_sub(y1) / size;
    let (primary, secondary) = if yard & VERTICAL != 0 {
        (rows, cols)
    } else {
        (cols, rows)
    };
    let right = yard & RIGHT != 0;
    let top = yard & TOP != 0;
    IconGrid {
        primary,
        secondary,
        xo: if right { x2.wrapping_sub(size) } else { x1 },
        yo: if top { y1 } else { y2.wrapping_sub(size) },
        xs: if right { -1 } else { 1 },
        ys: if top { 1 } else { -1 },
    }
}

pub fn wm_icon_point(grid: IconGrid, size: i32, yard: i32, pi: i32, si: i32) -> IconPoint {
    let (col, row) = if yard & VERTICAL != 0 {
        (si, pi)
    } else {
        (pi, si)
    };
    IconPoint {
        x: grid
            .xo
            .wrapping_add(grid.xs.wrapping_mul(col.wrapping_mul(size))),
        y: grid
            .yo
            .wrapping_add(grid.ys.wrapping_mul(row.wrapping_mul(size))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anchored_to_far_edge_with_remainder() {
        let grid = wm_icon_grid(-1370, 10, 0, 778, 64, RIGHT);
        assert_eq!((grid.primary, grid.secondary), (21, 12));
        assert_eq!(
            wm_icon_point(grid, 64, RIGHT, 1, 0),
            IconPoint { x: -128, y: 714 }
        );
    }
    #[test]
    fn top_vertical() {
        let yard = VERTICAL | TOP;
        let grid = wm_icon_grid(10, 20, 410, 340, 64, yard);
        assert_eq!((grid.primary, grid.secondary), (5, 6));
        assert_eq!(
            wm_icon_point(grid, 64, yard, 1, 2),
            IconPoint { x: 138, y: 84 }
        );
    }
}
