/* SPDX-License-Identifier: LGPL-2.0-or-later
 * Private adapter for libwraster. Keep the RImage ABI and allocation in C.
 */
#ifndef WRASTER_TRANSFORM_H
#define WRASTER_TRANSFORM_H

#include <string.h>
#include "wraster.h"
#include "transform_rs.h"

static inline RImage *wraster_transform_image(RImage *source, unsigned int mode)
{
	RImage *target;
	size_t len;
	unsigned int channels;
	int swap = mode == 90 || mode == 270;

	if (!source || !source->data || source->width <= 0 || source->height <= 0)
		return NULL;

	channels = source->format == RRGBFormat ? 3 : 4;
	target = RCreateImage(swap ? source->height : source->width,
			      swap ? source->width : source->height, channels == 4);
	if (!target)
		return NULL;

	/* RCreateImage bounds both axes to 20000 and owns a disjoint allocation.
	 * Initialize the pixels before Rust borrows them as a mutable byte slice.
	 * The four bytes of MMX padding are outside both slices. */
	len = (size_t)source->width * source->height * channels;
	memset(target->data, 0, len);
	if (!wr_transform(source->data, len, target->data, len, source->width, channels, mode)) {
		RReleaseImage(target);
		return NULL;
	}
	return target;
}

#endif
