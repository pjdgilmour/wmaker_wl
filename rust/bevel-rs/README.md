# bevel-rs

This crate implements Window Maker's classic relief edges. The public
`RBevelImage` entry point in `wrlib/misc.c` borrows initialized, tightly packed
RGB or RGBA pixels through the C symbol in `include/bevel_rs.h`. It excludes
the four padding bytes that RCreateImage reserves for MMX.

Rust callers use `bevel_rs::port::wr_bevel(pixels, width, channels, mode)`.
The height follows from the buffer length. Each dimension must be between
1 and 20000. The return value is 1 on success, including a no-op for an
axis shorter than three pixels. An invalid layout returns 0 without writes.

| Mode | Behavior |
| --- | --- |
| RBEV_SUNKEN (-1) | Darken the top and left, lighten the bottom and right |
| RBEV_RAISED (1) | Lighten the top and left, darken the bottom and right |
| RBEV_RAISED2 (2) | Raised title edges with an opaque black outer shadow |
| RBEV_RAISED3 (3) | Icon edges with an additional inner highlight |

For a flat texture skip the call, as the classic texture renderer does.
Passing zero directly to RBevelImage produces a sunken bevel. In RGBA
the original add and subtract operations set alpha to zero. The black
edges set alpha to 255. A height of four reverses the inner vertical
highlight's direction, covering both y=1 and y=2.

`port::raised2(rgb, x, y, width, height)` samples the corresponding raised
title edge without rendering the whole texture. Pass unclipped coordinates
and dimensions. Tests compare the samples against `wr_bevel`.

## Verification

The bounded reference in `../../migration/reference/bevel` contains the
original RBevelImage body and a subset of draw.c's line operations for its
axis-aligned, in-bounds segments. Rust Anything compares both the return
value and the modified image. The benchmark measures these kernels.
The public ABI was also checked against the original RBevelImage linked
with libwraster's own ROperateLine and RDrawLine.

Run from the crate directory.

```sh
rust-anything build .
rust-anything diff .
rust-anything bench .
rust-anything gate .
```

The baseline was created with
`rust-anything record . --inputs ../../migration/reference/bevel/inputs.jsonl`.
Keep the checked-in cases for later comparisons. To run a shadow build,
compile the C reference using the rename from `shadow/flags.txt`. Link the
result, `shadow/bevel_shadow.c` and the Rust library built with
`cargo build --release --features shadow` instead of the assembly object.
Check `rust_anything_shadow_mismatches` after exercising the public API.
