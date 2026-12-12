/* color.c - color stuff (rgb -> hsv convertion etc.)
 *
 * Raster graphics library
 *
 * Copyright (c) 1998-2003 Alfredo K. Kojima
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

#include <X11/Xlib.h>
#include "wraster.h"
#include "color_rs.h"

void RHSVtoRGB(const RHSVColor *hsv, RColor *rgb)
{
	unsigned int packed = ((unsigned int)hsv->hue << 16) |
	                      ((unsigned int)hsv->saturation << 8) | hsv->value;
	unsigned int color = wr_hsv_to_rgb(packed);

	rgb->red = color >> 16;
	rgb->green = color >> 8;
	rgb->blue = color;
}

void RRGBtoHSV(const RColor *rgb, RHSVColor *hsv)
{
	unsigned int packed = ((unsigned int)rgb->red << 16) |
	                      ((unsigned int)rgb->green << 8) | rgb->blue;
	unsigned int color = wr_rgb_to_hsv(packed);

	hsv->hue = color >> 16;
	hsv->saturation = color >> 8;
	hsv->value = color;
}
