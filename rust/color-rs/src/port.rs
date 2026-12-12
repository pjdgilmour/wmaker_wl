// SPDX-License-Identifier: LGPL-2.0-or-later
// Original algorithms copyright (c) 1998-2003 Alfredo K. Kojima.
//! The integer RGB/HSV conversions used by Window Maker's raster library.
//! RGB occupies the low three bytes. HSV stores the hue in the upper 16 bits.
#![forbid(unsafe_code)]

pub fn wr_rgb_to_hsv(rgb: u32) -> u32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
    let value = r.max(g).max(b);
    let range = value - r.min(g).min(b);
    if value == 0 || range == 0 {
        return value as u32;
    }
    let distance = |component| (value - component) * 255 / range;
    let hue = if r == value {
        (distance(b) - distance(g)) * 60 / 255
    } else if g == value {
        120 + (distance(r) - distance(b)) * 60 / 255
    } else {
        240 + (distance(g) - distance(r)) * 60 / 255
    };
    let saturation = range * 255 / value;
    (hue.rem_euclid(360) as u32) << 16 | (saturation as u32) << 8 | value as u32
}

pub fn wr_hsv_to_rgb(hsv: u32) -> u32 {
    let hue = (hsv >> 16) % 360;
    let saturation = (hsv >> 8) & 255;
    let value = hsv & 255;
    if saturation == 0 {
        return value << 16 | value << 8 | value;
    }
    let f = hue % 60;
    let p = value * (255 - saturation) / 255;
    let q = value * (255 - saturation * f / 60) / 255;
    let t = value * (255 - saturation * (60 - f) / 60) / 255;
    let (r, g, b) = match hue / 60 {
        0 => (value, t, p),
        1 => (q, value, p),
        2 => (p, value, t),
        3 => (p, q, value),
        4 => (t, p, value),
        _ => (value, p, q),
    };
    r << 16 | g << 8 | b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primaries_and_greys() {
        for (rgb, hsv) in [
            (0xff0000, 0x0000ffff),
            (0x00ff00, 0x0078ffff),
            (0x0000ff, 0x00f0ffff),
            (0xff00ff, 0x012cffff),
            (0x808080, 0x00000080),
        ] {
            assert_eq!(wr_rgb_to_hsv(rgb), hsv);
            assert_eq!(wr_hsv_to_rgb(hsv), rgb);
        }
    }

    #[test]
    fn hue_wraps_and_rgb_ignores_the_high_byte() {
        assert_eq!(wr_hsv_to_rgb((360 << 16) | 0xffff), 0xff0000);
        assert_eq!(wr_rgb_to_hsv(0xfe00ffff), (180 << 16) | 0xffff);
    }
}
