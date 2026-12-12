# blur-rs

`wr_blur(pixels, previous, width, channels)` filters packed RGB or RGBA data
in place, including alpha. The scratch buffer must hold one row. The function
returns 1 on success or 0 on an invalid layout. The public `RBlurImage`
wrapper still allocates and releases this row and handles allocation errors.

## Compatibility

The original loop filters the first row and leaves the last two alone.
After filtering the first row it starts the previous-row cursor at byte
offset `2 * channels`. When width is at least 3 and height at least 4, this
puts the right-hand neighbour of the final filtered pixel one pixel beyond
the allocation on each subsequent pass. That read has undefined behaviour.
Both the [bounded C reference](../../migration/reference/blur/blur.c) and
the Rust implementation supply a zero pixel only for that missing neighbour.
The original read/write order, row offsets and integer division are preserved.
This is not a mathematical convolution over an immutable source.

## Validation

From the repository root, run `rust-anything gate rust/blur-rs`. The 552
recordings include 246 rejected layouts, 104 tiny images without iterations,
64 filters with all neighbours available and 138 filters with the zero
sentinel. Both the image and the scratch buffer are checked.

The migration also compared 3,016 public ABI calls with RGB and RGBA inputs.
For 1,022 calls the expected output came from the original unmodified C
loop. For 1,746 calls the same compiled loop used a scratch allocator
returning `calloc(1, size + 4)` to supply the missing neighbour safely.
For 248 tiny images the expected pixels were the input bytes, since the
loop has no iterations. The comparison ran both with the assembly produced
by rustc and with the Rust Anything shadow wrapper. Neither run found any
differences. The results do not establish equivalence to arbitrary bytes
outside the original allocation.
