/* SPDX-License-Identifier: LGPL-2.0-or-later
 * Flip: Copyright (c) 2014-2021 Window Maker Team
 * Rotate: Copyright (c) 2000-2003 Alfredo K. Kojima
 *
 * The RGB/RGBA loops from wrlib/{flip,rotate}.c with caller-owned storage.
 * Use signed byte offsets for the destination so that stepping off the
 * image at the end of a scanline never forms an out-of-bounds pointer.
 */
#include <stddef.h>
#include <string.h>

unsigned int wr_transform(const unsigned char *src, size_t src_len,
                          unsigned char *dst, size_t dst_len,
                          unsigned int width, unsigned int channels, unsigned int mode)
{
    if (!src || !dst || src_len != dst_len || !src_len || !width || width > 20000 ||
        (channels != 3 && channels != 4) || src_len % (channels * width))
        return 0;
    size_t height = src_len / (channels * width);
    if (height > 20000)
        return 0;

    ptrdiff_t stride = channels * width, offset;
    switch (mode) {
    case 1:
        offset = stride - channels;
        for (size_t y = height; y; y--) {
            for (unsigned x = 0; x < width; x++) {
                memcpy(dst + offset, src, channels);
                src += channels;
                offset -= (ptrdiff_t)channels;
            }
            offset += stride * 2;
        }
        break;
    case 2:
        offset = (ptrdiff_t)src_len - stride;
        for (size_t y = 0; y < height; y++) {
            for (unsigned x = 0; x < width; x++) {
                memcpy(dst + offset, src, channels);
                src += channels;
                offset += (ptrdiff_t)channels;
            }
            offset -= stride * 2;
        }
        break;
    case 180:
        offset = (ptrdiff_t)src_len - channels;
        for (size_t y = 0; y < height; y++) {
            for (unsigned x = 0; x < width; x++) {
                memcpy(dst + offset, src, channels);
                src += channels;
                offset -= (ptrdiff_t)channels;
            }
        }
        break;
    case 90:
        for (size_t x = height; x; x--) {
            offset = channels * (x - 1);
            for (unsigned y = width; y; y--) {
                memcpy(dst + offset, src, channels);
                src += channels;
                offset += (ptrdiff_t)(channels * height);
            }
        }
        break;
    case 270:
        for (size_t x = height; x; x--) {
            offset = src_len - x * channels;
            for (unsigned y = width; y; y--) {
                memcpy(dst + offset, src, channels);
                src += channels;
                offset -= (ptrdiff_t)(channels * height);
            }
        }
        break;
    default:
        return 0;
    }
    return 1;
}
