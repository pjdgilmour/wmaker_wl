// SPDX-License-Identifier: LGPL-2.0-or-later
// Original algorithm copyright (c) 1997-2003 Alfredo K. Kojima.
//! The in-place 3x3 filter from libwraster's RBlurImage.
#![forbid(unsafe_code)]

/// Blur a packed RGB or RGBA image, including its alpha channel. The caller
/// provides one scratch row (at least width * channels bytes). Return 1 on
/// success, 0 for an invalid layout without touching either buffer.
pub fn wr_blur(pixels: &mut [u8], previous: &mut [u8], width: u32, channels: u32) -> u32 {
    if !(1..=20000).contains(&width) {
        return 0;
    }
    match channels {
        3 => blur::<3>(pixels, previous, width as usize),
        4 => blur::<4>(pixels, previous, width as usize),
        _ => 0,
    }
}

fn blur<const N: usize>(pixels: &mut [u8], previous: &mut [u8], width: usize) -> u32 {
    let stride = width * N;
    let height = pixels.len() / stride;
    if !(1..=20000).contains(&height) || !pixels.len().is_multiple_of(stride) {
        return 0;
    }
    let Some(previous) = previous.get_mut(..stride) else {
        return 0;
    };
    let (previous, _) = previous.as_chunks_mut::<N>();
    let (pixels, _) = pixels.as_chunks_mut::<N>();
    let mut rows = pixels.chunks_exact_mut(width);
    let Some(mut row) = rows.next() else { return 0 };
    for (dest, src) in previous.iter_mut().zip(row.iter()) {
        *dest = *src;
    }
    if width < 3 || height < 3 {
        return 1;
    }
    // The first output row is row zero. The last two rows remain unchanged.
    for (y, next) in rows.take(height - 2).enumerate() {
        let mut current = row.iter_mut();
        // The C cursor resets one pixel further right after the first row.
        // Its final neighbour then points outside the scratch row. A single
        // zero pixel supplies precisely that otherwise undefined read.
        let mut edge = [0; N];
        let mut above = previous
            .iter_mut()
            .skip(usize::from(y != 0))
            .chain(std::iter::once(&mut edge));
        if let (Some(mut left), Some(mut center), Some(mut prev_left), Some(mut prev)) =
            (current.next(), current.next(), above.next(), above.next())
        {
            for ((right, prev_right), below) in current.zip(above).zip(next.array_windows::<3>()) {
                for c in 0..N {
                    let sum = u16::from(prev_left[c])
                        + u16::from(prev[c])
                        + u16::from(prev_right[c])
                        + u16::from(left[c])
                        + 2 * u16::from(center[c])
                        + u16::from(right[c])
                        + u16::from(below[0][c])
                        + u16::from(below[1][c])
                        + u16::from(below[2][c]);
                    prev[c] = center[c];
                    center[c] = (sum / 10) as u8;
                }
                // The next convolution sees both writes to its left.
                (left, center) = (center, right);
                (prev_left, prev) = (prev, prev_right);
            }
        }
        row = next;
    }
    1
}

#[cfg(test)]
mod tests {
    use super::wr_blur;

    #[test]
    fn first_row_is_filtered_and_alpha_participates() {
        let mut pixels = [0; 3 * 3 * 4];
        pixels[7] = 255;
        let mut previous = [0; 12];
        assert_eq!(wr_blur(&mut pixels, &mut previous, 3, 4), 1);
        assert_eq!(pixels[7], 76);
        assert_eq!(previous[7], 255);
        assert_eq!(&pixels[12..], &[0; 24]);
    }

    #[test]
    fn only_the_missing_neighbour_uses_zero() {
        let mut pixels = [200; 4 * 4 * 3];
        let mut previous = [255; 15];
        assert_eq!(wr_blur(&mut pixels, &mut previous, 4, 3), 1);
        assert_eq!(&pixels[..18], &[200; 18]);
        assert_eq!(&pixels[18..21], &[180; 3]);
        assert_eq!(&pixels[21..], &[200; 27]);
        assert_eq!(&previous[12..], &[255; 3]);
    }

    #[test]
    fn reject_bad_layout_before_copying() {
        let mut pixels = [33; 36];
        let mut previous = [77; 9];
        for (width, channels) in [(0, 3), (4, 3), (3, 1), (3, 4), (5, 3), (u32::MAX, 4)] {
            assert_eq!(wr_blur(&mut pixels, &mut previous, width, channels), 0);
            assert_eq!(pixels, [33; 36]);
            assert_eq!(previous, [77; 9]);
        }
    }
}
