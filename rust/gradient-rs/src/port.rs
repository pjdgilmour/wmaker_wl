// SPDX-License-Identifier: LGPL-2.0-or-later
// Original algorithms copyright (c) 1997-2003 Alfredo K. Kojima and 1998-2003 Dan Pascu.
//! Two-colour RGB24 gradients with libwraster's 16.16 fixed-point stepping.
#![forbid(unsafe_code)]

/// The original divides by the whole extent, so the last pixel stops short
/// of the end colour. The signed division truncates towards zero.
pub struct Gradient {
    start: [i32; 3],
    step: [i32; 3],
}

impl Gradient {
    pub fn new(from: u32, to: u32, extent: u32) -> Self {
        let components = |rgb: u32| {
            let [_, r, g, b] = rgb.to_be_bytes();
            [r, g, b].map(|c| i32::from(c) << 16)
        };
        let start = components(from);
        let end = components(to);
        let step = std::array::from_fn(|i| {
            (end[i] - start[i])
                .checked_div(extent as i32)
                .unwrap_or_default()
        });
        Self { start, step }
    }

    #[inline]
    pub fn color(&self, index: u32) -> [u8; 3] {
        std::array::from_fn(|i| {
            let delta = self.step[i].wrapping_mul(index as i32);
            (self.start[i].wrapping_add(delta) >> 16) as u8
        })
    }
}

/// Sample a pixel of a gradient clipped at an arbitrary position.
pub fn gradient_color(from: u32, to: u32, extent: u32, index: u32) -> [u8; 3] {
    Gradient::new(from, to, extent).color(index)
}

/// Fill a tightly packed RGB image. Reject invalid RCreateImage dimensions
/// before writing to any part of the destination.
pub fn wr_gradient(pixels: &mut [u8], width: u32, vertical: u32, from: u32, to: u32) -> u32 {
    if !(1..=20000).contains(&width) {
        return 0;
    }
    let stride = width as usize * 3;
    let height = pixels.len() / stride;
    if !(1..=20000).contains(&height) || !pixels.len().is_multiple_of(stride) {
        return 0;
    }
    let mut rows = pixels.chunks_exact_mut(stride);
    if vertical == 0 {
        let gradient = Gradient::new(from, to, width);
        if let Some(first) = rows.next() {
            for (x, pixel) in first.chunks_exact_mut(3).enumerate() {
                pixel.copy_from_slice(&gradient.color(x as u32));
            }
            for row in rows {
                row.copy_from_slice(first);
            }
        }
    } else {
        let gradient = Gradient::new(from, to, height as u32);
        for (y, row) in rows.enumerate() {
            let color = gradient.color(y as u32);
            for pixel in row.chunks_exact_mut(3) {
                pixel.copy_from_slice(&color);
            }
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_and_vertical_share_signed_interpolation() {
        let mut h = [0; 18];
        let mut v = [0; 18];
        assert_eq!(wr_gradient(&mut h, 3, 0, 0xff0000, 0x00ff00), 1);
        assert_eq!(wr_gradient(&mut v, 2, 1, 0xff0000, 0x00ff00), 1);
        assert_eq!(h[..9], [255, 0, 0, 170, 85, 0, 85, 170, 0]);
        assert_eq!(h[..9], h[9..]);
        for (color, row) in h.chunks_exact(3).zip(v.chunks_exact(6)) {
            assert_eq!(color, &row[..3]);
            assert_eq!(color, &row[3..]);
        }
    }

    #[test]
    fn invalid_layout_leaves_destination_untouched() {
        let mut data = [99; 5];
        assert_eq!(wr_gradient(&mut data, 2, 0, 0, 0xffffff), 0);
        assert_eq!(data, [99; 5]);
    }
}
