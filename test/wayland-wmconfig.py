#!/usr/bin/env python3
"""Compare classic wmmenugen output and check native argv encoding in isolation."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile


def verify(legacy, native, root):
    env = dict(HOME=str(root), PATH=os.environ["PATH"], LC_ALL="C", LC_MESSAGES="C",
               LANG="C", WMMENU_TERMINAL="foot", XDG_DATA_HOME=str(root),
               XDG_DATA_DIRS=str(root / "system"))
    original = legacy / "wmmenugen"
    rust = native / "wmmenugen-wayland"
    cases = 0

    def run(binary, args, **settings):
        # The original prints argv[0] verbatim in diagnostics, help and version.
        return subprocess.run(["wmmenugen", *args], executable=binary, cwd=root,
                              env={**env, **settings}, capture_output=True, timeout=10)

    def compare(*args, **settings):
        nonlocal cases
        a = run(original, args, **settings)
        b = run(rust, ("--compat", *args), **settings)
        assert a.returncode >= 0, a
        assert (a.returncode, a.stdout, a.stderr) == (b.returncode, b.stdout, b.stderr), (a, b)
        cases += 1
        return b

    cfg = root / "cfg"
    cfg.write_text('app name "Example"\napp exec "/bin/true"\n')
    for args in ((), ("--help",), ("-help",), ("-h",), ("--version",), ("--unknown",),
                 ("cfg",), ("-parser=wmconfig",), ("-parser=wmconfig", "/dev/null")):
        compare(*args)

    for invalid in ("", "unknown", "héllo wörld", "👍🏽 thumbs", "日本語", "e\u0301",
                    "İstanbul", "straße", "ılık ırmak", "👨‍👩‍👧 family", "a\u00a0b"):
        for args in (("-parser", invalid), (f"-parser={invalid}",), (f"-parser:{invalid}",)):
            assert compare(*args, "cfg").returncode == 2

    for parser in ("xdg", "wmconfig"):
        for args in (("-parser", parser), (f"-parser={parser}",), (f"-parser:{parser}",)):
            for missing in ("missing-input.txt", "área inexistente", "cfg/not-a-directory"):
                assert compare(*args, missing).returncode == 1

    for descriptor in (
        "",
        'a exec "./not-here"',
        'a name "Browse"\na exec "/bin/true"\na group "Network"',
        'a name "First"\na exec "/bin/true &"\na group ""',
        'a exec "/bin/true"',
        'a name "Nome com espaço"\na exec "/bin/true   & " # ignored\na group "Meus programas"',
        'a name "Hello"\na exec "/bin/true"\na group "Desktop/Settings"\n'
        'b exec "/bin/false"\nb group "Desktop"',
        'a name "Quit"\na exec "/bin/true"\na restart "quit"',
        'a name "Restart"\na exec "/bin/true"\na restart "restart"',
        'a name "Other"\na exec "/bin/false"\na restart "other"',
        'a name "Terminal"\na exec "/bin/echo hi"\na terminal "1"',
        'z name "zulu"\nz exec "/bin/true"\na name "Alpha"\na exec "/bin/false"',
        'x name "A"\nx exec "true"\nx group "Utility"\ny exec "/bin/false"\ny group "Network"',
        '# ignored\n   a    name    "Item" # x\na exec "true"',
        'one exec "/bin/true"\none group "Too/Deep"',
        'one exec "/bin/true"\none group "Applications"',
        'a name "Shell"\na exec "/bin/echo hello ; touch SHOULD_NOT_EXIST &"',
    ):
        cfg.write_text(descriptor + "\n")
        for args in (("-parser", "wmconfig"), ("-parser:wmconfig",), ("-parser=wmconfig",)):
            compare(*args, "cfg")

    # In normal mode, quoted argv must not turn into a legacy shell command.
    result = run(rust, ("-parser=wmconfig", "cfg"))
    assert result.returncode == 0 and b"EXEC," in result.stdout and b"SHEXEC" not in result.stdout
    assert b"';'" in result.stdout and not (root / "SHOULD_NOT_EXIST").exists()

    folder = root / "wmconfig"
    (folder / "sub").mkdir(parents=True)
    (folder / "a").write_text('a name "Alpha"\na exec "/bin/true"\n')
    (folder / "sub" / "b").write_text('b name "Beta"\nb exec "/bin/false"\n')
    (folder / "loop").symlink_to(folder)
    compare("-parser=wmconfig", "wmconfig")

    apps = root / "applications"
    apps.mkdir()
    desktop = apps / "b.desktop"
    cfg.write_text('a exec "/bin/true"\na name "WM"\na group "Utility"\n')
    for field in ("Exec=/bin/false", "Exec=/bin/echo %U", 'Exec=/bin/echo "two words" %% %c',
                  "Exec=/bin/echo %i %f", "Exec=/bin/echo %x", "Exec=/bin/echo\nTerminal=true",
                  "Exec=/bin/echo\nTryExec=/bin/false", "Exec=/bin/false\nNoDisplay=true"):
        desktop.write_text("[Desktop Entry]\nType=Application\nName=XDG\nName[pt_BR]=Localizado\n"
                           f"Categories=Utility;\n{field}\n")
        compare("-parser=wmconfig", "cfg", "-parser=xdg", "applications/b.desktop")
        compare("-parser:xdg", "applications", "-parser", "wmconfig", "cfg")
        compare("-parser=xdg", "applications/b.desktop", LC_MESSAGES="pt_BR.UTF-8")
    desktop.write_text("[Desktop Entry]\nType=Application\nName=Native\nExec=/bin/true\n")
    native_menu = run(rust, ())
    assert b"Native, EXEC" in native_menu.stdout and b"SHEXEC" not in native_menu.stdout
    assert not (root / "SHOULD_NOT_EXIST").exists()
    print(f"{cases} classic wmmenugen comparisons passed, native wmconfig and XDG modes verified")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(f"Usage: {sys.argv[0]} C_BIN_DIR RUST_BIN_DIR")
    with tempfile.TemporaryDirectory(prefix="wmaker-wmconfig-") as directory:
        verify(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), Path(directory))
