//! C ABI for `snap.c`: drop-in replacements with the original names and signatures, generated
//! by rust-anything from `rust-anything.json`. All of the crate's `unsafe` code lives in this file.

pub mod port;

/// `SnapRect` as C lays it out: passed and returned by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SnapRect {
    pub x: std::ffi::c_int,
    pub y: std::ffi::c_int,
    pub width: std::ffi::c_uint,
    pub height: std::ffi::c_uint,
}

/// `int wm_snap_direction(int x, int y, int width, int height, int edge, int corner)` (`snap.c:40`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wm_snap_direction(
    x: std::ffi::c_int,
    y: std::ffi::c_int,
    width: std::ffi::c_int,
    height: std::ffi::c_int,
    edge: std::ffi::c_int,
    corner: std::ffi::c_int,
) -> std::ffi::c_int {
    port::wm_snap_direction(x, y, width, height, edge, corner)
}

/// `wm_snap_direction` as `rust_anything_wm_snap_direction`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wm_snap_direction(
    x: std::ffi::c_int,
    y: std::ffi::c_int,
    width: std::ffi::c_int,
    height: std::ffi::c_int,
    edge: std::ffi::c_int,
    corner: std::ffi::c_int,
) -> std::ffi::c_int {
    port::wm_snap_direction(x, y, width, height, edge, corner)
}

/// `SnapRect wm_snap_rect(int direction, int x, int y, unsigned int width, unsigned int height, int maximize)` (`snap.c:63`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wm_snap_rect(
    direction: std::ffi::c_int,
    x: std::ffi::c_int,
    y: std::ffi::c_int,
    width: std::ffi::c_uint,
    height: std::ffi::c_uint,
    maximize: std::ffi::c_int,
) -> crate::SnapRect {
    port::wm_snap_rect(direction, x, y, width, height, maximize)
}

/// `wm_snap_rect` as `rust_anything_wm_snap_rect`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wm_snap_rect(
    direction: std::ffi::c_int,
    x: std::ffi::c_int,
    y: std::ffi::c_int,
    width: std::ffi::c_uint,
    height: std::ffi::c_uint,
    maximize: std::ffi::c_int,
) -> crate::SnapRect {
    port::wm_snap_rect(direction, x, y, width, height, maximize)
}
