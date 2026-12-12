#!/usr/bin/env python3
"""Compare C and Rust icon set utilities against isolated personal directories."""

from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ATTRIBUTES = Path("user/Defaults/WMWindowAttributes")
DEFAULT = Path(__file__).resolve().parents[1] / "WindowMaker/IconSets/Default.iconset"


def invoke(bindir, home, program, *args):
    env = dict(os.environ, HOME=str(home), WMAKER_USER_ROOT="user", LC_ALL="C")
    return subprocess.run(
        [program, *args], executable=bindir / program, cwd=home, env=env,
        capture_output=True, timeout=10,
    )


def snapshot(home):
    return {p.relative_to(home): p.read_bytes() for p in home.rglob("*") if p.is_file()}


def verify(legacy, native, directory):
    old, new = (directory / name for name in ("original", "migrated"))
    for home in (old, new):
        (home / ATTRIBUTES.parent).mkdir(parents=True)
    cases = 0

    def compare(program, *args):
        nonlocal cases
        a = invoke(legacy, old, program, *args)
        b = invoke(native, new, program, *args)
        assert (a.returncode, a.stdout, a.stderr) == (b.returncode, b.stdout, b.stderr), (a, b)
        before, after = snapshot(old), snapshot(new)
        assert before == after, (program, args, before, after)
        cases += 1
        return b

    for tool in ("geticonset", "seticons"):
        for args in ((), ("-v",), ("--help",), ("--bad",), ("-x",), ("theme",), ("a", "b")):
            compare(tool, *args)
    for home in (old, new):
        (home / ATTRIBUTES).write_text("{}")
    compare("geticonset")
    compare("seticons", "missing")
    for home in (old, new):
        (home / ATTRIBUTES).write_text("""{
            App = { Icon = old.xpm; SharedAppIcon = Yes; Settings = { Keep = 1; Key = 2; }; };
            Other = { icon = lowercase; Title = "A title"; };
            Regular = { Inspector = Yes; };
            Raw = scalar;
            "*" = { Icon = "default icon"; };
        }""")
        (home / "theme").write_text("""{
            App = { Icon = "café.tiff"; Settings = { Key = 3; Extra = <deff>; }; };
            Other = { Icon = (one, two); };
            Raw = { Icon = ignored; };
            New = { Icon = new.xpm; };
            Bogus = scalar;
        }""")
        (home / "-file").write_bytes(DEFAULT.read_bytes())
    result = compare("geticonset")
    assert b"old.xpm" in result.stdout and b"lowercase" not in result.stdout
    # WINGs only creates outputs under WMAKER_USER_ROOT.
    for args in (("bare",), ("./outside",), ("user/deep/output",), ("--", "user/-out"), ("a", "b")):
        compare("geticonset", *args)
    assert (new / "user/deep/output").read_bytes() == result.stdout
    assert compare("seticons", "theme").returncode == 0
    merged = (new / ATTRIBUTES).read_bytes()
    for token in (b"Keep = 1", b"Key = 3", b"Extra = <deff>", b"SharedAppIcon = Yes", b"Raw = scalar"):
        assert token in merged, token
    compare("geticonset", "user/deep/output")
    compare("seticons", "--", "-file")
    compare("geticonset")
    compare("seticons", "user/deep/output")
    compare("geticonset")

    # Preserve a damaged input or domain, and avoid clobbering symlink targets.
    path = new / ATTRIBUTES
    saved = path.read_bytes()
    for malformed in (b"{ damaged", b"(list)", b"{ bad = <efa>; }"):
        (new / "bad").write_bytes(malformed)
        assert invoke(native, new, "seticons", "bad").returncode == 1
        assert path.read_bytes() == saved
        path.write_bytes(malformed)
        assert invoke(native, new, "seticons", "theme").returncode == 1
        assert path.read_bytes() == malformed
        path.write_bytes(saved)
    (new / "user/link").symlink_to(path)
    assert invoke(native, new, "geticonset", "user/link").returncode == 1
    assert path.read_bytes() == saved and (new / "user/link").is_symlink()

    def apply(n):
        name = f"icons{n}"
        (new / name).write_text(f"{{ App = {{ Settings = {{ Field{n} = {n}; }}; }}; }}")
        result = invoke(native, new, "seticons", name)
        assert result.returncode == 0, result

    with ThreadPoolExecutor(max_workers=8) as pool:
        list(pool.map(apply, range(24)))
    merged = path.read_bytes()
    assert b"Keep = 1;" in merged
    for n in range(24):
        assert f"Field{n} = {n};".encode() in merged, n
    assert not list(path.parent.glob(".wdwrite-*"))
    print(f"{cases} C/Rust CLI comparisons passed, 24 concurrent icon merges preserved")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(f"Usage: {sys.argv[0]} ORIGINAL_BINDIR RUST_BINDIR")
    with tempfile.TemporaryDirectory(prefix="wmaker-iconset-") as root:
        verify(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), Path(root))
