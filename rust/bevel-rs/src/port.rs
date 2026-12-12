// SPDX-License-Identifier: LGPL-2.0-or-later
// Copyright (c) 1997-2003 Alfredo K. Kojima
//! Window Maker relief edges from RBevelImage and libwraster's line operations.
#![forbid(unsafe_code)]

pub const RBEV_SUNKEN: i32 = -1;
pub const RBEV_RAISED: i32 = 1;
pub const RBEV_RAISED2: i32 = 2;
pub const RBEV_RAISED3: i32 = 3;

#[derive(Clone, Copy)]
enum Shade {
    Light,
    Dark,
    Black,
}

impl Shade {
    fn apply(self, channel: u8) -> u8 {
        match self {
            Self::Light => channel.saturating_add(80),
            Self::Dark => channel.saturating_sub(40),
            Self::Black => 0,
        }
    }
}

/// Sample the raised title bevel without allocating the entire image.
/// Use the unclipped texture's coordinates even on partially visible windows.
#[inline]
pub fn raised2(mut rgb: [u8; 3], x: u32, y: u32, w: u32, h: u32) -> [u8; 3] {
    if w < 3 || h < 3 || x >= w || y >= h {
        return rgb;
    }
    if x == w - 1 || y == h - 1 {
        return [0; 3];
    }
    if x == 0 || y == 0 {
        rgb = rgb.map(|c| Shade::Light.apply(c));
    }
    if x == w - 2 || y == h - 2 {
        rgb = rgb.map(|c| Shade::Dark.apply(c));
    }
    rgb
}

/// Apply an in-place bevel to packed RGB or RGBA pixels. Return 1 on success,
/// including images too small for relief, and 0 for malformed buffers.
/// Nonpositive modes are sunken. For a flat texture, skip this call.
pub fn wr_bevel(pixels: &mut [u8], width: u32, channels: u32, bevel_type: i32) -> u32 {
    if !(1..=20000).contains(&width) {
        return 0;
    }
    match channels {
        3 => bevel::<3>(pixels, width as usize, bevel_type),
        4 => bevel::<4>(pixels, width as usize, bevel_type),
        _ => 0,
    }
}

fn bevel<const N: usize>(pixels: &mut [u8], w: usize, mode: i32) -> u32 {
    use Shade::{Black, Dark, Light};
    let stride = w * N;
    let h = pixels.len() / stride;
    if !(1..=20000).contains(&h) || !pixels.len().is_multiple_of(stride) {
        return 0;
    }
    if w < 3 || h < 3 {
        return 1;
    }

    let (pixels, _) = pixels.as_chunks_mut::<N>();
    let mut point = |x: usize, y: usize, shade: Shade| {
        if let Some(pixel) = pixels.get_mut(y * w + x) {
            for channel in &mut pixel[..3] {
                *channel = shade.apply(*channel);
            }
            // ROperateLine uses min(alpha, 0) for both colour deltas.
            // RDrawLine copies the opaque black border.
            if N == 4 {
                pixel[3] = if matches!(shade, Black) { 255 } else { 0 };
            }
        }
    };

    // Preserve the line order. Corner pixels can be processed twice and
    // saturating before the second operation changes the resulting colour.
    let (first, last) = if mode > 0 {
        (Light, Dark)
    } else {
        (Dark, Light)
    };
    for x in 0..w {
        point(x, 0, first);
    }
    if mode == RBEV_RAISED3 && w > 3 {
        for x in 1..=w - 3 {
            point(x, 1, Light);
        }
    }
    for y in 1..h {
        point(0, y, first);
    }
    if mode == RBEV_RAISED3 && h > 3 {
        // At height 4 the original line goes from y=2 back to y=1.
        let end = h - 3;
        for y in 2.min(end)..=2.max(end) {
            point(1, y, Light);
        }
    }
    if matches!(mode, RBEV_RAISED2 | RBEV_RAISED3) {
        for x in 0..w - 2 {
            point(x, h - 2, Dark);
        }
        for x in 0..w {
            point(x, h - 1, Black);
        }
        for y in 0..h - 1 {
            point(w - 2, y, Dark);
            point(w - 1, y, Black);
        }
    } else {
        for x in 0..w {
            point(x, h - 1, last);
        }
        for y in 0..h - 1 {
            point(w - 1, y, last);
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_title_samples_match_full_render() {
        for (w, h) in [
            (1, 4),
            (3, 3),
            (3, 12),
            (4, 4),
            (7, 3),
            (30, 19),
            (20000, 3),
        ] {
            let source: Vec<_> = (0..w * h).map(|index| [index as u8, 240, 7]).collect();
            let mut rendered = source.clone();
            assert_eq!(wr_bevel(rendered.as_flattened_mut(), w, 3, RBEV_RAISED2), 1);
            for (i, (original, actual)) in source.into_iter().zip(rendered).enumerate() {
                assert_eq!(raised2(original, i as u32 % w, i as u32 / w, w, h), actual);
            }
        }
        assert_eq!(raised2([2, 3, 4], u32::MAX, 0, 22, 18), [2, 3, 4]);
    }

    #[test]
    fn corners_are_saturated_in_line_order() {
        let mut bright = [[245; 3]; 9];
        assert_eq!(wr_bevel(bright.as_flattened_mut(), 3, 3, RBEV_RAISED), 1);
        assert_eq!(
            bright,
            [
                [255; 3], [255; 3], [215; 3], [255; 3], [245; 3], [205; 3], [215; 3], [205; 3],
                [205; 3]
            ]
        );
        let mut dark = [[9; 3]; 9];
        assert_eq!(wr_bevel(dark.as_flattened_mut(), 3, 3, RBEV_SUNKEN), 1);
        assert_eq!(dark[2], [80; 3]);
        assert_eq!(dark[6], [80; 3]);
    }

    #[test]
    fn four_pixel_icon_draws_both_ends_of_reversed_line() {
        let mut image = [[30, 50, 80, 17]; 16];
        assert_eq!(wr_bevel(image.as_flattened_mut(), 4, 4, RBEV_RAISED3), 1);
        assert_eq!(image[5], [190, 210, 240, 0]);
        assert_eq!(image[9], [70, 90, 120, 0]);
        assert_eq!(image[7], [0, 0, 0, 255]);
        assert_eq!(image[12], [0, 0, 0, 255]);
    }

    #[test]
    fn raised_title_leaves_inner_texture_untouched() {
        let mut image = [[220, 55, 0, 123]; 25];
        assert_eq!(wr_bevel(image.as_flattened_mut(), 5, 4, RBEV_RAISED2), 1);
        assert_eq!(image[12], [220, 55, 0, 123]);
        assert_eq!(image[3], [215, 95, 40, 0]);
        assert_eq!(image[18], [180, 15, 0, 0]);
    }

    #[test]
    fn tiny_and_invalid_layouts_do_not_modify_pixels() {
        let mut data = [37; 24];
        for (width, channels, result) in [
            (2, 3, 1),
            (4, 3, 1),
            (0, 4, 0),
            (3, 3, 0),
            (4, 2, 0),
            (u32::MAX, 3, 0),
        ] {
            assert_eq!(wr_bevel(&mut data, width, channels, 3), result);
            assert_eq!(data, [37; 24]);
        }
    }
}
