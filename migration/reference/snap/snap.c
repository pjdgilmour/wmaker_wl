/*
 *  Window Maker window manager
 *
 *  Copyright (c) 1997-2003 Alfredo K. Kojima
 *
 *  This program is free software; you can redistribute it and/or modify
 *  it under the terms of the GNU General Public License as published by
 *  the Free Software Foundation; either version 2 of the License, or
 *  (at your option) any later version.
 *
 *  This program is distributed in the hope that it will be useful,
 *  but WITHOUT ANY WARRANTY; without even the implied warranty of
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 *  GNU General Public License for more details.
 *
 *  You should have received a copy of the GNU General Public License along
 *  with this program; if not, see <https://www.gnu.org/licenses/>.
 */

/* From src/moveres.c. Pass the screen and preference fields by value. */
enum {
		SNAP_NONE,
		SNAP_LEFT,
		SNAP_RIGHT,
		SNAP_TOP,
		SNAP_BOTTOM,
		SNAP_TOPLEFT,
		SNAP_TOPRIGHT,
		SNAP_BOTTOMLEFT,
		SNAP_BOTTOMRIGHT
	};

typedef struct SnapRect {
    int x;
    int y;
    unsigned int width;
    unsigned int height;
} SnapRect;

int wm_snap_direction(int x, int y, int width, int height, int edge, int corner)
{
	if (x < corner && y < corner)
		return SNAP_TOPLEFT;
	if (x < corner && y >= height - corner)
		return SNAP_BOTTOMLEFT;
	if (x < edge)
		return SNAP_LEFT;

	if (x >= width - corner && y < corner)
		return SNAP_TOPRIGHT;
	if (x >= width - corner && y >= height - corner)
		return SNAP_BOTTOMRIGHT;
	if (x >= width - edge)
		return SNAP_RIGHT;

	if (y < edge)
		return SNAP_TOP;
	if (y >= height - edge)
		return SNAP_BOTTOM;
	return SNAP_NONE;
}

SnapRect wm_snap_rect(int direction, int x, int y, unsigned int width, unsigned int height, int maximize)
{
	switch (direction) {
	case SNAP_LEFT:
		width /= 2;
		break;

	case SNAP_RIGHT:
		width /= 2;
		x += width;
		break;

	case SNAP_TOP:
		if (!maximize)
			height /= 2;
		break;

	case SNAP_BOTTOM:
		height /= 2;
		y += height;
		break;

	case SNAP_TOPLEFT:
		width /= 2;
		height /= 2;
		break;

	case SNAP_TOPRIGHT:
		width /= 2;
		height /= 2;
		x += width;
		break;

	case SNAP_BOTTOMLEFT:
		width /= 2;
		height /= 2;
		y += height;
		break;

	case SNAP_BOTTOMRIGHT:
		width /= 2;
		height /= 2;
		x += width;
		y += height;
		break;
	}

    return (SnapRect){x,y,width,height};
}
