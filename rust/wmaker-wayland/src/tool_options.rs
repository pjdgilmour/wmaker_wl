//! Shared -h, -v and -- handling for Window Maker utilities.
use std::{env, ffi::OsString, process::ExitCode};

pub fn run(
    usage: impl Fn(&str, bool) -> ExitCode,
    command: impl FnOnce(&str, Vec<OsString>) -> ExitCode,
) -> ExitCode {
    let mut args = env::args_os();
    let program = args
        .next()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut positional = Vec::new();
    let mut options = true;
    for arg in args {
        if !options || !arg.as_encoded_bytes().starts_with(b"-") || arg == "-" {
            positional.push(arg);
            continue;
        }
        if arg == "--" {
            options = false;
            continue;
        }
        let arg = arg.to_string_lossy();
        let option = if let Some(long) = arg.strip_prefix("--") {
            if "help".starts_with(long) {
                'h'
            } else if "version".starts_with(long) {
                'v'
            } else {
                eprintln!("{program}: unrecognized option '{arg}'");
                return usage(&program, false);
            }
        } else {
            arg.chars().nth(1).unwrap()
        };
        match option {
            'h' => return usage(&program, true),
            'v' => {
                let version = option_env!("WMAKER_VERSION").unwrap_or("0.96.0");
                println!("{program} (Window Maker {version})");
                return ExitCode::SUCCESS;
            }
            _ => {
                eprintln!("{program}: invalid option -- '{option}'");
                return usage(&program, false);
            }
        }
    }
    command(&program, positional)
}
