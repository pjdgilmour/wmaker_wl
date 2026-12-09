//! C ABI for `geometry.c`: drop-in replacements with the original names and signatures, generated
//! by rust-anything from `rust-anything.json`. All of the crate's `unsafe` code lives in this file.

pub mod port;

/// `int calcIntersectionLength(int p1, int l1, int p2, int l2)` (`geometry.c:22`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn calcIntersectionLength(
    p1: std::ffi::c_int,
    l1: std::ffi::c_int,
    p2: std::ffi::c_int,
    l2: std::ffi::c_int,
) -> std::ffi::c_int {
    port::calcIntersectionLength(p1, l1, p2, l2)
}

/// `calcIntersectionLength` as `rust_anything_calcIntersectionLength`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_calcIntersectionLength(
    p1: std::ffi::c_int,
    l1: std::ffi::c_int,
    p2: std::ffi::c_int,
    l2: std::ffi::c_int,
) -> std::ffi::c_int {
    port::calcIntersectionLength(p1, l1, p2, l2)
}

/// `int calcIntersectionArea(int x1, int y1, int w1, int h1, int x2, int y2, int w2, int h2)` (`geometry.c:47`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn calcIntersectionArea(
    x1: std::ffi::c_int,
    y1: std::ffi::c_int,
    w1: std::ffi::c_int,
    h1: std::ffi::c_int,
    x2: std::ffi::c_int,
    y2: std::ffi::c_int,
    w2: std::ffi::c_int,
    h2: std::ffi::c_int,
) -> std::ffi::c_int {
    port::calcIntersectionArea(x1, y1, w1, h1, x2, y2, w2, h2)
}

/// `calcIntersectionArea` as `rust_anything_calcIntersectionArea`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_calcIntersectionArea(
    x1: std::ffi::c_int,
    y1: std::ffi::c_int,
    w1: std::ffi::c_int,
    h1: std::ffi::c_int,
    x2: std::ffi::c_int,
    y2: std::ffi::c_int,
    w2: std::ffi::c_int,
    h2: std::ffi::c_int,
) -> std::ffi::c_int {
    port::calcIntersectionArea(x1, y1, w1, h1, x2, y2, w2, h2)
}
