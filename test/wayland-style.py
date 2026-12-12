#!/usr/bin/env python3
"""Compare getstyle and setstyle to the C utilities in private domains.

Usage: python3 test/wayland-style.py C_BIN_DIR RUST_BIN_DIR
"""

from pathlib import Path
import os
import subprocess
import sys
import tempfile


def verify(legacy, native, root):
    homes = [root / "c", root / "rust"]
    domain = Path("user/Defaults/WindowMaker")
    themes = Path("user/Library/WindowMaker/Themes")
    for home in homes:
        (home / domain.parent).mkdir(parents=True)
    cases = 0

    def launch(index, tool, *args):
        home = homes[index]
        binary = (native / (tool + "-wayland")) if index else (legacy / tool)
        env = dict(os.environ, HOME=str(home), WMAKER_USER_ROOT=str(home / "user"), LC_ALL="C")
        env.pop("DISPLAY", None)
        env.pop("WAYLAND_DISPLAY", None)
        return subprocess.run(
            [tool, *args], executable=binary, cwd=home, env=env, capture_output=True, timeout=10
        )

    def compare(tool, *args, expected=0):
        nonlocal cases
        old, new = (launch(i, tool, *args) for i in (0, 1))
        assert old.returncode == new.returncode == expected, (old, new)
        assert old.stdout == new.stdout, (old, new)
        assert old.stderr == new.stderr, (old, new)
        cases += 1

    def configure(text):
        for home in homes:
            (home / domain).write_text(text)

    def compare_files(relative):
        old, new = ((home / relative).read_bytes() for home in homes)
        assert old == new, (relative, old, new)

    for tool in ("getstyle", "setstyle"):
        for flag in ("-h", "--help", "-v", "--version"):
            compare(tool, flag)
        for args in (("--bad",), ("-x",), ("one", "two")):
            compare(tool, *args, expected=1)
    compare("getstyle", "--pack", expected=1)
    compare("setstyle", expected=1)
    compare("setstyle", "--ignore", expected=1)
    compare("setstyle", *(["--ignore=KEY"] * 129), expected=1)

    initial = '{ Other=unrelated; WindowTitleFont=old; NormalCursor=(builtin, watch); }'
    configure(initial)
    compare("getstyle")
    compare("getstyle", "--theme-options")
    for index, home in enumerate(homes):
        result = launch(index, "getstyle", "-t", "--", home / "user/output.style")
        assert result.returncode == 0, result
    compare_files("user/output.style")

    base = Path(__file__).resolve().parents[1] / "WindowMaker"
    styles = sorted(base.glob("Styles/*.style")) + sorted(base.glob("Themes/*.style"))
    assert styles
    for style in styles:
        configure(initial)
        compare("setstyle", style)
        compare_files(domain)
        compare("getstyle", "-t")

    old_style = root / "legacy.style"
    old_style.write_text("""{
        FTitleColor = white;
        FTitleBack = (hgradient, "#eafffb", "#000102");
        UTitleBack = (spixmap, test, red);
        NormalCursor = (builtin, cross);
        WindowTitleFont = "-abc-helvetica-medium-r-normal--11-100-75-75-p-90-iso8859-1";
        LargeDisplayFont = "-abc-times-bold-i-normal--0-120-75-75-p-90-iso8859-1";
        MenuTextFont = "-broken";
        Nested = { New = x; };
    }""")
    for args in ((), ("--no-fonts",), ("--no-cursors",),
                 ("--ignore", "normalcursor", "--ignore=FTitleColor", "--ignore", "IconTitleBack")):
        configure(initial[:-1] + "Nested={Old=y;};}")
        compare("setstyle", *args, old_style)
        compare_files(domain)
        compare("getstyle", "-t")

    for home in homes:
        (home / "images").mkdir()
        for name in ("fill", "cursor", "mask"):
            (home / "images" / name).write_bytes(b"test image " + name.encode())
    configure("""{ PixmapPath=("~/images"); WorkspaceBack=(tpixmap, fill, black);
                   NormalCursor=(bitmap, cursor, mask); }""")
    compare("getstyle", "-pt", "Sample")
    bundle = themes / "Sample.themed"
    for name in ("style", "fill", "cursor", "mask"):
        compare_files(bundle / name)
    configure(initial)
    compare("setstyle", bundle)
    compare_files(domain)
    compare("getstyle", "--theme-options")
    for home in homes:
        (home / "other.themed").mkdir()
        (home / "other.themed/style").write_text("""{
            WorkspaceSpecificBack = ((solid, white), (fpixmap, wall, blue));
            MenuTitleBack = (tvgradient, tile, 100, green, red);
            MoveCursor = (bitmap, cursor, mask);
        }""")
    configure(initial)
    compare("setstyle", "other.themed")
    compare_files(domain)
    compare("getstyle", "-t")

    # Safety differences. The native CLI refuses to overwrite existing packs,
    # follow output symlinks, or partially apply a truncated/invalid theme.
    home = homes[1]
    original = (home / domain).read_bytes()
    for data in (b"{ broken", b"(array)", b"{} junk", b"{ bad=<abc>; }"):
        (home / "bad").write_bytes(data)
        assert launch(1, "setstyle", "bad").returncode == 1
        assert (home / domain).read_bytes() == original
    (home / "bad.themed").mkdir()
    (home / "bad.themed/style").write_text('{ IconBack=(tpixmap,"../file",white); }')
    assert launch(1, "setstyle", "bad.themed").returncode == 1
    assert (home / domain).read_bytes() == original
    (home / "bad.themed/style").write_text('{ IconBack=(tpixmap,link,white); }')
    (home / "bad.themed/link").symlink_to(home / domain)
    assert launch(1, "setstyle", "bad.themed").returncode == 1
    assert (home / domain).read_bytes() == original
    (home / "link").symlink_to(domain)
    assert launch(1, "getstyle", "link").returncode == 1
    assert (home / domain).read_bytes() == original
    assert launch(1, "getstyle", "-p", "../bad").returncode == 1
    assert launch(1, "getstyle", "-p", "Sample").returncode == 1
    compare_files(bundle / "style")
    configure("{ WorkspaceBack=(tpixmap, absent, white); }")
    assert launch(1, "getstyle", "-p", "Missing").returncode == 1
    assert not (home / themes / "Missing.themed").exists()
    print(f"getstyle/setstyle: {cases} comparisons, {len(styles)} styles and safety checks passed")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    with tempfile.TemporaryDirectory() as directory:
        verify(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), Path(directory))
