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

/* The original RBevelImage body calls only horizontal or vertical lines
 * within the image. Traverse those pixels inclusively as draw.c does, in
 * either direction, without advancing a pointer beyond the last pixel. */
enum { RAddOperation, RSubtractOperation, RNormalOperation };
enum { RBEV_RAISED2 = 2, RBEV_RAISED3 = 3 };
typedef struct { unsigned char red, green, blue, alpha; } RColor;
typedef struct { unsigned char *data; int width, height, channels; } RImage;

static void ROperateLine(RImage *image, int operation, int x, int y, int x1, int y1, const RColor *color)
{
	for (;;) {
		unsigned char *p = image->data + (y * image->width + x) * image->channels;
		if (operation == RNormalOperation) {
			p[0] = color->red;
			p[1] = color->green;
			p[2] = color->blue;
			if (image->channels == 4)
				p[3] = 255;
		} else {
			const int delta[3] = {color->red, color->green, color->blue};
			for (int i = 0; i < 3; ++i) {
				int value = operation == RAddOperation ? p[i] + delta[i] : p[i] - delta[i];
				p[i] = value > 255 ? 255 : value < 0 ? 0 : value;
			}
			if (image->channels == 4 && color->alpha < p[3])
				p[3] = color->alpha;
		}
		if (x == x1 && y == y1)
			return;
		x += (x < x1) - (x > x1);
		y += (y < y1) - (y > y1);
	}
}

static void RDrawLine(RImage *image, int x, int y, int x1, int y1, const RColor *color)
{
	ROperateLine(image, RNormalOperation, x, y, x1, y1, color);
}

static void RBevelImage(RImage * image, int bevel_type)
{
	RColor color;
	RColor cdelta;
	int w, h;

	if (image->width < 3 || image->height < 3)
		return;

	w = image->width;
	h = image->height;
	if (bevel_type > 0) {	/* raised */
		/* top */
		cdelta.alpha = 0;
		cdelta.red = cdelta.green = cdelta.blue = 80;
		ROperateLine(image, RAddOperation, 0, 0, w - 1, 0, &cdelta);
		if (bevel_type == RBEV_RAISED3 && w > 3)
			ROperateLine(image, RAddOperation, 1, 1, w - 3, 1, &cdelta);

		/* left */
		ROperateLine(image, RAddOperation, 0, 1, 0, h - 1, &cdelta);
		if (bevel_type == RBEV_RAISED3 && h > 3)
			ROperateLine(image, RAddOperation, 1, 2, 1, h - 3, &cdelta);

		/* bottom */
		color.alpha = 255;
		color.red = color.green = color.blue = 0;
		cdelta.red = cdelta.green = cdelta.blue = 40;
		if (bevel_type == RBEV_RAISED2 || bevel_type == RBEV_RAISED3) {
			ROperateLine(image, RSubtractOperation, 0, h - 2, w - 3, h - 2, &cdelta);
			RDrawLine(image, 0, h - 1, w - 1, h - 1, &color);
		} else {
			ROperateLine(image, RSubtractOperation, 0, h - 1, w - 1, h - 1, &cdelta);
		}

		/* right */
		if (bevel_type == RBEV_RAISED2 || bevel_type == RBEV_RAISED3) {
			ROperateLine(image, RSubtractOperation, w - 2, 0, w - 2, h - 2, &cdelta);
			RDrawLine(image, w - 1, 0, w - 1, h - 2, &color);
		} else {
			ROperateLine(image, RSubtractOperation, w - 1, 0, w - 1, h - 2, &cdelta);
		}
	} else {		/* sunken */
		cdelta.alpha = 0;
		cdelta.red = cdelta.green = cdelta.blue = 40;
		ROperateLine(image, RSubtractOperation, 0, 0, w - 1, 0, &cdelta);	/* top */
		ROperateLine(image, RSubtractOperation, 0, 1, 0, h - 1, &cdelta);	/* left */
		cdelta.red = cdelta.green = cdelta.blue = 80;
		ROperateLine(image, RAddOperation, 0, h - 1, w - 1, h - 1, &cdelta);	/* bottom */
		ROperateLine(image, RAddOperation, w - 1, 0, w - 1, h - 2, &cdelta);	/* right */
	}
}

unsigned int wr_bevel(unsigned char *pixels, size_t len, unsigned int width,
                      unsigned int channels, int bevel_type)
{
	if (!pixels || !len || !width || width > 20000 || (channels != 3 && channels != 4) ||
	    len % (width * channels) || len / (width * channels) > 20000)
		return 0;
	RImage image = { pixels, (int)width, (int)(len / (width * channels)), (int)channels };
	RBevelImage(&image, bevel_type);
	return 1;
}
