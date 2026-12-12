# transform-rs

This crate implements libwraster's horizontal and vertical reflections and
clockwise rotations by 90, 180 and 270 degrees. The original C entry points
retain ownership of RImage allocation, angle normalization, clone and
reference-count behavior. Other angles still use the existing C fallback.

Call `transform_rs::port::wr_transform(src, dst, width, channels, mode)`
from Rust. Use mode 1 for horizontal reflection, 2 for vertical reflection
and 90, 180 or 270 for rotation. Both slices must contain exactly the same
number of tightly packed RGB or RGBA bytes. Each axis must be in 1..=20000.
Quarter turns exchange width and height. A return value of zero means that
the destination was left untouched.

The C adapter in `include/wraster_transform.h` supplies initialized,
non-overlapping input and output buffers and excludes the extra four bytes
allocated for MMX. The generated raw C API in `include/transform_rs.h`
requires the caller to uphold that same memory contract. The standalone
assembly build uses only libc's memcpy for external calls on x86-64 Linux.

## Verification

The C reference in `../../migration/reference/transform` adapts the original
source loops to two byte buffers. Signed integer offsets avoid forming
out-of-range pointers after the last pixel of a row. Rust Anything compares
the return code and all destination bytes, including invalid layouts.

Run these commands from the crate directory.

```sh
rust-anything build .
rust-anything diff .
rust-anything bench .
rust-anything gate .
```

The baseline was created with
`rust-anything record . --inputs ../../migration/reference/transform/inputs.jsonl`.
Keep the checked-in recording for later comparisons. The benchmark times
the byte transformations in that corpus. It excludes RImage allocation
and the C adapter's destination initialization.

For a side-by-side build, run `rust-anything shadow .` and
`cargo build --release --features shadow`. Compile the C reference with
the symbol rename from `shadow/flags.txt`. Link that object, the generated
`shadow/transform_shadow.c` and the Rust library in place of the assembly
object. Check `rust_anything_shadow_mismatches` after exercising the public
libwraster entry points.
