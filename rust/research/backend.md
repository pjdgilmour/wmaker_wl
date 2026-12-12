# Wayland display and input backends

At revision `dd5e3d43`, Window Maker creates its own Wayland display and
manages clients in Rust. Winit supplies a single host window and input.
The login entry runs `--tty`, which delegates DRM and seat management to
Weston and starts the same nested compositor inside its kiosk shell.
The optional `--classic` path also starts Xwayland and the X11 window manager.
[Entry point](../wmaker-wayland/src/main.rs) · [Host window](../wmaker-wayland/src/winit.rs) · [Login entry](../../WindowMaker/wmaker-wayland.desktop)

## Current implementation

The optional `drm` feature now handles KMS, libinput and libseat in the
compositor process. The previous path remains available through `--weston`.
The direct build uses drm-rs legacy modesetting with double-buffered XRGB8888
scanout, per-controller page-flip events and one retained Pixman canvas
per output. On the first working GPU, existing routes have priority.
Mirrors keep their shared controller and active timing. Additional heads
use available controllers. The layout is horizontal and fixed at startup.
Virtual screens exercise the same renderer, frame callbacks and output
coordinates without touching a device. See [the GTK test](../../test/wayland-outputs.py).

## Direct DRM requirements

The following checks refer to the locally cached Smithay 0.7.0 source,
revision `a166cf4c94b5aedc332a65aa1dd753e8148829c3`. Its Cargo features
separate the nested and hardware backends. The direct path needs session
management, device discovery, input and display presentation.
[Project manifest](../wmaker-wayland/Cargo.toml) · [Smithay feature definitions](https://github.com/Smithay/smithay/blob/a166cf4c94b5aedc332a65aa1dd753e8148829c3/Cargo.toml)

- Handle session activation and suspension. Enumerate existing devices via
  `device_list()` before processing hotplug events. The udev event source
  reports subsequent changes only.
  [Libseat](https://github.com/Smithay/smithay/blob/a166cf4c94b5aedc332a65aa1dd753e8148829c3/src/backend/session/libseat.rs) · [Udev](https://github.com/Smithay/smithay/blob/a166cf4c94b5aedc332a65aa1dd753e8148829c3/src/backend/udev.rs)
- Handle relative motion for physical mice alongside absolute positioning.
  The initial Winit path consumed only absolute motion.
  [Window Maker input](../wmaker-wayland/src/input.rs) · [Libinput events](https://github.com/Smithay/smithay/blob/a166cf4c94b5aedc332a65aa1dd753e8148829c3/src/backend/libinput/mod.rs)
- Associate each output with a connector and CRTC, allocate compatible
  buffers and track completion per output. When using `DrmCompositor`,
  follow a successful `queue_frame` with `frame_submitted` on the corresponding
  VBlank event.
  [Smithay DRM example](https://github.com/Smithay/smithay/blob/a166cf4c94b5aedc332a65aa1dd753e8148829c3/src/backend/drm/compositor/mod.rs#L53-L124)

The 2026-12-12 build sandbox exposed no `/dev/dri`. Its initial
`pkg-config --modversion libseat libinput gbm libdrm libudev` probe could
resolve only libdrm. The [headless test](../../test/wayland-smoke.py)
exercises Wayland clients and optionally X11. Physical display modes,
VT switching and monitor hotplug require a separate hardware test.
