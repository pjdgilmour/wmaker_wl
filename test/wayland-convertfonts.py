#!/usr/bin/env python3
"""Differential tests for the in-place Window Maker font conversion utility.

Usage: python3 test/wayland-convertfonts.py C_BIN_DIR RUST_BIN_DIR
"""

import os
from pathlib import Path
import subprocess
import sys
import tempfile


def verify(legacy, native, home):
    root = home / "user"
    root.mkdir()
    path = root / "sample.style"
    cases = 0

    def launch(directory, args, locale="C"):
        env = dict(os.environ, HOME=str(home), WMAKER_USER_ROOT=str(root), LC_ALL=locale)
        env.pop("DISPLAY", None)
        env.pop("WAYLAND_DISPLAY", None)
        return subprocess.run(
            ["convertfonts", *args], executable=directory / "convertfonts", cwd=root,
            env=env, capture_output=True, timeout=10
        )

    def compare(args, data=b"{}", expected=0, locale="C"):
        nonlocal cases
        snapshots = []
        for directory in (legacy, native):
            path.write_bytes(data)
            result = launch(directory, args, locale)
            assert result.returncode == expected, result
            snapshots.append((result.stdout, result.stderr, path.read_bytes()))
        assert snapshots[0] == snapshots[1], (args, locale, data, snapshots)
        cases += 1
        return snapshots[1][-1]

    for flag in ("-h", "--help", "--he", "-v", "--version"):
        compare([flag])
    for args in ([], ["a", "b"], ["--bad"], ["-x"], ["--keep-xlfd=1"], ["--", "-name"], [root]):
        compare(args, expected=1)
    compare([path], b"(unexpected)", expected=1)

    keys = (
        "IconTitleFont", "ClipTitleFont", "LargeDisplayFont", "MenuTextFont",
        "MenuTitleFont", "WindowTitleFont", "SystemFont", "BoldSystemFont",
    )
    samples = (
        "-abc-helvetica-bold-i-normal--11-100-75-75-p-90-iso8859-1",
        "-adobe-times-medium-r-normal--0-125-75-75-p-90-iso8859-1",
        "-foundry-*-normal-o-normal--*-*-75-75-p-90-iso8859-1",
        "-foundry--regular-o-normal--0-0-75-75-p-90-iso8859-1",
        "-f-fixed-light-o-normal--*-*-*-*-*-*-*-*",
        "-f-family-semibold-i-normal--1234px-*-*-*-*-*-*-*",
        "-f-" + "a" * 70 + "-" + "w" * 45 + "-o-normal--*-*-*-*-*-*-*-*",
        r"-adobe-h\377lvetica-bold-r-normal--11-100-75-75-p-90-iso8859-1",
        "-malformed",
        "DejaVu Sans:bold:pixelsize=12",
        "",
    )
    for locale in ("C", "C.UTF-8", "pt_BR.UTF-8", "pt_BR.iso88591", "invalid.UTF-8"):
        for keep in ([], ["--keep-xlfd"]):
            for font in samples:
                data = f'{{ Note=preserved; systemfont="{font}"; OtherFont="{font}"; }}'.encode()
                compare([*keep, path], data, locale=locale)
            data = ("{" + "".join(
                f'{key}="{samples[n]}";' for n, key in enumerate(keys)
            ) + " Raw=<01020304>; }").encode()
            result = compare([path, *keep], data, locale=locale)
            assert compare([*keep, "--", path], result, locale=locale)

    sample = f'{{SystemFont="{samples[0]}";}}'.encode()
    assert compare(["--keep", path.name], sample) == sample
    external = home / "outside.style"
    external.write_bytes(sample)
    for directory in (legacy, native):
        assert launch(directory, [external]).returncode == 0
        assert external.read_bytes() == sample

    # Refuse to corrupt malformed dictionaries or modify a file through a link.
    for data in (b"{ broken", b"{} junk", b"{ SystemFont=(bad); }", b"{ Bad=<abc>; }"):
        path.write_bytes(data)
        assert launch(native, [path]).returncode == 1 and path.read_bytes() == data
    link = root / "link"
    link.symlink_to(external)
    assert launch(native, [link]).returncode == 1
    assert external.read_bytes() == sample
    path.write_bytes(sample)
    path.chmod(0o600)
    assert launch(native, [path]).returncode == 0
    assert path.stat().st_mode & 0o777 == 0o600
    assert b"helvetica:bold:italic:pixelsize=11" in path.read_bytes()
    print(f"convertfonts: {cases} comparisons and safety checks passed")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    with tempfile.TemporaryDirectory() as directory:
        verify(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), Path(directory))
