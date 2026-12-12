//! C ABI for `clip.c`: drop-in replacements with the original names and signatures, generated
//! by rust-anything from `rust-anything.json`. All of the crate's `unsafe` code lives in this file.

pub mod port;

/// `ClipTriangle` as C lays it out: passed and returned by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClipTriangle {
    pub x0: std::ffi::c_int,
    pub y0: std::ffi::c_int,
    pub x1: std::ffi::c_int,
    pub y1: std::ffi::c_int,
    pub x2: std::ffi::c_int,
    pub y2: std::ffi::c_int,
}

/// `ClipLine` as C lays it out: passed and returned by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClipLine {
    pub x0: std::ffi::c_int,
    pub y0: std::ffi::c_int,
    pub x1: std::ffi::c_int,
    pub y1: std::ffi::c_int,
    pub effect: std::ffi::c_int,
}

/// `int wm_clip_size(int size)` (`clip.c:49`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wm_clip_size(size: std::ffi::c_int) -> std::ffi::c_int {
    port::wm_clip_size(size)
}

/// `wm_clip_size` as `rust_anything_wm_clip_size`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wm_clip_size(size: std::ffi::c_int) -> std::ffi::c_int {
    port::wm_clip_size(size)
}

/// `int wm_clip_button(int size, int px, int py)` (`clip.c:55`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wm_clip_button(
    size: std::ffi::c_int,
    px: std::ffi::c_int,
    py: std::ffi::c_int,
) -> std::ffi::c_int {
    port::wm_clip_button(size, px, py)
}

/// `wm_clip_button` as `rust_anything_wm_clip_button`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wm_clip_button(
    size: std::ffi::c_int,
    px: std::ffi::c_int,
    py: std::ffi::c_int,
) -> std::ffi::c_int {
    port::wm_clip_button(size, px, py)
}

/// `ClipTriangle wm_clip_triangle(int size, int direction, int background)` (`clip.c:69`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wm_clip_triangle(
    size: std::ffi::c_int,
    direction: std::ffi::c_int,
    background: std::ffi::c_int,
) -> crate::ClipTriangle {
    port::wm_clip_triangle(size, direction, background)
}

/// `wm_clip_triangle` as `rust_anything_wm_clip_triangle`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wm_clip_triangle(
    size: std::ffi::c_int,
    direction: std::ffi::c_int,
    background: std::ffi::c_int,
) -> crate::ClipTriangle {
    port::wm_clip_triangle(size, direction, background)
}

/// `ClipLine wm_clip_bevel(int size, int index)` (`clip.c:93`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wm_clip_bevel(size: std::ffi::c_int, index: std::ffi::c_int) -> crate::ClipLine {
    port::wm_clip_bevel(size, index)
}

/// `wm_clip_bevel` as `rust_anything_wm_clip_bevel`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wm_clip_bevel(
    size: std::ffi::c_int,
    index: std::ffi::c_int,
) -> crate::ClipLine {
    port::wm_clip_bevel(size, index)
}
