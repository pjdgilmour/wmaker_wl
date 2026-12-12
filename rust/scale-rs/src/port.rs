// SPDX-License-Identifier: LGPL-2.0-or-later
// Copyright (c) 1997-2003 Alfredo K. Kojima
//! Nearest-neighbour scaling using libwraster's 16.16 source coordinates.
#![forbid(unsafe_code)]

/// Scale packed RGB or RGBA pixels. Heights follow from the two buffer lengths.
/// Return 1 on success, 0 for invalid layouts without touching the destination.
pub fn wr_scale(src: &[u8], dst: &mut [u8], width: u32, new_width: u32, channels: u32) -> u32 {
    if !(1..=20000).contains(&width) || !(1..=20000).contains(&new_width) {
        return 0;
    }
    match channels {
        3 => scale::<3>(src, dst, width as usize, new_width as usize),
        4 => scale::<4>(src, dst, width as usize, new_width as usize),
        _ => 0,
    }
}

fn scale<const N: usize>(src: &[u8], dst: &mut [u8], width: usize, new_width: usize) -> u32 {
    let height = src.len() / (width * N);
    let new_height = dst.len() / (new_width * N);
    if !(1..=20000).contains(&height)
        || !(1..=20000).contains(&new_height)
        || src.len() != width * height * N
        || dst.len() != new_width * new_height * N
    {
        return 0;
    }

    // Truncate the step before sampling, exactly as the C accumulator does.
    // All products are bounded by 20000 << 16 or 20000 * 20000 * 4.
    let dx = (width << 16) / new_width;
    let Some(dy) = (height << 16).checked_div(new_height) else {
        return 0;
    };
    let (source, _) = src.as_chunks::<N>();
    let (target, _) = dst.as_chunks_mut::<N>();
    for (y, line) in target.chunks_exact_mut(new_width).enumerate() {
        let start = ((y * dy) >> 16) * width;
        for (x, pixel) in line.iter_mut().enumerate() {
            if let Some(color) = source.get(start + ((x * dx) >> 16)) {
                *pixel = *color;
            }
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::wr_scale;

    #[test]
    fn truncates_the_step_before_each_axis_is_scaled() {
        let a = [1, 2, 3];
        let b = [4, 5, 6];
        let source = [a, b];
        let mut dst = [[0_u8; 3]; 6];
        for (width, new_width) in [(2, 6), (1, 1)] {
            assert_eq!(
                wr_scale(
                    source.as_flattened(),
                    dst.as_flattened_mut(),
                    width,
                    new_width,
                    3
                ),
                1
            );
            // 3 * floor((2 << 16) / 6) is just below 1.0.
            assert_eq!(dst, [a, a, a, a, b, b]);
        }
    }

    #[test]
    fn mixed_axes_preserve_alpha_and_channel_order() {
        let source = [
            [1, 2, 3, 0],
            [5, 6, 7, 123],
            [8, 9, 10, 255],
            [11, 12, 13, 41],
        ];
        let mut dst = [[0_u8; 4]; 4];
        assert_eq!(
            wr_scale(source.as_flattened(), dst.as_flattened_mut(), 2, 1, 4),
            1
        );
        assert_eq!(dst, [source[0], source[0], source[2], source[2]]);
    }

    #[test]
    fn invalid_layout_leaves_output_untouched() {
        let mut dst = [99; 12];
        for (len, width, new_width, channels) in [
            (8, 1, 1, 3),
            (12, 0, 1, 3),
            (12, 1, 0, 3),
            (12, 1, 1, 2),
            (12, 2, 3, 3),
            (12, 1, 20001, 4),
            (12, u32::MAX, 1, 4),
        ] {
            assert_eq!(
                wr_scale(&[1; 12][..len], &mut dst, width, new_width, channels),
                0
            );
            assert_eq!(dst, [99; 12]);
        }
    }

    #[test]
    fn limit_applies_to_both_heights() {
        let mut data = vec![0; 60003];
        let pixel = [17, 19, 21];
        assert_eq!(wr_scale(&pixel, &mut data[..60000], 1, 1, 3), 1);
        assert_eq!(&data[59997..60000], pixel);
        assert_eq!(wr_scale(&pixel, &mut data, 1, 1, 3), 0);
        assert_eq!(wr_scale(&data, &mut [0; 3], 1, 1, 3), 0);
    }
}
