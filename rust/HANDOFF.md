# Rust migration checkpoint · 2026-12-14

[Build instructions](../README#rust-and-wayland) and [migration map](MAP.md).

The Rust desktop builds on Linux independently of the X11 tree. The
combined build also supports running the classic desktop inside Xwayland.
Neither build establishes parity with every original application. No full
app lift or graphical CLI replay has been established. The fallback rate
is unknown. The repository check with `rust-anything obligations . --check`
reports 1,523 uncovered exports and six unresolved families. It includes
examples and extracted references. These counts do not measure feature
parity. The thirteen shared Rust components have 11,654 exact comparisons against the
recorded C oracles. See the map for the resistance overflow and bounded blur caveats.

## Classic appearance

Use the original WMState, WindowMaker defaults and X11 drawing code as
references. At 100% the standard native server frame adds two pixels in
width and 35 in height. The 26-pixel top includes the outer border.
Button masks follow src/def_pixmaps.h. The icon regression test checks RGB
hashes from X11 for the Dock logo, default application and Clip with the
text regions excluded. The native font rasterizer differs from Xft. The
frame dimensions remain fixed with custom fonts. Client decorations are
still controlled by individual applications.

The native panel uses the WPrefs pictograms and 520 by 390 default size.
The banner and scrollable toolbar expose all 16 sections enabled in WPrefs.c.
The menu editor uses a Wayland subsurface. See the WPrefs section of the
map for the remaining gaps in texture editing, menus and keyboard actions.
Settings marked † are saved for X11 only. See [the migration map](MAP.md#wprefs). The root menu
preserves supported entries in their configured order. Traditional macros, file and directory
menus and both pipe formats are available. Opening a pipe executes its
configured command. Only use trusted menu definitions. The Dock and Clip use opposite
sides of the primary display. Arbitrary coordinates, running application
indicators and all Clip operations are still incomplete.

## Checks

- Use `make -f Makefile.wayland check` with the same FEATURES as the build.
  Both combined and standalone DRM configurations passed 170 Rust tests
  across the desktop and thirteen libraries. Run `make check` for the X11 tree.
- The CLI tests in test/wayland-{defaults,iconset,style,convertfonts,wmconfig}.py cover 543
  process comparisons, 48 concurrent updates and all 41 distributed styles.
  The two icon tools also passed 74 Rust Anything process replays in total.
- The [nested menu test](../test/wayland-rootmenu.py) drives the compositor
  on a private Weston and Xwayland display with XTest. It exercises dynamic
  keyboard bindings, cancellation, directory commands, PRIMARY transfer,
  prompts, mark capture, shortcut persistence and the installed styles menu.
  It compares the Clip pixels before and after raising and lowering it over
  a maximized client. It requires Weston, xwayland-run, libXtst and GTK 3.
- [Desktop test](../test/wayland-desktop.py) verifies client commits without
  a host compositor. [GTK smoke test](../test/wayland-smoke.py) checks two
  output configurations, optionally with a managed X11 window.
  The multi-output test restores a GTK client on a second monitor, maximizes
  it, requests fullscreen on both monitors and checks the restored size
  and monitor. A two-process test checks PRIMARY and CLIPBOARD separately.
- The [HiDPI test](../test/wayland-hidpi.py) checks monitor positions,
  protocol scale events and a GTK 4 fullscreen surface on the second output
  during live changes through 125%, 150%, 200%, 100% and back to 125%.
  On GTK 4.16.7, returning to 100% left the previous monitor dimensions in
  GdkMonitor. The live surface received the right size. The test also
  checks the protocol trace and monitor dimensions on a new connection.
  Reopen affected GTK clients if their monitor information stays stale.
- Isolated interactive checks covered the preferences panel, workspace
  wallpaper, viewer fullscreen, per-app icons, XDG launch, miniaturization
  on a different workspace, restore, Clip rename, Dock edits and edge snaps.
- [Session test](../test/wayland-session.py) exercises two virtual restarts
  and verifies launch references, workspace, geometry, flags and protection
  of the X11 domain and malformed files. A separate nested test moved a
  client, saved, restarted, confirmed the exact position and cleared it.
- [ABI comparison](../test/rust-abi.py) checks 4,084 calls against the
  previous libWUtil.so.5 and libwraster.so.6. The alpha adapter benchmark
  was 1.04 times slower on buffers and the pixel routine 1.2 times faster.
  The transform benchmark excludes allocation and destination preparation.

## Remaining work

- [DRM](wmaker-wayland/src/drm.rs) needs testing on a local console for
  modesetting, input, VT switch and resume, clean exit and display restoration.
  The virtual backend passed with two outputs. Direct KMS uses software
  rendering and a fixed horizontal layout on a single GPU. See the
  [backend notes](research/backend.md).
- Native WPrefs still lacks several WINGs controls and effects. Placement
  supports automatic, centred, random and cascade modes. The host controls
  nested pointer acceleration. Keyboard shortcuts can be multi-key sequences.
  Advanced prompt history, some built-in actions and legacy formats remain
  open. Native surfaces have no XID for %w. Primary selection text is passed
  as a shell argument. Menu files and pipe output are bounded. Rectangle
  selection uses a solid outline. Relaunch requires a recognized launcher.
  The viewer does not implement X11 drag and drop. Dockapps, reopening
  delegated clients, document restoration, additional X11 libraries and
  programs remain open.
- The defaults writers reject invalid input files and symbolic link targets.
  geticonset preserves the C restriction on paths outside the user root.
  The native style tools do not send X11 reconfiguration events. Package
  export requires a new simple name. Diagnostic strings and dictionary
  ordering can differ. XDG menu commands use argument lists instead of
  a command shell. The native menus and panel support Portuguese and English. Other
  locales fall back to English for these controls.
- wmmenugen-wayland --compat matched 71 of 71 recorded process results
  with identical argv[0] and passed 136 differential checks. That mode
  generates SHEXEC and should only be used for trusted descriptors. Keep
  wmmenugen for untested legacy inputs such as non-UTF-8 files and unusual
  XDG expansions. Native menus confirm EXIT and ignore RESTART.
- convertfonts preserves the original path restriction. Symbolic links
  and malformed values are rejected. Uncommon multibyte codesets may differ.
