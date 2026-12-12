//! C ABI for `resistance.c`: drop-in replacements with the original names and signatures, generated
//! by rust-anything from `rust-anything.json`. All of the crate's `unsafe` code lives in this file.

pub mod port;

/// `AxisEdges` as C lays it out: passed and returned by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AxisEdges {
    pub start_before: std::ffi::c_int,
    pub start_after: std::ffi::c_int,
    pub end_before: std::ffi::c_int,
    pub end_after: std::ffi::c_int,
}

/// `int wm_resist_axis(int requested, int length, int actual, int delta, AxisEdges edges, int resist, int attract)` (`resistance.c:29`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wm_resist_axis(
    requested: std::ffi::c_int,
    length: std::ffi::c_int,
    actual: std::ffi::c_int,
    delta: std::ffi::c_int,
    edges: AxisEdges,
    resist: std::ffi::c_int,
    attract: std::ffi::c_int,
) -> std::ffi::c_int {
    port::wm_resist_axis(requested, length, actual, delta, edges, resist, attract)
}

/// `wm_resist_axis` as `rust_anything_wm_resist_axis`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wm_resist_axis(
    requested: std::ffi::c_int,
    length: std::ffi::c_int,
    actual: std::ffi::c_int,
    delta: std::ffi::c_int,
    edges: AxisEdges,
    resist: std::ffi::c_int,
    attract: std::ffi::c_int,
) -> std::ffi::c_int {
    port::wm_resist_axis(requested, length, actual, delta, edges, resist, attract)
}
