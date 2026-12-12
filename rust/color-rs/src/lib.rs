//! C ABI for `color.c`: drop-in replacements with the original names and signatures, generated
//! by rust-anything from `rust-anything.json`. All of the crate's `unsafe` code lives in this file.

pub mod port;

/// `unsigned int wr_rgb_to_hsv(unsigned int rgb)` (`color.c:133`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wr_rgb_to_hsv(rgb: std::ffi::c_uint) -> std::ffi::c_uint {
    port::wr_rgb_to_hsv(rgb)
}

/// `wr_rgb_to_hsv` as `rust_anything_wr_rgb_to_hsv`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wr_rgb_to_hsv(rgb: std::ffi::c_uint) -> std::ffi::c_uint {
    port::wr_rgb_to_hsv(rgb)
}

/// `unsigned int wr_hsv_to_rgb(unsigned int hsv)` (`color.c:141`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wr_hsv_to_rgb(hsv: std::ffi::c_uint) -> std::ffi::c_uint {
    port::wr_hsv_to_rgb(hsv)
}

/// `wr_hsv_to_rgb` as `rust_anything_wr_hsv_to_rgb`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wr_hsv_to_rgb(hsv: std::ffi::c_uint) -> std::ffi::c_uint {
    port::wr_hsv_to_rgb(hsv)
}
