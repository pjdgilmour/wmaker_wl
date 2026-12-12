#!/usr/bin/env python3
"""Smoke test the installed Rust desktop with no DISPLAY, GPU or host compositor."""
from contextlib import ExitStack
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except sp.TimeoutExpired:
            process.kill()
            process.wait()
            raise


def wait_for(process, path, condition, position=0):
    for _ in range(120):
        if process.poll() is not None:
            raise RuntimeError(f"{process.args} exited with {process.returncode}")
        data = path.read_bytes()[position:]
        if condition(data):
            return data
        time.sleep(.05)
    raise RuntimeError(f"timeout waiting for {process.args}, last messages {data[-600:]!r}")


def run(bindir):
    with tempfile.TemporaryDirectory() as tmp, ExitStack() as scope:
        root = Path(tmp)
        env = dict(HOME=tmp, XDG_RUNTIME_DIR=tmp, XDG_DATA_DIRS=tmp,
                   XDG_DATA_HOME=tmp, PATH=os.environ["PATH"], LANG="C")
        apps = root / "applications"
        apps.mkdir()
        (apps / "viewer.desktop").write_text(
            "[Desktop Entry]\nType=Application\nName=Image test\nCategories=Graphics;\n"
            f'Exec="{bindir / "wmiv-wayland"}" %f\n'
        )
        sample = root / "sample.ppm"
        sample.write_bytes(b"P6\n2 1\n255\n\xff\x00\x00\x00\xff\x00")

        def cli(name, *args):
            return sp.check_output([bindir / name, *args], env=env, timeout=5).strip()

        assert b"Image test" in cli("wmmenugen-wayland")
        cli("wdwrite", "WindowMaker", "IconSize", "56")
        cli("wmsetbg-wayland", "--fillscale", sample)
        cli("wmsetbg-wayland", "-w", "2", "-p", "(hgradient,red,blue)")
        assert cli("wdread", "WindowMaker", "IconSize") == b"56"
        assert b"hgradient" in cli("wdread", "WindowMaker", "WorkspaceSpecificBack")
        output = root / "socket"
        trace = root / "trace"
        with output.open("wb") as stdout, trace.open("wb") as stderr:
            wm = sp.Popen([bindir / "wmaker-wayland", "--headless"],
                          env=dict(env, WAYLAND_DEBUG="server"), stdout=stdout, stderr=stderr)
        scope.callback(stop, wm)
        log = wait_for(wm, output, lambda data: b"WAYLAND_DISPLAY=" in data and data.endswith(b"\n"))
        env["WAYLAND_DISPLAY"] = log.split(b"WAYLAND_DISPLAY=")[1].splitlines()[0].decode()
        assert (root / env["WAYLAND_DISPLAY"]).is_socket()
        for name, options, app_id in [
            ("wprefs-wayland", [], b"org.windowmaker.WPrefs"),
            ("wmiv-wayland", [sample], b"wmiv-wayland"),
        ]:
            start = trace.stat().st_size
            client = sp.Popen([bindir / name, *options], env=env)
            scope.callback(stop, client)
            # Verify a mapped buffer, not just a live client or an empty surface.
            def mapped(data):
                return (app_id in data and b"ack_configure" in data and
                        b".attach" in data and b".commit" in data.split(b".attach")[-1])

            wait_for(client, trace, mapped, start)
            print(f"{name} configured and attached a surface")
        cli("wdwrite", "WindowMaker", "IconSize", "48")
        time.sleep(.8)
        assert wm.poll() is None
        scope.close()
        assert wm.returncode == 0


if __name__ == "__main__":
    run(Path(sys.argv[1]).resolve())
