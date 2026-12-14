#!/usr/bin/env python3
"""Drive the nested compositor with XTest inside a private headless Weston."""
import ctypes as ct
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time


def wait_for(condition):
    for _ in range(120):
        if condition():
            return
        time.sleep(.05)
    raise AssertionError(f"timeout waiting for {condition}")


def inner(bindir, root):
    x11 = ct.CDLL("libX11.so.6")
    xtest = ct.CDLL("libXtst.so.6")
    x11.XOpenDisplay.restype = ct.c_void_p
    display = ct.c_void_p(x11.XOpenDisplay(None))
    assert display.value

    def keys(*names):
        for name in names:
            code = x11.XKeysymToKeycode(display, x11.XStringToKeysym(name.encode()))
            assert code, name
            for down in (1, 0):
                xtest.XTestFakeKeyEvent(display, code, down, 0)
                x11.XSync(display, 0)
                time.sleep(.04)

    defaults = root / "GNUstep/Defaults"
    defaults.mkdir(parents=True)
    (defaults / "WindowMaker").write_text(
        '{RootMenuKey=F12; MarkSetKey=F7; MarkJumpKey=F8; WindowMenuKey=F9;'
        ' WindowShortcut1Key=F10; SelectKey=F6; AutoFocus=Yes; MaximizeKey=F1;'
        ' WindowListKey=None; ClipRaiseLowerKey=F11;}')
    (defaults / "WMRootMenu").write_text(
        '("Main", (Once,OPEN_PLMENU,"|sh $HOME/generator once"),'
        ' (Repeat,OPEN_MENU,"||sh $HOME/generator repeat"),'
        ' (Slow,OPEN_MENU,"||sh $HOME/generator slow"),'
        ' (Files,OPEN_MENU,"-noext $HOME/folder WITH sh $HOME/read-file"),'
        ' (Input,SHORTCUT,F2,SHEXEC,"echo %W %a(Name,Enter text) > $HOME/answer"),'
        ' (Primary,SHORTCUT,F3,SHEXEC,"echo %s > $HOME/selection"),'
        ' (Save,SHORTCUT,F5,SAVE_SESSION), (Appearance,OPEN_MENU,"appearance.menu"),'
        ' (Workspaces,WORKSPACE_MENU))')
    (root / "generator").write_text(
        'echo x >> "$HOME/$1"\n'
        'case "$1" in\n'
        ' once) echo \'(Tools,(Run,SHORTCUT,F4,SHEXEC,"echo x >> $HOME/ran"))\';;\n'
        ' repeat) printf "Tools MENU\\nRun SHEXEC echo y >> \\$HOME/ran\\nTools END\\n";;\n'
        ' slow) sleep 30;;\nesac\n')
    (root / "folder").mkdir()
    (root / "folder" / "sample %file.file").write_text("test")
    (root / "read-file").write_text('cat "$1" > "$HOME/chosen"\n')
    env = dict(os.environ)
    env.pop("WAYLAND_DISPLAY", None)
    with sp.Popen([bindir / "wmaker-wayland"], env=env, stdout=sp.PIPE, text=True) as wm:
        try:
            socket = next(line.strip() for line in wm.stdout if line.startswith("WAYLAND_DISPLAY="))
            assert socket.startswith("WAYLAND_DISPLAY="), socket
            time.sleep(.7)
            # The private X server has no window manager to give winit focus.
            root_win, parent = ct.c_ulong(), ct.c_ulong()
            children = ct.POINTER(ct.c_ulong)()
            count = ct.c_uint()
            assert x11.XQueryTree(display, x11.XDefaultRootWindow(display),
                                  ct.byref(root_win), ct.byref(parent),
                                  ct.byref(children), ct.byref(count))
            for n in range(count.value):
                title = ct.c_char_p()
                if x11.XFetchName(display, children[n], ct.byref(title)) and title.value:
                    if b"Window Maker" in title.value:
                        nested = children[n]
                        x11.XSetInputFocus(display, nested, 2, 0)
                        x11.XSync(display, 0)
            x11.XFree(children)
            def clip_pixels():
                x11.XGetImage.restype = ct.c_void_p
                image = ct.c_void_p(x11.XGetImage(display, nested, 2, 30, 56, 28,
                                                  ct.c_ulong(-1), 2))
                assert image.value
                try:
                    return [x11.XGetPixel(image, x, y)
                            for x in range(0, 56, 3) for y in range(0, 28, 3)]
                finally:
                    x11.XDestroyImage(image)

            xtest.XTestFakeMotionEvent(display, 0, 320, 220, 0)
            x11.XSync(display, 0)
            time.sleep(.1)
            assert not (root / "once").exists()
            for i in range(4):
                keys("F12", "Down")
                if i >= 2:
                    keys("Down")
                keys("Right")
                time.sleep(.25)
                keys("Down", "Return")
                wait_for(lambda: (root / "ran").exists() and
                         len((root / "ran").read_text().splitlines()) == i + 1)
            assert (root / "once").read_text() == "x\n"
            assert (root / "repeat").read_text() == "x\nx\n"
            keys("F4")
            wait_for(lambda: (root / "ran").read_text() == "x\nx\ny\ny\nx\n")
            keys("F12", "Down", "Down", "Down", "Right")
            wait_for(lambda: (root / "slow").exists())
            keys("Escape", "F4")
            wait_for(lambda: (root / "ran").read_text().endswith("y\nx\nx\n"))
            print("Cached and refreshed menus, dynamic shortcuts and cancellation passed")
            keys("F12", "Down", "Down", "Down", "Down", "Right")
            time.sleep(.25)
            keys("Down", "Return")
            wait_for(lambda: (root / "chosen").exists())
            assert (root / "chosen").read_text() == "test"
            keys("F2", "a", "b", "c", "Return")
            wait_for(lambda: (root / "answer").exists())
            assert (root / "answer").read_text() == "0x1 abc\n"
            client_env = dict(env, WAYLAND_DISPLAY=socket.split("=", 1)[1],
                              GDK_BACKEND="wayland", LANG="C.UTF-8")
            client_env.pop("DISPLAY", None)
            owner = Path(__file__).with_name("wayland-selection.py")
            with sp.Popen([sys.executable, owner, "--owner"], env=client_env, stdout=sp.PIPE) as writer:
                try:
                    assert writer.stdout.readline() == b"ready\n"
                    keys("F3")
                    wait_for(lambda: (root / "selection").exists())
                    assert (root / "selection").read_text() == "Seleção primária\n"
                    print("Directory WITH, workspace number, prompt and PRIMARY passed")
                    keys("F1")
                    time.sleep(.5)
                    covered = clip_pixels()
                    keys("F11")
                    wait_for(lambda: clip_pixels() != covered)
                    keys("F11")
                    wait_for(lambda: clip_pixels() == covered)
                    print("Clip raised above and lowered behind maximized client")
                finally:
                    writer.terminate()
            with sp.Popen([bindir / "wprefs-wayland"], env=client_env) as app:
                try:
                    time.sleep(.9)
                    keys("F7", "a", "F6", "F9")
                    # Options is above Launch and Close. The three flags precede slot 1.
                    keys("Up", "Up", "Up", "Right", "Down", "Down", "Down", "Down", "Return")
                    keys("F10", "F8", "a", "F5")
                    session = defaults / "WMStateWayland"
                    wait_for(session.is_file)
                    data = session.read_text()
                    assert "MarkKey = a;" in data and "ShortcutMask = 1;" in data, data
                    assert app.poll() is None and wm.poll() is None
                    print("Window menu assignment, mark and session save passed")
                    keys("F12", "Up", "Up", "Right")
                    time.sleep(.25)
                    keys("Down", "Down", "Right")
                    time.sleep(.25)
                    keys("Down", "Return")
                    wait_for(lambda: "#e8e8e7" in (defaults / "WindowMaker").read_text())
                    print("Installed Appearance menu applied Adwaita via setstyle")
                finally:
                    app.terminate()
        finally:
            wm.terminate()


def run(bindir, root):
    env = dict(HOME=str(root), XDG_RUNTIME_DIR=str(root), PATH=os.environ["PATH"],
               LANG="C", RUST_LOG="error", LIBGL_ALWAYS_SOFTWARE="1")
    with sp.Popen(["weston", "-B", "headless", "--shell=kiosk", "--no-config",
                   "--renderer=pixman", "--width=1600", "--height=1000",
                   "-S", "wmhost"], env=env) as host:
        try:
            wait_for(lambda: (root / "wmhost").is_socket())
            env["WAYLAND_DISPLAY"] = "wmhost"
            runner = bindir / "xwayland-run"
            sp.run([runner if runner.is_file() else "xwayland-run", "-nolisten", "tcp", "-geometry", "1500x900",
                    "--", sys.executable, __file__, bindir, "--inner"],
                   env=env, check=True, timeout=45)
        finally:
            host.terminate()


if __name__ == "__main__":
    binaries = Path(sys.argv[1]).resolve()
    if "--inner" in sys.argv:
        inner(binaries, Path.home())
    else:
        with tempfile.TemporaryDirectory() as tmp:
            run(binaries, Path(tmp))
