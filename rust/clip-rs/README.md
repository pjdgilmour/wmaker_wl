# clip-rs

Window Maker Clip geometry shared by the X11 and Wayland front ends.
Coordinates are relative to the top left of a square icon. The pressed
highlight covers a larger triangle than the arrow. The interactive area
extends two units farther before scaling to the icon size.

- `wm_clip_button(size, x, y)` returns 0 outside the arrows, 1 at the lower
  left (rewind), and 2 at the upper right (forward).
- `wm_clip_size(size)` determines the corner extent and title offset.
- `wm_clip_triangle(size, direction, background)` returns the arrow for
  background 0 and the pressed white triangle for background 1.
- `wm_clip_bevel(size, index)` returns one of the twelve strokes, in drawing
  order starting at index 0. The signed effect adds to or subtracts from
  each RGB channel. A zero effect draws an opaque black line.

The [C reference](../../migration/reference/clip/clip.c) extracts geometry
from `src/dock.c` without drawing or reading preferences. The multiplication
by icon size uses a wider integer to avoid overflow on synthetic extremes.
Run `rust-anything gate rust/clip-rs` from the repository root to check the
1,656 recordings. In the migration benchmark the four functions together
were about 1.3 times slower in Rust, with hit testing taking about 5 ns
instead of 3 ns per call.

The migration also compared the old and new drawing calls for all four
button states at every size from 16 through 512, plus clicks on every pixel
and a one-pixel exterior border. A separate libwraster test compared
482 RGB and RGBA tiles from 16 through 256, with identical pixel data.
