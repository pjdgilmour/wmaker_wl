/* dock.c- built-in Dock module for WindowMaker
 *
 *  Window Maker window manager
 *
 *  Copyright (c) 1997-2003 Alfredo K. Kojima
 *  Copyright (c) 1998-2003 Dan Pascu
 *  Copyright (c) 2009-2023 Window Maker Team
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

/* Geometry from src/dock.c, passing wPreferences.icon_size as size.
 * CLIP_BUTTON_SIZE comes from src/wconfig.h. Keep the original integer
 * rounding, widening only the multiply for synthetic extreme sizes.
 * The original startup code enforces a minimum size of 16. */
#define CLIP_REWIND 1
#define CLIP_IDLE 0
#define CLIP_FORWARD 2
#define CLIP_BUTTON_SIZE 23

typedef struct ClipTriangle {
    int x0;
    int y0;
    int x1;
    int y1;
    int x2;
    int y2;
} ClipTriangle;

typedef struct ClipLine {
    int x0;
    int y0;
    int x1;
    int y1;
    int effect;
} ClipLine;

int wm_clip_size(int size)
{
    return CLIP_BUTTON_SIZE * (long long)size / 64;
}

/* getClipButton */
int wm_clip_button(int size, int px, int py)
{
    int pt = (CLIP_BUTTON_SIZE + 2) * (long long)size / 64;
    if (px < 0 || py < 0 || px >= size || py >= size)
        return CLIP_IDLE;

    if (py <= pt - (size - 1 - px))
        return CLIP_FORWARD;
    else if (px <= pt - (size - 1 - py))
        return CLIP_REWIND;
    return CLIP_IDLE;
}

/* paintClipButtons. The optional background is the larger white triangle. */
ClipTriangle wm_clip_triangle(int size, int direction, int background)
{
    if (size <= 0)
        return (ClipTriangle){0};
    int pt = CLIP_BUTTON_SIZE * (long long)size / 64;
    int tp = size - pt;
    int as = pt - 15;

    if (background) {
        if (direction == CLIP_FORWARD)
            return (ClipTriangle){tp + 1, 1, size - 2, 1, size - 2, pt - 1};
        if (direction == CLIP_REWIND)
            return (ClipTriangle){1, tp, pt, size - 2, 1, size - 2};
    } else {
        if (direction == CLIP_FORWARD)
            return (ClipTriangle){size - 5 - as, 5, size - 6, 5, size - 6, 4 + as};
        if (direction == CLIP_REWIND)
            return (ClipTriangle){5, size - 5 - as, 5, size - 6, 4 + as, size - 6};
    }
    return (ClipTriangle){0};
}

/* wClipMakeTile drawing order. Return the signed RAdd/RSubtract amount,
 * or zero for the solid black RDrawLine. */
ClipLine wm_clip_bevel(int size, int index)
{
    if (size <= 0)
        return (ClipLine){0};
    int pt = CLIP_BUTTON_SIZE * (long long)size / 64;
    int tp = size - 1 - pt;
    int as = pt - 15;

    switch (index) {
    case 0: return (ClipLine){tp, 0, size - 2, pt - 1, -60};
    case 1: return (ClipLine){tp - 1, 0, size - 1, pt + 1, 0};
    case 2: return (ClipLine){tp, 2, size - 3, pt, 80};
    case 3: return (ClipLine){size - 7 - as, 4, size - 5, 4, -60};
    case 4: return (ClipLine){size - 6 - as, 5, size - 5, 6 + as, -60};
    case 5: return (ClipLine){size - 5, 4, size - 5, 6 + as, 80};
    case 6: return (ClipLine){2, tp + 2, pt - 2, size - 3, 60};
    case 7: return (ClipLine){0, tp - 1, pt + 1, size - 1, 0};
    case 8: return (ClipLine){0, tp - 2, pt + 1, size - 2, -80};
    case 9: return (ClipLine){4, size - 7 - as, 4, size - 5, -60};
    case 10: return (ClipLine){5, size - 6 - as, 6 + as, size - 5, -60};
    case 11: return (ClipLine){4, size - 5, 6 + as, size - 5, 80};
    default: return (ClipLine){0};
    }
}
