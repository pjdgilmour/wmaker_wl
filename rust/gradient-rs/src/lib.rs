//! C ABI for `gradient.c`: drop-in replacements with the original names and signatures, generated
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

/// `unsigned int wr_gradient(unsigned char *pixels, size_t len, unsigned int width, unsigned int vertical, unsigned int from, unsigned int to)` (`gradient.c:69`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wr_gradient(
    pixels: *mut std::ffi::c_uchar,
    len: usize,
    width: std::ffi::c_uint,
    vertical: std::ffi::c_uint,
    from: std::ffi::c_uint,
    to: std::ffi::c_uint,
) -> std::ffi::c_uint {
    port::wr_gradient(
        crate::__rust_anything_c_abi::bytes_mut(
            pixels.cast::<u8>(),
            crate::__rust_anything_c_abi::len(len),
        ),
        width,
        vertical,
        from,
        to,
    )
}

/// `wr_gradient` as `rust_anything_wr_gradient`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wr_gradient(
    pixels: *mut std::ffi::c_uchar,
    len: usize,
    width: std::ffi::c_uint,
    vertical: std::ffi::c_uint,
    from: std::ffi::c_uint,
    to: std::ffi::c_uint,
) -> std::ffi::c_uint {
    port::wr_gradient(
        crate::__rust_anything_c_abi::bytes_mut(
            pixels.cast::<u8>(),
            crate::__rust_anything_c_abi::len(len),
        ),
        width,
        vertical,
        from,
        to,
    )
}
