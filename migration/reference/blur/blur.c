/*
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
#include <string.h>

/* The RBlurImage loop from wrlib/convolve.c. Use a caller-owned previous
 * scanline, as the bridge observes mutations to both buffers. The original
 * starts on the FIRST image row, reads and writes channels in place, and
 * resets the previous-row cursor to the SECOND pixel offset (2 * ch).
 * Preserve all three details, including the treatment of alpha.
 *
 * In the original, on y >= 2 at x == width - 2, prev + ch is outside
 * malloc(width * ch). This affects width >= 3 and height >= 4. Only that
 * undefined read uses a zero sentinel here. Other reads keep their original
 * addresses. Check the integer offset before forming the pointer. Tiny
 * images have no iterations and need no out-of-range cursor arithmetic.
 */
unsigned int wr_blur(unsigned char *pixels, size_t len, unsigned char *previous,
                     size_t prev_len, unsigned int width, unsigned int channels)
{
    if (!pixels || !previous || !width || width > 20000 ||
        (channels != 3 && channels != 4))
        return 0;
    const size_t stride = width * channels;
    const size_t height = len / stride;
    if (prev_len < stride || !height || height > 20000 || len % stride)
        return 0;

    memcpy(previous, pixels, stride);
    if (width < 3 || height < 3)
        return 1;

#define MASK(prev, cur, next, ch) \
    (*(prev-ch) + *prev + ((size_t)(prev-previous) + ch < stride ? *(prev+ch) : 0) \
    +*(cur-ch) + 2 * *cur + *(cur+ch) \
    +*(next-ch) + *next + *(next+ch)) / 10

    unsigned char *ptr = pixels + channels;
    unsigned char *nptr = ptr + stride;
    unsigned char *pptr = previous + channels;
    for (size_t y = 1; y < height - 1; y++) {
        for (size_t x = 1; x < width - 1; x++) {
            for (unsigned int c = 0; c < channels; c++) {
                int tmp = *ptr;
                *ptr = MASK(pptr, ptr, nptr, channels);
                *pptr = tmp;
                ptr++;
                nptr++;
                pptr++;
            }
        }
        pptr = previous + 2 * channels;
        ptr += 2 * channels;
        nptr += 2 * channels;
    }
    return 1;
}
