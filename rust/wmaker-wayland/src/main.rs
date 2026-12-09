mod desktop;
mod frame;
mod handlers;

mod grabs;
mod input;
mod preferences;
mod state;
mod winit;

use smithay::reexports::{
    calloop::EventLoop,
    wayland_server::{Display, DisplayHandle},
};
pub use state::WindowMaker;

pub struct CalloopData {
    state: WindowMaker,
    display_handle: DisplayHandle,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1).peekable();
    if args.peek().is_some_and(|a| a == "--tty") {
        use std::os::unix::process::CommandExt;
        args.next();
        let error = std::process::Command::new("weston")
            .args(["--backend=drm", "--shell=kiosk", "--no-config", "--"])
            .arg(std::env::current_exe()?)
            .args(args)
            .exec();
        return Err(error.into());
    }
    let classic = args.peek().is_some_and(|a| a == "--classic");
    if classic {
        args.next();
        if args.peek().is_some() {
            return Err("--classic starts the installed wmaker on Xwayland".into());
        }
    }
    match args.peek().and_then(|s| s.to_str()) {
        Some("--help" | "-h") => {
            println!("Usage: wmaker-wayland [--tty] [--classic | -- PROGRAM [ARG ...]]");
            return Ok(());
        }
        Some("--") => {
            args.next();
        }
        Some(_) => return Err("expected -- before the client command".into()),
        None => {}
    }
    if let Ok(env_filter) = tracing_subscriber::EnvFilter::try_from_default_env() {
        tracing_subscriber::fmt().with_env_filter(env_filter).init();
    } else {
        tracing_subscriber::fmt().init();
    }

    let mut event_loop: EventLoop<CalloopData> = EventLoop::try_new()?;

    let display: Display<WindowMaker> = Display::new()?;
    let display_handle = display.handle();
    let state = WindowMaker::new(&mut event_loop, display, classic)?;

    let mut data = CalloopData {
        state,
        display_handle,
    };

    crate::winit::init_winit(&mut event_loop, &mut data)?;

    println!(
        "WAYLAND_DISPLAY={}",
        data.state.socket_name.to_string_lossy()
    );
    let command = if classic {
        let mut command = std::process::Command::new("xwayland-run");
        let installed = std::env::current_exe()?.with_file_name("wmaker");
        if installed.is_file() {
            let mut paths = vec![installed.parent().unwrap().to_path_buf()];
            paths.extend(std::env::split_paths(
                &std::env::var_os("PATH").unwrap_or_default(),
            ));
            command.env("PATH", std::env::join_paths(paths)?);
        }
        command.args(["-nolisten", "tcp", "--", "wmaker"]);
        Some(command)
    } else {
        args.next().map(|program| {
            let mut cmd = std::process::Command::new(program);
            cmd.args(args);
            cmd
        })
    };
    let mut child = command
        .map(|mut cmd| {
            cmd.env("WAYLAND_DISPLAY", &data.state.socket_name)
                .env_remove("DISPLAY")
                .env_remove("WAYLAND_SOCKET")
                .spawn()
                .map_err(|err| {
                    std::io::Error::new(
                        err.kind(),
                        format!("could not start {:?}: {err}", cmd.get_program()),
                    )
                })
        })
        .transpose()?;
    let mut classic_error = None;
    event_loop.run(None, &mut data, |data| {
        let _ = data.display_handle.flush_clients();
        if let Some(Ok(Some(status))) = child.as_mut().map(|p| p.try_wait()) {
            child = None;
            if classic {
                if !status.success() {
                    classic_error = Some(format!("Xwayland session exited with {status}"));
                }
                data.state.loop_signal.stop();
            }
        }
    })?;
    if let Some(error) = classic_error {
        return Err(error.into());
    }
    Ok(())
}
