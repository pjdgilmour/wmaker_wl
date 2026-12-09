//! Window Maker's interval and rectangle intersection rules.
#![forbid(unsafe_code)]
use std::ffi::c_int;

#[expect(non_snake_case, reason = "Original C entry point")]
#[inline(always)]
pub fn calcIntersectionLength(p1: c_int, l1: c_int, p2: c_int, l2: c_int) -> c_int {
    let (a, width_a, b, width_b) = if p1 <= p2 {
        (p1, l1, p2, l2)
    } else {
        (p2, l2, p1, l1)
    };
    let end_a = a.wrapping_add(width_a);
    if end_a < b {
        0
    } else if b.wrapping_add(width_b) < end_a {
        width_b
    } else {
        end_a.wrapping_sub(b)
    }
}

#[expect(
    non_snake_case,
    clippy::too_many_arguments,
    reason = "Original C entry point"
)]
#[inline(always)]
pub fn calcIntersectionArea(
    x1: c_int,
    y1: c_int,
    w1: c_int,
    h1: c_int,
    x2: c_int,
    y2: c_int,
    w2: c_int,
    h2: c_int,
) -> c_int {
    calcIntersectionLength(x1, w1, x2, w2).wrapping_mul(calcIntersectionLength(y1, h1, y2, h2))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_monitor_edge() {
        assert_eq!(calcIntersectionLength(-1920, 1920, 0, 2560), 0);
        assert_eq!(
            calcIntersectionArea(-100, 25, 200, 160, 0, 0, 2560, 1440),
            16000
        );
    }
    #[test]
    fn contained_and_reversed_intervals() {
        assert_eq!(calcIntersectionLength(4, 6, -2, 40), 6);
        assert_eq!(calcIntersectionLength(-2, 40, 4, 6), 6);
    }
}
