/* flip.c - image flip
 *
 * Raster graphics library
 *
 * Copyright (c) 2014-2021 Window Maker Team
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

#include "config.h"

#include <X11/Xlib.h>

#include "wraster.h"
#include "rotate.h"
#include "wraster_transform.h"

/* Flip an image in the direction(s) specified */
RImage *RFlipImage(RImage *source, int mode)
{
	/* Security */
	if (source == NULL)
		return NULL;

	switch (mode & (RVerticalFlip | RHorizontalFlip)) {
	case RHorizontalFlip:
		return wraster_transform_image(source, 1);

	case RVerticalFlip:
		return wraster_transform_image(source, 2);

	case RHorizontalFlip | RVerticalFlip:
		return wraster_rotate_image_180(source);

	default:
		return RRetainImage(source);
	}
}
