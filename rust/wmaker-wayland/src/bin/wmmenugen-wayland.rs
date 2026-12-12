//! Print the Wayland compositor's applications menu as a WINGs property list.
#[path = "../wmconfig.rs"]
mod wmconfig;

use std::{env, path::PathBuf, process::ExitCode};
use wmaker_wayland::{catalog, defaults::description};

const HELP: &str = "Usage: wmmenugen-wayland [OPTIONS] [FILE | DIRECTORY]...
Read application descriptors and print a Window Maker menu. Without arguments,
scan applications under XDG_DATA_HOME and XDG_DATA_DIRS.
  --compat          As first argument, emit classic SHEXEC for trusted files
  -parser=xdg       Read Desktop Entry files (default)
  -parser=wmconfig  Read legacy wmconfig descriptors (files or directories)
  --locale LOCALE   Override the locale for application names
  --terminal CMD    Terminal emulator for Terminal=true entries
  --version         Print version
  -h, --help        Print help";

fn run(mut args: impl Iterator<Item = String>) -> Result<(), (u8, String)> {
    let mut xdg = Vec::<PathBuf>::new();
    let mut legacy = Vec::<PathBuf>::new();
    let mut use_legacy = false;
    let mut locale = None;
    let mut terminal = None;
    while let Some(arg) = args.next() {
        let paths = if use_legacy { &mut legacy } else { &mut xdg };
        let mut value = || {
            args.next()
                .ok_or_else(|| (2, format!("missing value for {arg}")))
        };
        match arg.as_str() {
            "-h" | "-help" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            "--version" => {
                println!("wmmenugen-wayland {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--" => {
                paths.extend(args.map(PathBuf::from));
                break;
            }
            "-parser=xdg" | "-parser:xdg" | "--parser=xdg" => use_legacy = false,
            "-parser=wmconfig" | "-parser:wmconfig" | "--parser=wmconfig" => use_legacy = true,
            "-parser" | "--parser" => {
                use_legacy = match value()?.as_str() {
                    "xdg" => false,
                    "wmconfig" => true,
                    other => return Err((2, format!("unknown parser {other}"))),
                };
            }
            "--locale" => locale = Some(value()?),
            "--terminal" => {
                terminal = Some(
                    shlex::split(&value()?)
                        .filter(|args| args.first().is_some_and(|s| !s.is_empty()))
                        .ok_or_else(|| (2, "invalid terminal command".into()))?,
                );
            }
            _ if arg.starts_with('-') => return Err((2, format!("unknown option {arg}"))),
            _ => paths.push(arg.into()),
        }
    }
    let locale = locale.as_deref();
    let terminal = terminal.as_deref();
    let menu = if legacy.is_empty() && !use_legacy {
        catalog::generate(&xdg, locale, terminal)
    } else {
        let catalog = (!xdg.is_empty())
            .then(|| catalog::generate(&xdg, locale, terminal))
            .transpose();
        catalog.and_then(|menu| wmconfig::generate(&legacy, menu, locale, terminal))
    }
    .map_err(|e| (1, e.to_string()))?;
    if menu.array().len() < 2 {
        return Err((1, "no applications found".into()));
    }
    println!("{}", description(&menu));
    Ok(())
}

fn main() -> ExitCode {
    let mut args = env::args();
    let program = args.next().unwrap_or_else(|| "wmmenugen-wayland".into());
    let mut args = args.peekable();
    let (label, result) = if args.next_if(|arg| arg == "--compat").is_some() {
        (program.as_str(), wmconfig::compat::run(&program, args))
    } else {
        ("wmmenugen-wayland", run(args))
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, message)) => {
            eprintln!("{label}: {message}");
            ExitCode::from(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_errors_are_distinct_from_bad_input_files() {
        for bad in [
            vec!["-parser"],
            vec!["-parser", "bad"],
            vec!["--terminal", "'"],
        ] {
            assert_eq!(run(bad.into_iter().map(String::from)).unwrap_err().0, 2);
        }
        for form in [
            "-parser=xdg",
            "-parser:xdg",
            "-parser=wmconfig",
            "-parser:wmconfig",
        ] {
            let args = [form, "/dev/null/not-a-desktop-file"];
            assert_eq!(run(args.into_iter().map(String::from)).unwrap_err().0, 1);
        }
    }
}
