/* gradient.c - renders gradients
 *
 * Raster graphics library
 *
 * Copyright (c) 1997-2003 Alfredo K. Kojima
 * Copyright (c) 1998-2003 Dan Pascu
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
#include <string.h>

static inline unsigned char *renderGradientWidth(unsigned char *ptr, unsigned width, unsigned char r, unsigned char g, unsigned char b)
{
	int i;

	for (i = width / 4; i--;) {
		*ptr++ = r;
		*ptr++ = g;
		*ptr++ = b;

		*ptr++ = r;
		*ptr++ = g;
		*ptr++ = b;

		*ptr++ = r;
		*ptr++ = g;
		*ptr++ = b;

		*ptr++ = r;
		*ptr++ = g;
		*ptr++ = b;
	}
	switch (width % 4) {
	case 3:
		*ptr++ = r;
		*ptr++ = g;
		*ptr++ = b;
		/* FALLTHRU */
	case 2:
		*ptr++ = r;
		*ptr++ = g;
		*ptr++ = b;
		/* FALLTHRU */
	case 1:
		*ptr++ = r;
		*ptr++ = g;
		*ptr++ = b;
	}
	return ptr;
}

/* Adapt the original renderHGradient and renderVGradient loops to a
 * caller-owned RGB24 buffer. RCreateImage limits each axis to 20000.
 * Multiplication replaces signed left shifts of negative colour deltas. */
unsigned int wr_gradient(unsigned char *pixels, size_t len, unsigned int width,
                         unsigned int vertical, unsigned int from, unsigned int to)
{
    if (!pixels || !width || width > 20000 || !len || len % (width * 3))
        return 0;
    size_t height = len / (width * 3);
    if (height > 20000)
        return 0;
    int r0 = (from >> 16) & 255, g0 = (from >> 8) & 255, b0 = from & 255;
    int rf = (to >> 16) & 255, gf = (to >> 8) & 255, bf = to & 255;
    int extent = vertical ? (int)height : (int)width;
    long r = r0 << 16, g = g0 << 16, b = b0 << 16;
    long dr = (rf - r0) * 65536 / extent;
    long dg = (gf - g0) * 65536 / extent;
    long db = (bf - b0) * 65536 / extent;
    unsigned char *ptr = pixels;
    if (vertical) {
        for (size_t i = 0; i < height; i++) {
            ptr = renderGradientWidth(ptr, width, r >> 16, g >> 16, b >> 16);
            r += dr;
            g += dg;
            b += db;
        }
    } else {
        for (unsigned i = 0; i < width; i++) {
            *ptr++ = (unsigned char)(r >> 16);
            *ptr++ = (unsigned char)(g >> 16);
            *ptr++ = (unsigned char)(b >> 16);
            r += dr;
            g += dg;
            b += db;
        }
        for (size_t i = 1; i < height; i++)
            memcpy(pixels + i * width * 3, pixels, width * 3);
    }
    return 1;
}
