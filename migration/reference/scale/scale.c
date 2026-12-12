/* scale.c - image scaling
 *
 * Raster graphics library
 *
 * Copyright (c) 1997-2003 Alfredo K. Kojima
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

/* RScaleImage's fixed-point loops using caller-owned source and target.
 * Derive heights from packed lengths and apply the RCreateImage limits.
 * Identical dimensions produce an exact copy, as RCloneImage would. */
unsigned int wr_scale(const unsigned char *src, size_t src_len,
                      unsigned char *dst, size_t dst_len,
                      unsigned int width, unsigned int new_width, unsigned int channels)
{
	int ox;
	int px, py, t;
	unsigned int x, y;
	int dx, dy;
	const unsigned char *s;
	unsigned char *d;
	unsigned int height, new_height;

	if (!src || !dst || !src_len || !dst_len || (channels != 3 && channels != 4) ||
	    !width || !new_width || width > 20000 || new_width > 20000 ||
	    src_len % (width * channels) || dst_len % (new_width * channels) ||
	    src_len / (width * channels) > 20000 || dst_len / (new_width * channels) > 20000)
		return 0;
	height = src_len / (width * channels);
	new_height = dst_len / (new_width * channels);

	/* fixed point math idea taken from Imlib by
	 * Carsten Haitzler (Rasterman) */
	dx = (width << 16) / new_width;
	dy = (height << 16) / new_height;

	py = 0;

	d = dst;

	if (channels == 4) {
		for (y = 0; y < new_height; y++) {
			t = width * (py >> 16);

			s = src + (t << 2);	/* src+t*4 */

			ox = 0;
			px = 0;
			for (x = 0; x < new_width; x++) {
				px += dx;

				*(d++) = *(s);
				*(d++) = *(s + 1);
				*(d++) = *(s + 2);
				*(d++) = *(s + 3);

				t = (px - ox) >> 16;
				ox += t << 16;

				s += t << 2;	/* t*4 */
			}
			py += dy;
		}
	} else {
		for (y = 0; y < new_height; y++) {
			t = width * (py >> 16);

			s = src + (t << 1) + t;	/* src+t*3 */

			ox = 0;
			px = 0;
			for (x = 0; x < new_width; x++) {
				px += dx;

				*(d++) = *(s);
				*(d++) = *(s + 1);
				*(d++) = *(s + 2);

				t = (px - ox) >> 16;
				ox += t << 16;

				s += (t << 1) + t;	/* t*3 */
			}
			py += dy;
		}
	}

	return 1;
}
