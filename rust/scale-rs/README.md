# scale-rs

This crate ports the packed RGB and RGBA nearest-neighbour loops of
`RScaleImage`. The C entry point in `wrlib/scale.c` owns RImage allocation
and the identical-size clone. It rejects zero-sized targets before calling
RCreateImage. The filtered `RSmoothScaleImage` path remains in C.

Use `scale_rs::port::wr_scale(src, dst, width, new_width, channels)` in Rust.
Each slice must contain whole rows of packed 3- or 4-byte pixels. Heights are
inferred from the lengths. Both axes must lie in 1..=20000 for each image.
The return value is 1 on success. Invalid layouts return 0 without writes.

The C symbol in `include/scale_rs.h` requires initialized, disjoint buffers.
Pass exact byte counts, excluding allocator padding. The 16.16 step is
truncated before sampling. For example, scaling a two-pixel row to six
pixels outputs four copies of the first pixel and two of the second.

## Verification

The reference in `../../migration/reference/scale` adapts the original
loops to caller-owned buffers. Rust Anything records the return value and
the entire output buffer, including invalid layouts. The benchmark excludes
RImage allocation, initialization and the same-size clone shortcut.

Run these commands from the crate directory.

```sh
rust-anything build .
rust-anything diff .
rust-anything bench .
rust-anything gate .
```

The recording was made with
`rust-anything record . --inputs ../../migration/reference/scale/inputs.jsonl`.
Keep the checked-in recording for later comparisons. For live comparisons
build the crate with `cargo build --release --features shadow`. Compile the C
reference with the symbol rename in `shadow/flags.txt`. Link the reference,
`shadow/scale_shadow.c` and the Rust library in place of the assembly object.
After calling RScaleImage, check `rust_anything_shadow_mismatches`.
