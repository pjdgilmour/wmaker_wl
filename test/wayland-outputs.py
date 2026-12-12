#!/usr/bin/env python3
"""Check output globals, frame callbacks and xdg-shell fullscreen routing."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def client():
    import gi
    gi.require_version("Gtk", "3.0")
    gi.require_version("Gdk", "3.0")
    from gi.repository import GLib
    GLib.set_prgname("wm-output-test")
    from gi.repository import Gdk, Gtk

    display = Gdk.Display.get_default()
    monitors = [display.get_monitor(i) for i in range(display.get_n_monitors())]
    bounds = [m.get_geometry() for m in monitors]
    layout = [(r.x, r.y, r.width, r.height) for r in bounds]
    assert sorted(layout) == [(0, 0, 960, 640), (960, 0, 800, 600)], layout
    primary, secondary = sorted(range(2), key=lambda i: bounds[i].x)
    windows = [Gtk.Window(title=f"Monitor {i}") for i in range(2)]
    ticks = [0, 0]
    stages = []

    def request(window, index):
        window.fullscreen_on_monitor(window.get_screen(), index)

    def draw(window, clock, index):
        ticks[index] += 1
        window.queue_draw()
        if index or min(ticks) < 3:
            return True
        surface = window.get_window()
        pos = display.get_monitor_at_window(surface).get_geometry().x
        size = tuple(window.get_size())
        full = surface.get_state() & Gdk.WindowState.FULLSCREEN
        maximized = surface.get_state() & Gdk.WindowState.MAXIMIZED
        if not stages and pos == 960 and not maximized:
            stages.append((pos, size))
            window.maximize()
        elif len(stages) == 1 and maximized and pos == 960 and size == (798,565):
            stages.append((pos, size))
            window.unmaximize()
        elif len(stages) == 2 and not maximized and (pos, size) == stages[0]:
            stages.append((pos, size))
            request(window, secondary)
        elif len(stages) == 3 and full and pos == 960 and size == (800, 600):
            stages.append((pos, size))
            request(window, primary)
        elif len(stages) == 4 and full and pos == 0 and size == (960, 640):
            stages.append((pos, size))
            window.unfullscreen()
        elif len(stages) == 5 and not full and (pos, size) == stages[0]:
            stages.append((pos, size))
            Gtk.main_quit()
        return True

    for i, window in enumerate(windows):
        window.set_default_size(240, 160)
        window.add_tick_callback(draw, i)
        window.show_all()
    GLib.timeout_add_seconds(6, Gtk.main_quit)
    Gtk.main()
    assert len(stages) == 6, (stages, ticks, windows[0].get_size())
    print(f"outputs {layout}, ticks {ticks}, transitions {stages}")


def run(binary):
    with tempfile.TemporaryDirectory(prefix="wmaker-outputs-") as runtime:
        env = dict(os.environ, XDG_RUNTIME_DIR=runtime, HOME=runtime, GDK_BACKEND="wayland",
                   LIBGL_ALWAYS_SOFTWARE="1", WMAKER_USER_ROOT=runtime + "/GNUstep", XDG_DATA_HOME=runtime)
        for key in ("DISPLAY", "WAYLAND_SOCKET", "WAYLAND_DISPLAY"):
            env.pop(key, None)
        defaults = Path(env["WMAKER_USER_ROOT"]) / "Defaults"
        defaults.mkdir(parents=True)
        (defaults / "WMStateWayland").write_text(
            '{ Applications=({Name="wm-output-test"; Workspace=1; Geometry="240x160+1060+70";}); }')
        compositor = subprocess.Popen([binary, "--headless=960x640,800x600", "--restore"], env=env)
        try:
            for _ in range(120):
                sockets = [p for p in Path(runtime).glob("wayland-*") if p.is_socket()]
                if sockets:
                    break
                assert compositor.poll() is None, "compositor exited early"
                time.sleep(0.05)
            assert len(sockets) == 1
            env["WAYLAND_DISPLAY"] = sockets[0].name
            subprocess.run([sys.executable, __file__, "--client"], env=env, check=True, timeout=15)
        finally:
            compositor.terminate()
            assert compositor.wait(timeout=5) == 0


if __name__ == "__main__":
    if sys.argv[1] == "--client":
        client()
    else:
        run(sys.argv[1])
