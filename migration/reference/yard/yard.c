/* placement.c - window and icon placement on screen
 *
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


/* Scalar adaptation of the grid and traversal in PlaceIcon and wArrangeIcons. */
#define IY_VERT 1
#define IY_TOP 2
#define IY_RIGHT 4

typedef struct IconGrid {
    int primary;
    int secondary;
    int xo;
    int yo;
    int xs;
    int ys;
} IconGrid;

typedef struct IconPoint {
    int x;
    int y;
} IconPoint;

IconGrid wm_icon_grid(int sx1, int sy1, int sx2, int sy2, int isize, int yard)
{
    int xo, yo, xs, ys, pf, sf;
    if (isize <= 0)
        return (IconGrid){0, 0, 0, 0, 0, 0};
    int fullW = (sx2 - sx1) / isize;
    int fullH = (sy2 - sy1) / isize;
	/* icon yard boundaries */
	if (yard & IY_VERT) {
		pf = fullH;
		sf = fullW;
	} else {
		pf = fullW;
		sf = fullH;
	}
	if (yard & IY_RIGHT) {
		xo = sx2 - isize;
		xs = -1;
	} else {
		xo = sx1;
		xs = 1;
	}
	if (yard & IY_TOP) {
		yo = sy1;
		ys = 1;
	} else {
		yo = sy2 - isize;
		ys = -1;
	}


    return (IconGrid){pf, sf, xo, yo, xs, ys};
}

IconPoint wm_icon_point(IconGrid grid, int isize, int yard, int pi, int si)
{
    int xo = grid.xo, yo = grid.yo, xs = grid.xs, ys = grid.ys;
    int x, y;
			if (yard & IY_VERT) {
				x = xo + xs * (si * isize);
				y = yo + ys * (pi * isize);
			} else {
				x = xo + xs * (pi * isize);
				y = yo + ys * (si * isize);
			}

    return (IconPoint){x, y};
}
