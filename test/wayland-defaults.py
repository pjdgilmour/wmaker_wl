#!/usr/bin/env python3
"""Compare personal-domain tools in two binary directories without using real defaults."""

from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def invoke(bindir, home, program, *args):
    env = dict(os.environ, HOME=str(home), WMAKER_USER_ROOT=str(home / "user"), LC_ALL="C")
    return subprocess.run(
        [program, *args], executable=bindir / program, env=env, capture_output=True, timeout=10
    )


def verify(legacy, native, directory):
    originals, migrated = (directory / name for name in ("original", "migrated"))
    for home in (originals, migrated):
        (home / "user/Defaults").mkdir(parents=True)
    cases = 0

    def compare(program, *args):
        nonlocal cases
        old = invoke(legacy, originals, program, *args)
        new = invoke(native, migrated, program, *args)
        assert (old.returncode, old.stdout) == (new.returncode, new.stdout), (old, new)
        # C's additional parser warnings embed internal WINGs call sites.
        if not old.stderr.startswith(b"WINGs("):
            assert old.stderr == new.stderr, (old, new)
        cases += 1
        return new

    for tool in ("wdread", "wdwrite"):
        for args in ((), ("--help",), ("-v",), ("--bad",), ("-x",), ("--", "only")):
            compare(tool, *args)
    compare("wdread", "NoSuchDomain", "Key")
    for value in (
        "Yes", "64", '""', '"Olá, café"', '"a\\nb\\t\\\"c"', r'"\377"', "/usr/bin",
        "(solid, black)", '(solid, "#aa33bb")', "<ABCDEF0102>", "(<00>, ())",
        "{ Blue=1; Red=2; Green=3; }", '({ Name = "Main"; }, { Name = "Tools"; })',
        "(" + ", ".join(f"Entry{n}" for n in range(18)) + ")",
    ):
        assert compare("wdwrite", "Example", "Foo", value).returncode == 0
        domain = Path("user/Defaults/Example")
        assert (originals / domain).read_bytes() == (migrated / domain).read_bytes(), value
        assert compare("wdread", "Example", "Foo").returncode == 0
        assert compare("wdread", "Example", "foo").returncode == 2
    for value in ("", "#123", "hello world", "(no", "(a,)", "<abc>", "<zz>", "{a=2}", "-1"):
        assert compare("wdwrite", "Example", "Foo", value).returncode == 1
    compare("wdwrite", "Example", "foo", "other")
    compare("wdread", "Example", "Foo")
    compare("wdread", "Example", "foo")
    compare("wdwrite", "--", "Example", "-key", '"-4"')
    compare("wdread", "--", "Example", "-key")

    # Insertion at the head of a hash bucket and rehashing both affect file order.
    for key in ["Foo", "Bar", "foo", "bar", *(f"Field{n}" for n in range(46)), "Field0"]:
        compare("wdwrite", "Order", key, "Enabled")
        path = Path("user/Defaults/Order")
        assert (originals / path).read_bytes() == (migrated / path).read_bytes(), key

    # Rust refuses to discard a malformed or non-dictionary personal file.
    path = migrated / "user/Defaults/Existing"
    for data in (b"{ damaged", b"(list)", b"{ bad = <efa>; }"):
        path.write_bytes(data)
        result = invoke(native, migrated, "wdwrite", "Existing", "Key", "new")
        assert result.returncode == 1 and path.read_bytes() == data, result
    path.write_bytes(b'{ MixedCase = ("abc", <1234>); }')
    path.chmod(0o600)

    def save(n):
        result = invoke(native, migrated, "wdwrite", "Existing", f"Key{n}", str(n))
        assert result.returncode == 0, result

    with ThreadPoolExecutor(max_workers=8) as pool:
        list(pool.map(save, range(24)))
    for n in range(24):
        result = invoke(legacy, migrated, "wdread", "Existing", f"Key{n}")
        assert result.stdout == f"{n}\n".encode(), result
    assert invoke(legacy, migrated, "wdread", "Existing", "MixedCase").stdout == b"(abc, <1234>)\n"
    assert path.stat().st_mode & 0o777 == 0o600
    assert not list(path.parent.glob(".wdwrite-*"))
    print(f"{cases} C/Rust CLI comparisons passed, 24 concurrent updates preserved")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(f"Usage: {sys.argv[0]} ORIGINAL_BINDIR RUST_BINDIR")
    with tempfile.TemporaryDirectory(prefix="wmaker-defaults-") as root:
        verify(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), Path(root))
