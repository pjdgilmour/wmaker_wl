#!/usr/bin/env python3
"""Rescale two virtual outputs under a live fractional-scale GTK4 surface."""
from contextlib import ExitStack
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time


def client(bindir):
    import gi
    gi.require_version("Gtk", "4.0")
    gi.require_version("Gdk", "4.0")
    from gi.repository import Gdk, GLib, Gtk

    display = Gdk.Display.get_default()
    monitors = display.get_monitors()
    loop = GLib.MainLoop()
    window = Gtk.Window(title="Scale test")
    window.set_default_size(240, 160)
    window.present()

    def layout(outputs=monitors):
        boxes = [m.get_geometry() for m in outputs]
        return sorted((b.x, b.y, b.width, b.height) for b in boxes)

    def expected(percent):
        def logical(px):
            return (px * 100 + percent // 2) // percent
        return [(0, 0, logical(1200), logical(900)),
                (logical(1200), 0, logical(960), logical(720))]

    changes = iter([150, 200, 100, 125])
    target = 125
    completed = []
    window.fullscreen_on_monitor(max(monitors, key=lambda m: m.get_geometry().x))

    def check():
        nonlocal target
        size = window.get_width(), window.get_height()
        if size != expected(target)[1][2:]:
            return True
        boxes = layout()
        # GTK 4.16.7 may cache the previous integer factor in GdkMonitor
        # when logical size becomes equal to physical size. Check a fresh
        # binding as well as the original live fullscreen surface.
        if target == 100 and boxes == expected(200):
            probe = Gdk.Display.open(os.environ["WAYLAND_DISPLAY"])
            boxes = layout(probe.get_monitors())
            probe.close()
            print("GdkMonitor retained the 200% layout. Rechecked on a fresh connection.")
        if boxes != expected(target):
            return True
        print(f"{target}% {boxes} fullscreen {size}", flush=True)
        completed.append(target)
        target = next(changes, None)
        if target is None:
            loop.quit()
            return False
        sp.run([bindir / "wdwrite", "WindowMaker", "WaylandScale", str(target)],
               check=True, timeout=5)
        return True

    GLib.timeout_add(100, check)
    GLib.timeout_add_seconds(12, loop.quit)
    loop.run()
    assert completed == [125, 150, 200, 100, 125], (
        completed, layout(), window.get_width(), window.get_height())
    window.destroy()


def stop(process):
    if process.poll() is None:
        process.terminate()
        process.wait(timeout=5)


def run(bindir):
    with tempfile.TemporaryDirectory() as tmp, ExitStack() as scope:
        root = Path(tmp)
        env = dict(HOME=tmp, XDG_RUNTIME_DIR=tmp, PATH=os.environ["PATH"],
                   RUST_LOG="warn", GDK_BACKEND="wayland", GSK_RENDERER="cairo", LANG="C.UTF-8",
                   GTK_A11Y="none")
        sp.run([bindir / "wdwrite", "WindowMaker", "WaylandScale", "125"],
               env=env, check=True)
        log = root / "protocol"
        trace = scope.enter_context(log.open("wb"))
        wm = sp.Popen([bindir / "wmaker-wayland", "--headless=1200x900,960x720"],
                      env=dict(env, WAYLAND_DEBUG="server"), stderr=trace)
        scope.callback(stop, wm)
        for _ in range(100):
            sockets = [p for p in root.glob("wayland-*") if p.is_socket()]
            if sockets:
                break
            time.sleep(.05)
        assert len(sockets) == 1
        env["WAYLAND_DISPLAY"] = sockets[0].name
        prefs = sp.Popen([bindir / "wprefs-wayland"], env=env)
        scope.callback(stop, prefs)
        result = sp.run([sys.executable, __file__, "--client", bindir], env=env, timeout=20)
        data = log.read_text(errors="replace")
        if result.returncode:
            print("\n".join(s for s in data.splitlines() if any(k in s for k in ("logical_size","preferred_scale", ".scale(", ".mode("))))
            raise RuntimeError("live output test failed")
        assert prefs.poll() is None and wm.poll() is None
        for factor in (120, 150, 180, 240):
            assert f".preferred_scale({factor})" in data, factor
        for size in [(960,720),(768,576),(800,600),(640,480),(600,450),(480,360),(1200,900)]:
            assert f".logical_size{size}" in data, size
        for scale in (1, 2):
            assert f".set_buffer_scale, ({scale})" in data, scale
        assert b"125" == sp.check_output([bindir / "wdread", "WindowMaker", "WaylandScale"],
                                         env=env).strip()
        scope.close()
        assert wm.returncode == 0


if __name__ == "__main__":
    binary_dir = Path(sys.argv[-1]).resolve()
    if sys.argv[1] == "--client":
        client(binary_dir)
    else:
        run(binary_dir)
