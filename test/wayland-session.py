#!/usr/bin/env python3
"""Restart an isolated virtual compositor, checking its persisted layout."""
import os
from pathlib import Path
import subprocess as sp
import sys
import tempfile
import time


def run(bindir, root):
    env = dict(HOME=str(root), PATH=os.environ["PATH"], LANG="C",
               XDG_RUNTIME_DIR=str(root), XDG_DATA_HOME=str(root),
               XDG_DATA_DIRS=str(root), WAYLAND_DEBUG="server")
    config = root / "GNUstep/Defaults"
    config.mkdir(parents=True)
    (config / "WindowMaker").write_text("{SaveSessionOnExit=YES;}")
    (config / "WMState").write_text(
        '{ Workspace=Classic; Workspaces=({Name=Main;},{Name=Test;});'
        ' Dock={Applications=({Name=Prefs; AutoLaunch=YES; Command='
        f'"{bindir / "wprefs-wayland"}";}});}};}}')
    classic = (config / "WMState").read_bytes()
    session = config / "WMStateWayland"
    (root / "applications").mkdir()
    sample = root / "private-photo.ppm"
    sample.write_bytes(b"P6\n2 1\n255\n\xff\x00\x00\x00\xff\x00")
    (root / "applications/view.desktop").write_text(
        "[Desktop Entry]\nType=Application\nName=Viewer\nCategories=Graphics;\n"
        f'Exec="{bindir / "wmiv-wayland"}" "{sample}"\n')
    session.write_text(
        '{ Workspace=Test; Applications=('
        '{ Name=org.windowmaker.WPrefs; Workspace=Main; Geometry="540x396+46+53";'
        ' Launcher="dock:0:Prefs"; Shaded=YES; },'
        '{ Name="wmiv-wayland"; Workspace=Test; Geometry="480x300+100+50";'
        ' Launcher="xdg:view.desktop"; Miniaturized=YES; },'
        '{ Name=Unknown; Workspace=Test; Geometry="48x30+0+0";'
        ' Launcher="unregistered"; Command="ignored"; }); }')

    def start(options, clients):
        log = root / "trace"
        with log.open("wb") as trace:
            process = sp.Popen([bindir / "wmaker-wayland", "--headless", *options],
                               env=env, stderr=trace, stdout=sp.DEVNULL)
        try:
            for _ in range(120):
                data = log.read_bytes()
                assert process.poll() is None, data[-500:]
                if data.count(b".attach") >= clients:
                    break
                time.sleep(.05)
            else:
                raise RuntimeError([line for line in data.splitlines() if b"[rs]" not in line or b"app_id" in line][:20])
            time.sleep(.65)
            data = log.read_bytes()
            assert data.count(b".set_app_id") == clients, data[-1200:]
        finally:
            if process.poll() is None:
                process.terminate()
            assert process.wait(timeout=5) == 0
        assert (config / "WMState").read_bytes() == classic

    original = session.read_bytes()
    assert b"view" in sp.check_output([bindir / "wmmenugen-wayland"], env=env).lower()
    assert b"xdg:view.desktop" in sp.check_output([bindir / "wdread", "WMStateWayland", "Applications"], env=env)
    start(["--dont-restore", "--no-autolaunch"], 0)
    assert session.read_bytes() == original
    start(["--autolaunch"], 1)
    assert session.read_bytes() == original
    for _ in range(2):
        start(["--restore", "--autolaunch"], 2)
        saved = session.read_text()
        assert saved.count("Launcher =") == 2, saved
        for expected in ("Test", "Main", "540x396+46+53", "480x300+100+50",
                         "Shaded = Yes", "Miniaturized = Yes", "xdg:view.desktop"):
            assert expected in saved, (expected, saved)
        for private in ("private-photo", "Command =", "unregistered", str(root)):
            assert private not in saved
    session.write_text("{ incomplete")
    start(["--restore", "--no-autolaunch"], 0)
    assert session.read_text() == "{ incomplete"
    print("Dock, XDG, session restart, workspace, geometry and privacy checks passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="wmaker-session-") as directory:
        run(Path(sys.argv[1]).resolve(), Path(directory))
