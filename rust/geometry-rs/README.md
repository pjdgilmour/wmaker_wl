# Window Maker geometry

Window placement and monitor selection share these two C ABI functions with the
Wayland executable. The reference in `migration/reference/geometry.c` contains
the original functions from `src/placement.c` at revision `558e67f3`.

Run from the repository root:

```sh
rust-anything record rust/geometry-rs --inputs migration/reference/inputs.jsonl
rust-anything build rust/geometry-rs
rust-anything diff rust/geometry-rs
rust-anything bench rust/geometry-rs
rust-anything gate rust/geometry-rs
```

The recording includes touching and contained rectangles, negative monitor
coordinates and zero lengths. The C API uses signed integers. The Rust port
uses wrapping arithmetic at their limits to reproduce the recorded machine
results. Signed overflow in the C reference has no portable guarantee.
