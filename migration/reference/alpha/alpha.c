/* alpha_combine.c - Alpha channel combination, based on Gimp 1.1.24
 * The GIMP -- an image manipulation program
 * Copyright (C) 1995 Spencer Kimball and Peter Mattis
 *
 *  This library is free software; you can redistribute it and/or
 *  modify it under the terms of the GNU Library General Public
 *  License as published by the Free Software Foundation; either
 *  version 2 of the License, or (at your option) any later version.
 *
 *  This library is distributed in the hope that it will be useful,
 *  but WITHOUT ANY WARRANTY; without even the implied warranty of
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
 *  Library General Public License for more details.
 *
 *  You should have received a copy of the GNU Library General Public
 *  License along with this library; if not, see
 *  <https://www.gnu.org/licenses/>.
 */

#include <stddef.h>

static void RCombineAlpha(unsigned char *d, unsigned char *s, int s_has_alpha,
                    int width, int height, int dwi, int swi, int opacity) {
    int x, y;
    unsigned char *dst = d;
    unsigned char *src = s;

    for (y = 0; y < height; y++) {
        for (x = 0; x < width; x++) {
            int sa = s_has_alpha ? src[3] : 255;
            int t, alpha;

            if (opacity != 255) {
                t = sa * opacity + 0x80;
                sa = ((t >> 8) + t) >> 8;
            }

            t = dst[3] * (255 - sa) + 0x80;
            alpha = sa + (((t >> 8) + t) >> 8);

            if (alpha == 0) {
                dst[3] = 0;
            } else if (sa == alpha) {
                dst[0] = src[0];
                dst[1] = src[1];
                dst[2] = src[2];
                dst[3] = alpha;
            } else if (sa == 0) {
                dst[3] = alpha;
            } else {
                int ratio = (sa << 8) / alpha;
                int inv_ratio = 256 - ratio;

                dst[0] = (dst[0] * inv_ratio + src[0] * ratio) >> 8;
                dst[1] = (dst[1] * inv_ratio + src[1] * ratio) >> 8;
                dst[2] = (dst[2] * inv_ratio + src[2] * ratio) >> 8;
                dst[3] = alpha;
            }

            dst += 4;
            src += s_has_alpha ? 4 : 3;
        }
        dst += dwi;
        src += swi;
    }
}

/* Scalar entry point for Rust Anything. A word holds R,G,B,A in descending
 * byte order. The byte-sized opacity covers the libwraster colour range. */
unsigned int wr_alpha(unsigned int dst, unsigned int src, unsigned char opacity)
{
    unsigned char d[4] = {dst >> 24, dst >> 16, dst >> 8, dst};
    unsigned char s[4] = {src >> 24, src >> 16, src >> 8, src};
    RCombineAlpha(d, s, 1, 1, 1, 0, 0, opacity);
    return (unsigned)d[0] << 24 | (unsigned)d[1] << 16 | (unsigned)d[2] << 8 | d[3];
}

/* Exercise RGB and RGBA sources, including overlapping rectangles. Both
 * rectangles are offsets into one bounded buffer to preserve aliases. */
unsigned int wr_alpha_image(unsigned char *pixels, size_t len, unsigned int dst,
                            unsigned int src, unsigned int width, unsigned int height,
                            unsigned int dwi, unsigned int swi, unsigned int rgba,
                            unsigned char opacity)
{
    if (!pixels || !width || !height || width > 20000 || height > 20000 ||
        dwi > 80000 || swi > 80000 || dst > len || src > len)
        return 0;
    if ((width * 4 + dwi) * height > len - dst ||
        (width * (rgba ? 4 : 3) + swi) * height > len - src)
        return 0;
    RCombineAlpha(pixels + dst, pixels + src, rgba != 0, width, height, dwi, swi, opacity);
    return 1;
}
