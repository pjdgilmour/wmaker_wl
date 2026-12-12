#!/usr/bin/env python3
"""Exercise PRIMARY and CLIPBOARD transfers across two focused GTK clients."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def client(owner):
    import gi
    gi.require_version("Gdk", "3.0")
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gdk, Gtk, GLib

    window = Gtk.Window(title="Writer" if owner else "Reader")
    selections = (Gtk.Clipboard.get(Gdk.SELECTION_PRIMARY),
                  Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD))
    expected = ("Seleção primária", "Cópia independente")
    done = False

    def transfer():
        nonlocal done
        if not window.is_active():
            return True
        if owner:
            for clipboard, text in zip(selections, expected):
                clipboard.set_text(text, -1)
            Gdk.Display.get_default().sync()
            print("ready", flush=True)
        else:
            result = tuple(clipboard.wait_for_text() for clipboard in selections)
            if result != expected:
                return True
            done = True
            Gtk.main_quit()
        return False

    window.show_all()
    GLib.timeout_add(60, transfer)
    GLib.timeout_add_seconds(8, Gtk.main_quit)
    Gtk.main()
    assert owner or done, "selection transfer failed"


def run(binary):
    with tempfile.TemporaryDirectory(prefix="wmaker-selection-") as runtime:
        env = dict(HOME=runtime, XDG_RUNTIME_DIR=runtime, PATH=os.environ["PATH"],
                   GDK_BACKEND="wayland", LANG="C.UTF-8")
        compositor = subprocess.Popen([binary, "--headless"], env=env)
        try:
            for _ in range(100):
                sockets = [p for p in Path(runtime).glob("wayland-*") if p.is_socket()]
                if sockets:
                    break
                time.sleep(.05)
            assert len(sockets) == 1
            env["WAYLAND_DISPLAY"] = sockets[0].name
            command = [sys.executable, __file__]
            source = subprocess.Popen([*command, "--owner"], stdout=subprocess.PIPE, env=env)
            try:
                assert source.stdout.readline() == b"ready\n"
                subprocess.run([*command, "--reader"], check=True, env=env, timeout=12)
            finally:
                source.terminate()
                source.wait(timeout=5)
        finally:
            compositor.terminate()
            assert compositor.wait(timeout=5) == 0
    print("Primary selection and clipboard transferred independently")


if __name__ == "__main__":
    if sys.argv[1] in ("--owner", "--reader"):
        client(sys.argv[1] == "--owner")
    else:
        run(sys.argv[1])
