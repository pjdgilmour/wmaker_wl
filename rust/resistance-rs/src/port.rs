// SPDX-License-Identifier: GPL-2.0-or-later
//! Directional resistance and attraction from updateWindowPosition in moveres.c.
#![forbid(unsafe_code)]

use crate::AxisEdges;

/// Resolve a drag along one axis. The requested position follows the pointer,
/// while actual can lag behind it as the frame sticks to an edge.
#[inline(always)]
pub fn wm_resist_axis(
    requested: i32,
    length: i32,
    actual: i32,
    delta: i32,
    edges: AxisEdges,
    resist: i32,
    attract: i32,
) -> i32 {
    if resist > 0 {
        let within = |pos: i32, edge: i32| {
            pos >= edge.wrapping_sub(resist) && pos <= edge.wrapping_add(resist)
        };

        // The trailing edge wins when both sides match. The C implementation
        // tests this side last and overwrites its first decision.
        let end = requested.wrapping_add(length);
        let before = edges.end_before;
        let after = edges.end_after;
        if end.wrapping_sub(before) < after.wrapping_sub(end) {
            if attract != 0 && within(end, before) {
                return before.wrapping_sub(length);
            }
        } else if (attract != 0 && within(end, after))
            || (delta > 0 && end >= after && end <= after.wrapping_add(resist))
        {
            return after.wrapping_sub(length);
        }

        let before = edges.start_before;
        let after = edges.start_after;
        if requested.wrapping_sub(before) < after.wrapping_sub(requested) {
            if (attract != 0 && within(requested, before))
                || (delta < 0 && requested <= before && requested >= before.wrapping_sub(resist))
            {
                return before;
            }
        } else if attract != 0 && within(requested, after) {
            return after;
        }
    }

    // Reversing the pointer only releases the window once it catches up.
    if (delta > 0 && requested > actual) || (delta < 0 && requested.wrapping_sub(actual) < 0) {
        requested
    } else {
        actual
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: AxisEdges = AxisEdges {
        start_before: 0,
        start_after: 810,
        end_before: -10,
        end_after: 800,
    };

    #[test]
    fn resistance_includes_the_threshold_and_waits_on_reversal() {
        assert_eq!(wm_resist_axis(-10, 100, 3, -13, SCREEN, 10, 0), 0);
        assert_eq!(wm_resist_axis(-11, 100, 0, -1, SCREEN, 10, 0), -11);
        assert_eq!(wm_resist_axis(707, 100, 700, -1, SCREEN, 10, 0), 700);
        assert_eq!(wm_resist_axis(699, 100, 700, -8, SCREEN, 10, 0), 699);
    }

    #[test]
    fn attraction_works_inside_the_output_and_on_a_stationary_axis() {
        assert_eq!(wm_resist_axis(4, 100, 5, -1, SCREEN, 10, 0), 4);
        assert_eq!(wm_resist_axis(4, 100, 5, -1, SCREEN, 10, 1), 0);
        assert_eq!(wm_resist_axis(694, 100, 694, 0, SCREEN, 10, 1), 700);
        assert_eq!(wm_resist_axis(4, 790, 5, -1, SCREEN, 10, 1), 10);
    }
}
