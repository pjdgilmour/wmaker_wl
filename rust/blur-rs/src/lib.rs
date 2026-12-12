//! C ABI for `blur.c`: drop-in replacements with the original names and signatures, generated
//! by rust-anything from `rust-anything.json`. All of the crate's `unsafe` code lives in this file.

pub mod port;

mod __rust_anything_c_abi {

    /// A writable byte pointer and its size as a slice; empty for `NULL` or a zero size.
    pub(super) fn bytes_mut<'a>(ptr: *mut u8, len: usize) -> &'a mut [u8] {
        if ptr.is_null() || len == 0 || len > isize::MAX as usize {
            return &mut [];
        }

        // SAFETY: the C API passes `len` writable bytes at `ptr`, used by nothing else during the
        // call; NULL and lengths above `isize::MAX` are handled above.
        unsafe { std::slice::from_raw_parts_mut(ptr, len) }
    }

    /// A C length as `usize`; a negative length is zero.
    pub(super) fn len<T: TryInto<usize>>(n: T) -> usize {
        n.try_into().unwrap_or(0)
    }
}

/// `unsigned int wr_blur(unsigned char *pixels, size_t len, unsigned char *previous, size_t prev_len, unsigned int width, unsigned int channels)` (`blur.c:36`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wr_blur(
    pixels: *mut std::ffi::c_uchar,
    len: usize,
    previous: *mut std::ffi::c_uchar,
    prev_len: usize,
    width: std::ffi::c_uint,
    channels: std::ffi::c_uint,
) -> std::ffi::c_uint {
    port::wr_blur(
        crate::__rust_anything_c_abi::bytes_mut(
            pixels.cast::<u8>(),
            crate::__rust_anything_c_abi::len(len),
        ),
        crate::__rust_anything_c_abi::bytes_mut(
            previous.cast::<u8>(),
            crate::__rust_anything_c_abi::len(prev_len),
        ),
        width,
        channels,
    )
}

/// `wr_blur` as `rust_anything_wr_blur`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wr_blur(
    pixels: *mut std::ffi::c_uchar,
    len: usize,
    previous: *mut std::ffi::c_uchar,
    prev_len: usize,
    width: std::ffi::c_uint,
    channels: std::ffi::c_uint,
) -> std::ffi::c_uint {
    port::wr_blur(
        crate::__rust_anything_c_abi::bytes_mut(
            pixels.cast::<u8>(),
            crate::__rust_anything_c_abi::len(len),
        ),
        crate::__rust_anything_c_abi::bytes_mut(
            previous.cast::<u8>(),
            crate::__rust_anything_c_abi::len(prev_len),
        ),
        width,
        channels,
    )
}
