// SPDX-License-Identifier: LGPL-2.0-or-later
// Adapted from wrlib/alpha_combine.c, based on GIMP 1.1.24.
// Copyright (C) 1995 Spencer Kimball and Peter Mattis.
//! Straight alpha compositing using libwraster's fixed-point rounding.

/// Scale by 1/255, rounding to the nearest integer as in RCombineAlpha.
#[inline]
fn scale(channel: u8, factor: i32) -> i32 {
    let t = i32::from(channel).wrapping_mul(factor).wrapping_add(128);
    t.wrapping_add(t >> 8) >> 8
}

#[inline]
fn weights(dst: u8, src: u8, opacity: i32) -> (u8, i32) {
    let sa = if opacity == 255 {
        i32::from(src)
    } else {
        scale(src, opacity)
    };
    let alpha = sa + scale(dst, 255 - sa);
    let ratio = if alpha == 0 || sa == 0 {
        0
    } else if sa == alpha {
        256
    } else {
        (sa << 8).wrapping_div(alpha)
    };
    (alpha as u8, ratio)
}

#[inline]
fn channel(dst: u8, src: u8, ratio: i32) -> u8 {
    let delta = i32::from(src) - i32::from(dst);
    dst.wrapping_add((delta.wrapping_mul(ratio) >> 8) as u8)
}

/// Composite a straight (non-premultiplied) RGBA pixel over another one.
#[inline]
pub fn combine(dst: [u8; 4], src: [u8; 4], opacity: u8) -> [u8; 4] {
    let (alpha, ratio) = weights(dst[3], src[3], i32::from(opacity));
    [
        channel(dst[0], src[0], ratio),
        channel(dst[1], src[1], ratio),
        channel(dst[2], src[2], ratio),
        alpha,
    ]
}

pub fn wr_alpha(dst: u32, src: u32, opacity: u8) -> u32 {
    u32::from_be_bytes(combine(dst.to_be_bytes(), src.to_be_bytes(), opacity))
}

/// The C adapter passes separate or overlapping RGB(A) areas, with signed
/// byte skips following each row. They cannot be borrowed as disjoint slices.
///
/// # Safety
/// Each addressed destination pixel must have four writable, initialized
/// bytes, each source pixel three (RGB) or four (RGBA) readable bytes.
/// Neither region may be accessed elsewhere during this call.
// SAFETY: the symbol is private to the libwraster adapter.
#[unsafe(no_mangle)]
// SAFETY: the raw C pointers may alias, as specified by the caller contract.
pub unsafe extern "C" fn wr_combine_alpha(
    mut dst: *mut u8,
    mut src: *const u8,
    rgba: i32,
    width: i32,
    height: i32,
    dwi: i32,
    swi: i32,
    opacity: i32,
) {
    if width <= 0 || height <= 0 || dst.is_null() || src.is_null() {
        return;
    }
    let step = if rgba != 0 { 4 } else { 3 };
    for _ in 0..height {
        for _ in 0..width {
            // SAFETY: the caller supplies the pixel bounds described above.
            // Preserve the original forward read/write order even for a
            // one-byte overlap. Never form simultaneous references.
            unsafe {
                let sa = if rgba != 0 { *src.add(3) } else { 255 };
                let (alpha, ratio) = weights(*dst.add(3), sa, opacity);
                if ratio == 256 {
                    for c in 0..3 {
                        *dst.add(c) = *src.add(c);
                    }
                } else if ratio != 0 {
                    for c in 0..3 {
                        *dst.add(c) = channel(*dst.add(c), *src.add(c), ratio);
                    }
                }
                *dst.add(3) = alpha;
                dst = dst.add(4);
                src = src.add(step);
            }
        }
        // A final row skip can lie beyond the allocation for a sub-image.
        dst = dst.wrapping_offset(dwi as isize);
        src = src.wrapping_offset(swi as isize);
    }
}

/// Bounded single-allocation adapter for recording overlapping rectangles.
#[expect(clippy::too_many_arguments, reason = "matches the reference C ABI")]
pub fn wr_alpha_image(
    pixels: &mut [u8],
    dst: u32,
    src: u32,
    width: u32,
    height: u32,
    dwi: u32,
    swi: u32,
    rgba: u32,
    opacity: u8,
) -> u32 {
    if !(1..=20000).contains(&width) || !(1..=20000).contains(&height) || dwi > 80000 || swi > 80000
    {
        return 0;
    }
    let fits = |offset: u32, step: u32, skip: u32| {
        let size = ((width * step + skip) * height) as usize;
        pixels
            .len()
            .checked_sub(offset as usize)
            .is_some_and(|left| left >= size)
    };
    if !fits(dst, 4, dwi) || !fits(src, if rgba != 0 { 4 } else { 3 }, swi) {
        return 0;
    }
    let base = pixels.as_mut_ptr();
    // SAFETY: both full rectangles fit in this uniquely borrowed allocation.
    // The extent limits keep all byte counts within u32.
    unsafe {
        wr_combine_alpha(
            base.add(dst as usize),
            base.add(src as usize),
            rgba as i32,
            width as i32,
            height as i32,
            dwi as i32,
            swi as i32,
            i32::from(opacity),
        );
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_and_opaque_preserve_exact_colours() {
        let bg = [12, 34, 56, 0];
        let fg = [255, 200, 1, 255];
        assert_eq!(combine(bg, fg, 0), bg);
        assert_eq!(combine(bg, fg, 255), fg);
        assert_eq!(combine(bg, fg, 64), [255, 200, 1, 64]);
        assert_eq!(combine(fg, bg, 255), fg);
        assert_eq!(
            combine([0, 0, 255, 255], [255, 0, 0, 128], 255),
            [127, 0, 127, 255]
        );
    }

    #[test]
    fn one_byte_overlap_reads_each_channel_after_previous_write() {
        let mut data = [1, 2, 3, 4, 5];
        assert_eq!(wr_alpha_image(&mut data, 1, 0, 1, 1, 0, 0, 0, 255), 1);
        assert_eq!(data, [1, 1, 1, 1, 255]);
        assert_eq!(wr_alpha_image(&mut data, 2, 0, 1, 1, 0, 0, 0, 255), 0);
        assert_eq!(data, [1, 1, 1, 1, 255]);
    }

    #[test]
    fn rgb_source_and_padded_destination_rows() {
        let mut data = [99; 18];
        data[10..].copy_from_slice(&[1, 2, 3, 0, 4, 5, 6, 0]);
        assert_eq!(wr_alpha_image(&mut data, 0, 10, 1, 2, 1, 1, 0, 255), 1);
        assert_eq!(data[..10], [1, 2, 3, 255, 99, 4, 5, 6, 255, 99]);
    }
}
