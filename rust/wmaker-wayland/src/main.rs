mod corners;
mod desktop;
mod frame;
mod groups;
mod handlers;
mod marks;
mod menu_command;
mod raise;
mod rootmenu;
pub use wmaker_wayland::plist;
mod restore;
mod shell;

#[cfg(feature = "drm")]
mod drm;
mod grabs;
mod input;
mod outputs;
mod preferences;
mod software;
mod stacking;
mod state;
#[cfg(feature = "nested")]
mod winit;

use smithay::reexports::{
    calloop::EventLoop,
    wayland_server::{Display, DisplayHandle},
};
pub use state::WindowMaker;

pub struct CalloopData {
    state: WindowMaker,
    display_handle: DisplayHandle,
    failure: Option<String>,
    targets: Vec<software::OutputTarget>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1).peekable();
    let modes = args
        .peek()
        .and_then(|a| a.to_str())
        .and_then(|s| s.strip_prefix("--headless="))
        .map(str::to_owned);
    let backend = match args.peek().and_then(|a| a.to_str()) {
        Some("--weston") => "weston",
        Some("--tty") if !cfg!(feature = "drm") => "weston",
        Some("--tty" | "--drm") => "drm",
        Some("--headless") => "headless",
        _ if modes.is_some() => "headless",
        _ => "winit",
    };
    if backend != "winit" {
        args.next();
    }
    if backend == "weston" && !cfg!(feature = "nested") {
        return Err("Weston requires the nested feature".into());
    }
    if backend == "weston" {
        use std::os::unix::process::CommandExt;
        let error = std::process::Command::new("weston")
            .args(["--backend=drm", "--shell=kiosk", "--no-config", "--"])
            .arg(std::env::current_exe()?)
            .args(args)
            .exec();
        return Err(error.into());
    }
    let mut restore = matches!(backend, "drm");
    let mut auto_launch = restore;
    while let Some(arg) = args.peek().and_then(|s| s.to_str()) {
        match arg {
            "--restore" => restore = true,
            "--dont-restore" => restore = false,
            "--autolaunch" => auto_launch = true,
            "--no-autolaunch" => auto_launch = false,
            _ => break,
        }
        args.next();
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
            let tty = if cfg!(feature = "drm") {
                "direct DRM"
            } else {
                "Weston"
            };
            println!("Usage: wmaker-wayland [--tty | --drm | --weston | --headless[=WIDTHxHEIGHT,...]] [--restore | --dont-restore] [--autolaunch | --no-autolaunch] [--classic | -- PROGRAM [ARG ...]]");
            println!(
                "TTY backend: {tty}. Nested window support: {}.",
                cfg!(feature = "nested")
            );
            println!("Headless runs a 1280x720 virtual output without a host compositor.");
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

    let stopping = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    for signal in [
        signal_hook::consts::SIGINT,
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGHUP,
    ] {
        signal_hook::flag::register(signal, stopping.clone())?;
    }
    let display: Display<WindowMaker> = Display::new()?;
    let display_handle = display.handle();
    let state = WindowMaker::new(&mut event_loop, display, classic)?;

    let mut data = CalloopData {
        state,
        display_handle,
        failure: None,
        targets: Vec::new(),
    };

    match backend {
        "headless" => software::init(
            &mut event_loop,
            &mut data,
            software::virtual_outputs(modes.as_deref().unwrap_or("1280x720"))?,
        )?,
        #[cfg(feature = "drm")]
        "drm" => drm::init(&mut event_loop, &mut data)?,
        #[cfg(not(feature = "drm"))]
        "drm" => return Err("rebuild wmaker-wayland with --features drm".into()),
        #[cfg(feature = "nested")]
        _ => winit::init_winit(&mut event_loop, &mut data)?,
        #[cfg(not(feature = "nested"))]
        _ => return Err("this build requires an explicit --drm or --headless".into()),
    }

    if !classic {
        data.state.load_root_menu();
        preferences::watch(&mut event_loop)?;
        data.state.resume_session(restore, auto_launch);
    }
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
        if stopping.load(std::sync::atomic::Ordering::Relaxed) {
            data.state.loop_signal.stop();
        }
        let _ = data.display_handle.flush_clients();
        data.state.shell.reap();
        data.state.poll_menu();
        data.state.hot_corner_tick();
        data.state.raise_tick();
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
    if let Some(error) = data.failure.take().or(classic_error) {
        return Err(error.into());
    }
    if !classic
        && data.state.preferences.save_on_exit
        && !data.state.saved.cleared
        && !data.state.saved.read_error
        && (backend != "headless" || restore)
    {
        data.state.save_session()?;
    }
    // Finish the native utility windows after saving their geometry. Give them
    // a short opportunity to release their buffers before closing the socket.
    if !classic {
        let clients: Vec<_> = data
            .state
            .space
            .elements()
            .chain(data.state.inactive.iter().flat_map(|s| s.elements()))
            .filter(|w| {
                matches!(
                    desktop::app_id(w).as_str(),
                    "wmiv-wayland" | "org.windowmaker.WPrefs"
                )
            })
            .filter_map(|w| w.toplevel().cloned())
            .collect();
        for client in &clients {
            client.send_close();
        }
        if !clients.is_empty() {
            use smithay::reexports::wayland_server::Resource;
            let _ = data.display_handle.flush_clients();
            let until = std::time::Instant::now() + std::time::Duration::from_millis(150);
            while clients.iter().any(|c| c.wl_surface().is_alive())
                && std::time::Instant::now() < until
            {
                if event_loop
                    .dispatch(std::time::Duration::from_millis(10), &mut data)
                    .is_err()
                {
                    break;
                }
            }
            data.state.shell.reap();
        }
    }
    Ok(())
}
