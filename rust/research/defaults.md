# Window Maker defaults, menus and session files

## Paths and precedence

Read a user domain from `$WMAKER_USER_ROOT/Defaults/<domain>`. When the
override is absent the root is `$HOME/GNUstep`. The C code expands leading
tilde and environment references in the override, including `$(HOME)`.
Isolate tests by clearing or overriding `WMAKER_USER_ROOT` as well as setting
the test home. See [userdefaults.c](../../WINGs/userdefaults.c#L49) and
[findfile.c](../../WINGs/findfile.c#L98).

[wdread](../../util/wdread.c#L89) reads the personal file alone. The window
manager uses case-insensitive keys, merges user dictionaries recursively over
the global file in `PKGCONFDIR`, and falls back to built-in values. A user
array replaces the global array. The configured system path can differ from
the default `<prefix>/etc/WindowMaker`. See [defaults.c](../../src/defaults.c#L900),
[domain initialization](../../src/defaults.c#L1011) and
[build paths](../../Makefile.am#L25).

## Parsing and launching

The native property list format supports dictionaries, arrays, hexadecimal
data, bare strings and quoted strings with escapes including octal bytes.
Dictionary entries end in semicolons. Nested arrays and quoted punctuation in
commands rule out splitting on commas or line breaks. See
[proplist.c](../../WINGs/proplist.c#L503) and [the parser](../../WINGs/proplist.c#L848).

[WMRootMenu](../../WindowMaker/Defaults/WMRootMenu) can hold a menu array
or point to a localized menu file. The first array element names the menu.
Items can contain nested submenus, a shortcut, a command and a parameter.
The legacy text menu and dynamic `OPEN_MENU` sources require separate handling.
See [configureMenu](../../src/rootmenu.c#L1476).

For an activated menu item, `EXEC` prefixes the command with `exec ` and
`SHEXEC` passes it directly. Both go through placeholder expansion and
`/bin/sh -c`. The Dock instead splits arguments and calls `execvp`. Prompts
such as `%a(...)` depend on interactive input. See
[rootmenu.c](../../src/rootmenu.c#L918), [misc.c](../../src/misc.c#L786),
[main.c](../../src/main.c#L300) and [dock.c](../../src/dock.c#L3101).

## Session ownership

[WMState](../../WindowMaker/Defaults/WMState.in) contains Dock applications,
Clip state and named workspaces. The X11 session also supports a screen suffix.
Preserve unrelated fields when saving a shared domain. The original writer
creates a temporary file beside the destination, flushes it and renames it.
See [screen.c](../../src/screen.c#L896) and
[WMWritePropListToFile](../../WINGs/proplist.c#L1643).
