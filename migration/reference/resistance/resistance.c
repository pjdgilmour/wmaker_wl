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

/* Horizontal half of updateWindowPosition. The vertical half is identical
 * after renaming the axes. The caller supplies the four candidate edges. */
typedef struct AxisEdges {
    int start_before;
    int start_after;
    int end_before;
    int end_after;
} AxisEdges;

int wm_resist_axis(int requested, int length, int actual, int delta, AxisEdges edges, int resist, int attract)
{
	int newX = actual;
	int dx = delta;
	int hresist = 0;
	int winL = requested;
	int winR = requested + length;
	int l_edge = edges.start_before;
	int r_edge = edges.start_after;
	int edge_l = edges.end_before;
	int edge_r = edges.end_after;

	if ((winL - l_edge) < (r_edge - winL)) {
		if (resist > 0) {
			if ((attract && winL <= l_edge + resist && winL >= l_edge - resist)
			    || (dx < 0 && winL <= l_edge && winL >= l_edge - resist)) {
				newX = l_edge;
				hresist = 1;
			}
		}
	} else {
		if (resist > 0 && attract && winL >= r_edge - resist && winL <= r_edge + resist) {
			newX = r_edge;
			hresist = 1;
		}
	}

	if ((winR - edge_l) < (edge_r - winR)) {
		if (resist > 0 && attract && winR <= edge_l + resist && winR >= edge_l - resist) {
			newX = edge_l - length;
			hresist = 1;
		}
	} else {
		if (resist > 0) {
			if ((attract && winR >= edge_r - resist && winR <= edge_r + resist)
			    || (dx > 0 && winR >= edge_r && winR <= edge_r + resist)) {
				newX = edge_r - length;
				hresist = 1;
			}
		}
	}

	if (((dx > 0 && requested - actual > 0)
	     || (dx < 0 && requested - actual < 0)) && !hresist)
		newX = requested;
	return newX;
}
