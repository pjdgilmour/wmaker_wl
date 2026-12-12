//! C ABI for `transform.c`: drop-in replacements with the original names and signatures, generated
//! by rust-anything from `rust-anything.json`. All of the crate's `unsafe` code lives in this file.

pub mod port;

mod __rust_anything_c_abi {

    /// A `const` byte pointer and its length as a slice; empty for `NULL` or a zero length.
    pub(super) fn bytes<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
        if ptr.is_null() || len == 0 || len > isize::MAX as usize {
            return &[];
        }

        // SAFETY: the C API passes `len` readable bytes at `ptr` that stay valid for the call;
        // NULL and lengths above `isize::MAX` are handled above.
        unsafe { std::slice::from_raw_parts(ptr, len) }
    }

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

/// `unsigned int wr_transform(const unsigned char *src, size_t src_len, unsigned char *dst, size_t dst_len, unsigned int width, unsigned int channels, unsigned int mode)` (`transform.c:12`).
#[cfg(not(feature = "shadow"))]
// SAFETY: exported under the C name it replaces: link it instead of the original object.
#[unsafe(no_mangle)]
pub extern "C" fn wr_transform(
    src: *const std::ffi::c_uchar,
    src_len: usize,
    dst: *mut std::ffi::c_uchar,
    dst_len: usize,
    width: std::ffi::c_uint,
    channels: std::ffi::c_uint,
    mode: std::ffi::c_uint,
) -> std::ffi::c_uint {
    port::wr_transform(
        crate::__rust_anything_c_abi::bytes(
            src.cast::<u8>(),
            crate::__rust_anything_c_abi::len(src_len),
        ),
        crate::__rust_anything_c_abi::bytes_mut(
            dst.cast::<u8>(),
            crate::__rust_anything_c_abi::len(dst_len),
        ),
        width,
        channels,
        mode,
    )
}

/// `wr_transform` as `rust_anything_wr_transform`, for shadow builds beside the original.
// SAFETY: a name no C code defines.
#[unsafe(no_mangle)]
pub extern "C" fn rust_anything_wr_transform(
    src: *const std::ffi::c_uchar,
    src_len: usize,
    dst: *mut std::ffi::c_uchar,
    dst_len: usize,
    width: std::ffi::c_uint,
    channels: std::ffi::c_uint,
    mode: std::ffi::c_uint,
) -> std::ffi::c_uint {
    port::wr_transform(
        crate::__rust_anything_c_abi::bytes(
            src.cast::<u8>(),
            crate::__rust_anything_c_abi::len(src_len),
        ),
        crate::__rust_anything_c_abi::bytes_mut(
            dst.cast::<u8>(),
            crate::__rust_anything_c_abi::len(dst_len),
        ),
        width,
        channels,
        mode,
    )
}
