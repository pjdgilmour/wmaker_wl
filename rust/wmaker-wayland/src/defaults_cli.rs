//! Command-line interface of Window Maker's wdread and wdwrite.
#[path = "tool_options.rs"]
mod tool_options;
use std::{io::ErrorKind, process::ExitCode};
use wmaker_wayland::{
    defaults,
    plist::{parse_exact, Value},
};

#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Read,
    Write,
}

impl Tool {
    fn usage(self, program: &str, help: bool) -> ExitCode {
        let extra = if self == Self::Write { " <value>" } else { "" };
        println!("Usage: {program} [OPTIONS] <domain> <key>{extra}");
        if !help {
            return ExitCode::FAILURE;
        }
        let padding = match self {
            Self::Read => {
                println!("Read <key> from <domain>'s database\n");
                26
            }
            Self::Write => {
                println!("Write <value> for <key> in <domain>'s database\n");
                20
            }
        };
        println!("{:padding$}display this help message", "  -h, --help");
        println!(
            "{:padding$}output version information and exit",
            "  -v, --version"
        );
        ExitCode::SUCCESS
    }
}

pub fn run(tool: Tool) -> ExitCode {
    tool_options::run(
        |program, help| tool.usage(program, help),
        |program, positional| {
            if positional.len() != 2 + usize::from(tool == Tool::Write) {
                return tool.usage(program, false);
            }
            let (Some(domain), Some(key)) = (positional[0].to_str(), positional[1].to_str()) else {
                eprintln!("{program}: invalid domain or key");
                return ExitCode::FAILURE;
            };
            if tool == Tool::Write {
                let Some(value) = parse_exact(positional[2].as_encoded_bytes()) else {
                    print!(
                        "{program}: syntax error in value \"{}\"",
                        positional[2].to_string_lossy()
                    );
                    return ExitCode::FAILURE;
                };
                if let Err(error) = defaults::write_key(domain, key.to_owned(), value) {
                    eprintln!("{program}: {domain}: {error}");
                    return ExitCode::FAILURE;
                }
            } else {
                let fields = match defaults::read(domain) {
                    Ok(Value::Dict(fields)) => fields,
                    Ok(_) => return ExitCode::from(2),
                    Err(error) => {
                        if error.kind() != ErrorKind::NotFound {
                            eprintln!("{program}: {domain}: {error}");
                        }
                        return ExitCode::FAILURE;
                    }
                };
                let Some(value) = fields.get(key) else {
                    return ExitCode::from(2);
                };
                println!("{}", defaults::description(value));
            }
            ExitCode::SUCCESS
        },
    )
}
