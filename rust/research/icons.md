# Icon placement and workspace semantics

* `src/WindowMaker.h:192–197`, `src/defaults.c:269–277,334–366` and
  `src/startup.c:579–584` define the eight IconPosition values. The low bits
  select vertical traversal (1), top (2) and right (4). The default is blh,
  or zero. IconSize defaults to 64 and values below 16 become 16.
* `src/placement.c:100–229` uses the usable area of the selected head and
  removes one icon width plus DOCK_EXTRA_SPACE on the Dock side. Only
  full cells count. Right and bottom placement start at the far edge minus
  one icon width, even when the extent has a remainder. Scan along the
  primary axis first. An empty grid or a full grid returns (0, 0).
* `src/placement.c:48–98,177–197` reserves positions of undocked application
  icons, mapped miniwindows and manually moved icons. Workspace filtering
  accounts for omnipresent windows and StickyIcons. Each coordinate marks
  both `x / size` and `(x + size / 2) / size`, likewise for y. These are
  absolute coordinates with integer division toward zero. A Rust set of
  coordinate pairs avoids indexing a pixel-sized allocation with signed
  monitor offsets.
* `src/actions.c:1491–1525,2145–2288` skips repeated iconification, remembers
  moved icons, and treats rearrangement separately. Applications are placed
  before miniwindows. A full rearrangement clears the manual position flag.
  Changing IconPosition requests a full rearrangement (`src/defaults.c:3486`).
* `src/dock.c:1419–1452,1830–1863,3366–3390,4291–4320` ties the Clip to
  the current workspace. It shows the one-based number and optional name,
  tracks collapse state, and can share icons across workspaces. The Dock
  snaps to the nearest side when restored. A launcher tile alone does not
  implement this state model.
* At baseline commit dd5e3d43, `rust/wmaker-wayland/src/frame.rs:86–97,163–225`
  stores each miniature position on its window and searches the active space
  only. Its fixed 64-pixel grid starts at bottom left. Rendering, input
  targets and cache invalidation must agree on tile geometry after resizing
  an output or changing workspaces.
