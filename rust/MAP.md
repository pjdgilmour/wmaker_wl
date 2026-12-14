# Window Maker Rust migration

The Wayland entry point is [wmaker-wayland](wmaker-wayland/src/main.rs).
Use Makefile.wayland for a standalone build of the twelve Rust binaries. The original X11 application, its
toolkit and its utilities still build through Autotools. See the
[build and run instructions](../README#rust-and-wayland).

## Shared routines

| Library | Callers | Exact cases on 2026-12-14 |
| --- | --- | ---: |
| [geometry-rs](geometry-rs/src/port.rs) | X11 and Wayland placement | 499 |
| [color-rs](color-rs/src/port.rs) | libwraster and Wayland frames | 538 |
| [yard-rs](yard-rs/src/port.rs) | PlaceIcon, wArrangeIcons and Wayland miniatures | 587 |
| [snap-rs](snap-rs/src/port.rs) | moveres.c and Wayland window snapping | 975 |
| [gradient-rs](gradient-rs/src/port.rs) | libwraster and native title, grip and background gradients | 391 |
| [resistance-rs](resistance-rs/src/port.rs) | moveres.c and native pointer dragging | 2,445 |
| [alpha-rs](alpha-rs/src/port.rs) | RCombineAlpha, icons, wallpapers and viewer | 1,617 |
| [transform-rs](transform-rs/src/port.rs) | RFlipImage, right-angle rotations and viewer | 518 |
| [token-rs](token-rs/src/port.rs) | WUtil wtokennext and native Dock argument splitting | 610 |
| [scale-rs](scale-rs/src/port.rs) | RScaleImage and native viewer zoom | 553 |
| [bevel-rs](bevel-rs/src/port.rs) | RBevelImage, native title bars and icon textures | 713 |
| [clip-rs](clip-rs/src/port.rs) | Dock button hit testing, Clip arrows and bevels in both desktops | 1,656 |
| [blur-rs](blur-rs/src/port.rs) | RBlurImage and native viewer blur | 552 |

Each library uses a standalone C reference under
[migration/reference](../migration/reference). Run `rust-anything gate rust/<crate>`
for each. The repository-level map counts the references as source units and
does not associate these extracted routines with their original translation
units. The thirteen gates cover 11,654 recorded comparisons. The resistance
reference compiled without optimisation gave different answers on 18
synthetic signed overflow cases. Rust defines wrapping arithmetic here.
The optimized reference matched all 2,445 recorded cases. The gate is
specific to that reference and does not promise portability of C overflow.

In 138 blur recordings the legacy algorithm would fetch a pixel beyond
the previous row. The bounded reference and Rust use a zero pixel there.
See [blur validation](blur-rs/README.md). Filtered scaling remains in C.

## Desktop scope

The [classic menu parser](wmaker-wayland/src/menu_parser.rs) reads the
WINGs syntax and macros. [Dynamic sources](wmaker-wayland/src/rootmenu.rs)
run on demand. [Command expansion](wmaker-wayland/src/menu_command.rs)
handles prompts and reads PRIMARY asynchronously. See the [nested menu
test](../test/wayland-rootmenu.py) for the pipe cache and cancellation.
[Groups](wmaker-wayland/src/groups.rs), [marks](wmaker-wayland/src/marks.rs)
and [stacking](wmaker-wayland/src/stacking.rs) share the compositor's
workspace and session handling.

The [scale preference](wmaker-wayland/src/scale.rs) applies to the whole
Wayland desktop. [Output handling](wmaker-wayland/src/outputs.rs) keeps
logical geometry aligned with xdg-output. See [HiDPI testing](../test/wayland-hidpi.py)
for live multi-monitor coverage.

The native shell reads GNUstep property lists and provides window management,
classic and XDG application menus, editable Dock launchers, a workspace
Clip, application rules, miniatures, resistance and optional edge snapping.
[The installed desktop test](../test/wayland-desktop.py) starts the Rust
preferences panel and viewer on a private headless output and checks their
Wayland surface commits. [The graphical test](../test/wayland-smoke.py) checks configure
and frame events on the standalone virtual display or a private Weston
output and optionally checks X11 clients. The CLI recorder cannot exercise
an interactive Wayland session.

[Session handling](wmaker-wayland/src/restore.rs) stores geometry, workspace,
shade, miniaturization, maximization, marks, shortcut masks and launcher keys in a
separate domain. [The session test](../test/wayland-session.py) restarts
the compositor twice and verifies the personal X11 state is unchanged.

The [DRM backend](wmaker-wayland/src/drm.rs) manages multiple KMS outputs on one card, libseat
and libinput. It shares the [software renderer](wmaker-wayland/src/software.rs)
with virtual outputs. [Two-screen tests](../test/wayland-outputs.py)
cover saved placement, maximize, fullscreen and restore. The
[selection test](../test/wayland-selection.py) checks primary selection
and clipboard transfers across GTK processes. Hardware validation and
display hotplug remain open. Other remaining work includes a full WINGs toolkit,
the rest of WPrefs and libwraster, X11 utilities, dockapps and
restoring applications that fork or lack a registered launcher. See the
[backend](research/backend.md), [defaults](research/defaults.md) and
[icon placement](research/icons.md) notes.

## WPrefs

[Appearance](wmaker-wayland/src/bin/wprefs/appearance.rs) follows the eight
texture targets, 15 colors, 24 samples and menu styles in Appearance.c.
The [texture editor](wmaker-wayland/src/bin/wprefs/texture_panel.rs) uses
the property list types of TexturePanel.c. The WINGs RGB color panel and
file picker are partial. The [menu palettes](wmaker-wayland/src/bin/wprefs/menu_ui.rs)
use a child Wayland surface and support drag and drop. Detachable submenus
and editing external scripts remain open.
[KeyboardShortcuts.c](../WPrefs.app/KeyboardShortcuts.c) supplies the order
of 95 actions. 88 have native handlers. The remaining seven are Hide,
Hide Others, workspace map, keyboard move/resize
and the three screen capture actions. Relaunch requires a known launcher.
Desktop and WMRootMenu shortcuts share the keychain lookup. The compositor uses the menu defined by WMRootMenu.

The [section catalogue](wmaker-wayland/src/bin/wprefs/panels.rs) follows the
16 calls enabled in WPrefs.app/WPrefs.c. The classic build disables the
experimental keyboard settings and themes pages. The [native client](wmaker-wayland/src/bin/wprefs-wayland.rs)
keeps per-page changes and translates the four hot corner fields to one
HotCornerActions array. [Menu editing](wmaker-wayland/src/bin/wprefs/menu.rs)
and [font selection](wmaker-wayland/src/bin/wprefs/fonts.rs) have separate
views. The compositor handles [shortcuts](wmaker-wayland/src/shortcuts.rs),
[hot corners](wmaker-wayland/src/corners.rs) and [delayed raise](wmaker-wayland/src/raise.rs).
The Expert panel follows the 30 entries of the RandR build without XKB_MODELOCK.
NoXSetStuff belongs to the WPrefs domain. SwitchPanelImages keeps its image
list unless explicitly disabled. A dagger marks settings implemented only
in the original desktop.

## Original units

The following inventory tracks original source groups from
`rust-anything analyze . --lang c --whole-app --json`. A group is open
until all of its required behaviour is covered. Extracted reference files
are tracked by the library gates above.

| Wave | Source group | Status |
| ---: | --- | --- |
| 0 | `WINGs/Examples/` | open |
| 0 | `WINGs/Extras/` | open |
| 0 | `WINGs/Tests/` | open |
| 0 | `WINGs/WINGs/` | open |
| 0 | `WPrefs.app/` | 16 native sections, partial controls |
| 0 | `src/GNUstep.h` | open |
| 0 | `src/extend_pixmaps.h` | open |
| 0 | `src/geomview.c` | open |
| 0 | `src/keybind.h` | partial, native shortcuts in original dispatch order |
| 0 | `src/keytree.c` | partial, key sequences |
| 0 | `src/osdep.h` | open |
| 0 | `src/xutil.c` | open |
| 0 | `util/` | partial, defaults, icons, styles, fonts, backgrounds, XDG and wmconfig menus, viewer |
| 0 | `wmlib/` | open |
| 0 | `wrlib/` | partial, RGB/HSV, gradients, alpha, flips, right-angle rotations, scaling and blur |
| 1 | `WINGs/` | partial, command tokenizer and classic menu parser |
| 1 | `src/WindowMaker.h` | open |
| 1 | `src/def_pixmaps.h` | open |
| 1 | `src/osdep_bsd.c` | open |
| 1 | `src/osdep_darwin.c` | open |
| 1 | `src/osdep_linux.c` | open |
| 1 | `src/osdep_stub.c` | open |
| 2 | `src/xmodifier.c` | open |
| 3 | `src/actions.c` | partial, icon arrangement and selection |
| 3 | `src/appicon.c` | open |
| 3 | `src/application.c` | open |
| 3 | `src/appmenu.c` | open |
| 3 | `src/balloon.c` | open |
| 3 | `src/client.c` | open |
| 3 | `src/colormap.c` | open |
| 3 | `src/cycling.c` | open |
| 3 | `src/defaults.c` | open |
| 3 | `src/dialog.c` | open |
| 3 | `src/dock.c` | partial, launchers, editing and raise/lower within configured levels |
| 3 | `src/dockedapp.c` | open |
| 3 | `src/event.c` | partial, shortcut dispatch, selection, window marks and monitor switch |
| 3 | `src/framewin.c` | open |
| 3 | `src/icon.c` | open |
| 3 | `src/main.c` | open |
| 3 | `src/menu.c` | open |
| 3 | `src/misc.c` | open |
| 3 | `src/monitor.c` | open |
| 3 | `src/motif.c` | open |
| 3 | `src/pixmap.c` | open |
| 3 | `src/placement.c` | partial, intersection and icon grid |
| 3 | `src/properties.c` | open |
| 3 | `src/randr.c` | open |
| 3 | `src/resources.c` | open |
| 3 | `src/rootmenu.c` | partial, native actions, traditional syntax, directories and pipe menus |
| 3 | `src/screen.c` | open |
| 3 | `src/session.c` | partial, layout, marks, shortcut masks, Dock and XDG launcher restoration |
| 3 | `src/shutdown.c` | open |
| 3 | `src/stacking.c` | partial, levels, fullscreen and omnipresence |
| 3 | `src/startup.c` | open |
| 3 | `src/superfluous.c` | open |
| 3 | `src/switchmenu.c` | partial, workspace and mark labels |
| 3 | `src/switchpanel.c` | open |
| 3 | `src/texture.c` | open |
| 3 | `src/usermenu.c` | open |
| 3 | `src/wcore.c` | open |
| 3 | `src/window.c` | open |
| 3 | `src/winmenu.c` | partial, options, shortcuts, maximization, workspace transfers and relaunch |
| 3 | `src/winspector.c` | open |
| 3 | `src/wmspec.c` | open |
| 3 | `src/workspace.c` | partial, switching, transfers, names, layers, creation and deletion |
| 3 | `src/wsmap.c` | open |
| 3 | `src/xdnd.c` | open |
| 3 | `src/xinerama.c` | open |
| 4 | `src/moveres.c` | partial, snap, resistance and group movement |
| 4 | `src/wdefaults.c` | partial, per-app icon and startup rules |
