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

#include <config.h>

#include <stdlib.h>
#include <X11/Xlib.h>

#include "wraster.h"
#include "../rust/blur-rs/include/blur_rs.h"

/* Apply libwraster's in-place 3x3 blur to all channels. */
int RBlurImage(RImage *image)
{
	unsigned int channels = image->format == RRGBAFormat ? 4 : 3;
	unsigned char *previous;
	size_t stride;
	int result;

	if (!image->data || image->width < 1 || image->width > 20000 ||
	    image->height < 1 || image->height > 20000) {
		RErrorCode = RERR_BADIMAGEFILE;
		return False;
	}

	stride = (size_t)image->width * channels;
	previous = calloc(stride, 1);
	if (!previous) {
		RErrorCode = RERR_NOMEMORY;
		return False;
	}

	result = wr_blur(image->data, stride * image->height, previous, stride,
			 image->width, channels);
	free(previous);
	return result;
}
