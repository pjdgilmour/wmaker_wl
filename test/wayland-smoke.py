#!/usr/bin/env python3
"""Run two GTK Wayland surfaces against wmaker-wayland directly or under a private Weston."""
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time


def gtk_client(dock_width):
    import gi
    gi.require_version("Gtk", "3.0")
    gi.require_version("Gdk", "3.0")
    from gi.repository import Gdk, GLib, Gtk

    # A subsequent tick requires the compositor to return frame callbacks.
    windows = [Gtk.Window(title=name) for name in ("First window", "Second window")]
    frames = dict.fromkeys(windows, 0)

    sizes = []

    def tick(window, clock):
        frames[window] += 1
        window.queue_draw()
        if window == windows[0]:
            state = window.get_window().get_state()
            maximized = bool(state & Gdk.WindowState.MAXIMIZED)
            fullscreen = bool(state & Gdk.WindowState.FULLSCREEN)
            if not sizes and min(frames.values()) >= 3:
                sizes.append(window.get_size())
                window.maximize()
            elif len(sizes) == 1 and maximized and window.get_size()[0] > sizes[0][0]:
                sizes.append(window.get_size())
                window.unmaximize()
            elif len(sizes) == 2 and not maximized and window.get_size() == sizes[0]:
                sizes.append(window.get_size())
                window.fullscreen()
            elif len(sizes) == 3 and fullscreen and window.get_size()[0] > sizes[1][0]:
                sizes.append(window.get_size())
                window.unfullscreen()
            elif len(sizes) == 4 and not fullscreen and window.get_size() == sizes[0]:
                sizes.append(window.get_size())
                Gtk.main_quit()
        return True

    for window in windows:
        window.set_default_size(240, 160)
        window.add(Gtk.Label(label=window.get_title()))
        window.add_tick_callback(tick)
        window.show_all()
    GLib.timeout_add_seconds(10, Gtk.main_quit)
    Gtk.main()
    if min(frames.values()) < 3:
        raise RuntimeError(f"missing Wayland frame callbacks: {list(frames.values())}")
    assert len(sizes) == 5, f"maximize, fullscreen and restore sizes: {sizes}"
    monitor = Gdk.Display.get_default().get_monitor_at_window(windows[0].get_window())
    output = monitor.get_geometry()
    assert sizes[1] == (output.width - dock_width - 2, output.height - 35), (
        f"maximized client {sizes[1]} did not reserve the native frame on {output.width}x{output.height}"
    )
    assert sizes[3] == (output.width, output.height), f"fullscreen client {sizes[3]} on {output}"
    print(f"{Gdk.Display.get_default().get_name()}: {list(frames.values())} frame ticks, sizes {sizes}", flush=True)


def x11_client(wmaker):
    # Both processes inherit the dedicated DISPLAY and cookie from xwayland-run.
    manager = subprocess.Popen([wmaker, "--static", "--dont-restore", "--no-autolaunch"])
    try:
        terminal = subprocess.Popen(["xterm", "-title", "wmaker-x11-smoke", "-e", "sleep", "20"])
        try:
            for _ in range(100):
                listing = subprocess.check_output(["xprop", "-root", "_NET_CLIENT_LIST"], text=True)
                ids = listing.partition("#")[2].strip().split(", ")
                for xid in filter(None, ids):
                    name = subprocess.check_output(["xprop", "-id", xid, "WM_NAME"], text=True)
                    if "wmaker-x11-smoke" in name:
                        print(f"Window Maker manages {xid} on {os.environ['DISPLAY']}", flush=True)
                        return
                if manager.poll() is not None or terminal.poll() is not None:
                    break
                time.sleep(0.05)
            raise RuntimeError("Window Maker did not manage the X11 client")
        finally:
            terminal.terminate()
            terminal.wait(timeout=5)
    finally:
        manager.terminate()
        manager.wait(timeout=5)


def run(binary, wmaker=None, *, direct=False):
    with tempfile.TemporaryDirectory(prefix="wmaker-wayland-test-") as runtime:
        env = dict(os.environ, XDG_RUNTIME_DIR=runtime, GDK_BACKEND="wayland",
                   LIBGL_ALWAYS_SOFTWARE="1", HOME=runtime)
        if wmaker:
            env["PATH"] = os.pathsep.join((str(Path(wmaker).resolve().parent), env["PATH"]))
        for key in ("DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "SESSION_MANAGER", "GNUSTEP_USER_ROOT", "WMAKER_USER_ROOT"):
            env.pop(key, None)
        weston = None if direct else subprocess.Popen(["weston", "-B", "headless", "--renderer=pixman",
                                   "--no-config", "--shell=kiosk", "-S", "host"], env=env)
        try:
            if weston is not None:
                for _ in range(100):
                    if (Path(runtime) / "host").is_socket():
                        break
                    if weston.poll() is not None:
                        raise RuntimeError("headless Weston exited")
                    time.sleep(0.05)
                else:
                    raise RuntimeError("timed out waiting for Weston")
            # Verify both the stock defaults and a personal GNUstep domain.
            for dock_width in (64, 48):
                if direct:
                    env.pop("WAYLAND_DISPLAY", None)
                else:
                    env["WAYLAND_DISPLAY"] = "host"
                if dock_width == 48:
                    root = Path(runtime) / "user"
                    defaults = root / "Defaults"
                    defaults.mkdir(parents=True)
                    (defaults / "WindowMaker").write_text("{ IconSize = 48; IconPosition = trv; }")
                    (defaults / "WMState").write_text('{ Dock = { Position = "0,0"; }; }')
                    env["WMAKER_USER_ROOT"] = str(root)
                with (Path(runtime) / "socket.log").open("w+") as log:
                    compositor = subprocess.Popen([binary, "--headless"] if direct else [binary], env=env, stdout=log)
                    try:
                        for _ in range(200):
                            lines = Path(log.name).read_text().splitlines()
                            names = [s.partition("=")[2] for s in lines if s.startswith("WAYLAND_DISPLAY=")]
                            if names:
                                break
                            if compositor.poll() is not None:
                                raise RuntimeError("wmaker-wayland exited at startup")
                            time.sleep(0.05)
                        else:
                            raise RuntimeError("timed out waiting for wmaker-wayland")
                        assert names[0] != "host"
                        env["WAYLAND_DISPLAY"] = names[0]
                        subprocess.run([sys.executable, __file__, "--client", str(dock_width)], env=env, check=True, timeout=20)
                        if wmaker and dock_width == 64:
                            subprocess.run(["xwayland-run", "-geometry", "800x600", "-nolisten", "tcp",
                                            "--", sys.executable, __file__, "--x11", wmaker],
                                           env=env, check=True, timeout=30)
                        if compositor.poll() is not None:
                            raise RuntimeError("wmaker-wayland exited during the test")
                    finally:
                        if compositor.poll() is None:
                            compositor.send_signal(signal.SIGTERM)
                        code = compositor.wait(timeout=5)
                        if code != 0 and sys.exc_info()[0] is None:
                            raise RuntimeError(f"wmaker-wayland did not shut down cleanly ({code})")
        finally:
            if weston is not None:
                weston.terminate()
                weston.wait(timeout=5)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--client"]:
        gtk_client(int(sys.argv[2]))
    elif sys.argv[1:2] == ["--x11"]:
        x11_client(sys.argv[2])
    elif sys.argv[1:2] == ["--headless"]:
        run(*sys.argv[2:], direct=True)
    else:
        run(*sys.argv[1:])
