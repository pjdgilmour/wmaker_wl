//! C ABI for `yard.c`: drop-in replacements with the original names and signatures, generated
//! by rust-anything from `rust-anything.json`. All of the crate's `unsafe` code lives in this file.

pub mod port;

/// `IconGrid` as C lays it out: passed and returned by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IconGrid {
    pub primary: std::ffi::c_int,
    pub secondary: std::ffi::c_int,
    pub xo: std::ffi::c_int,
    pub yo: std::ffi::c_int,
    pub xs: std::ffi::c_int,
    pub ys: std::ffi::c_int,
}

/// `IconPoint` as C lays it out: passed and returned by value.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct IconPoint {
    pub x: std::ffi::c_int,
    pub y: std::ffi::c_int,
}

/// `IconGrid wm_icon_grid(int sx1, int sy1, int sx2, int sy2, int isize, int yard)` (`yard.c:41`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wm_icon_grid(
    sx1: std::ffi::c_int,
    sy1: std::ffi::c_int,
    sx2: std::ffi::c_int,
    sy2: std::ffi::c_int,
    isize: std::ffi::c_int,
    yard: std::ffi::c_int,
) -> crate::IconGrid {
    port::wm_icon_grid(sx1, sy1, sx2, sy2, isize, yard)
}

/// `wm_icon_grid` as `rust_anything_wm_icon_grid`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wm_icon_grid(
    sx1: std::ffi::c_int,
    sy1: std::ffi::c_int,
    sx2: std::ffi::c_int,
    sy2: std::ffi::c_int,
    isize: std::ffi::c_int,
    yard: std::ffi::c_int,
) -> crate::IconGrid {
    port::wm_icon_grid(sx1, sy1, sx2, sy2, isize, yard)
}

/// `IconPoint wm_icon_point(IconGrid grid, int isize, int yard, int pi, int si)` (`yard.c:75`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wm_icon_point(
    grid: IconGrid,
    isize: std::ffi::c_int,
    yard: std::ffi::c_int,
    pi: std::ffi::c_int,
    si: std::ffi::c_int,
) -> crate::IconPoint {
    port::wm_icon_point(grid, isize, yard, pi, si)
}

/// `wm_icon_point` as `rust_anything_wm_icon_point`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wm_icon_point(
    grid: IconGrid,
    isize: std::ffi::c_int,
    yard: std::ffi::c_int,
    pi: std::ffi::c_int,
    si: std::ffi::c_int,
) -> crate::IconPoint {
    port::wm_icon_point(grid, isize, yard, pi, si)
}
