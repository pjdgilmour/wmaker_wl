//! Read and merge Window Maker icon sets without opening a display.
#[path = "tool_options.rs"]
mod tool_options;

use std::{
    io,
    path::{Component, Path},
    process::ExitCode,
};
use wmaker_wayland::{
    defaults,
    plist::{user_root, Dictionary, Value},
};

const ATTRIBUTES: &str = "WMWindowAttributes";

#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Tool {
    Export,
    Import,
}

impl Tool {
    fn usage(self, program: &str, help: bool) -> ExitCode {
        let (file, description) = match self {
            Self::Export => (
                "[file]",
                "Retrieves program icon configuration and output to FILE or to stdout",
            ),
            Self::Import => (
                "file",
                "Reads icon configuration from FILE and updates Window Maker.",
            ),
        };
        println!("Usage: {program} [-h] [-v] {file}");
        if !help {
            return ExitCode::FAILURE;
        }
        println!("{description}\n");
        println!("  -h, --help     display this help and exit");
        println!("  -v, --version  output version information and exit");
        ExitCode::SUCCESS
    }
}

fn extract(windows: &Dictionary) -> Value {
    let mut icons = Dictionary::default();
    for (name, value) in windows.ordered() {
        let Value::Dict(attrs) = value else { continue };
        if let Some(icon) = attrs.get("Icon") {
            let mut entry = Dictionary::default();
            entry.insert("Icon".into(), icon.clone());
            icons.insert(name.to_owned(), Value::Dict(entry));
        }
    }
    Value::Dict(icons)
}

fn merge(target: &mut Dictionary, source: &Dictionary) {
    for (name, value) in source.ordered() {
        if let (Some(Value::Dict(old)), Value::Dict(new)) = (target.get_mut(name), value) {
            merge(old, new);
        } else {
            target.insert(name.to_owned(), value.clone());
        }
    }
}

fn apply(windows: &mut Dictionary, icons: &Dictionary) {
    for (name, value) in icons.ordered() {
        let Value::Dict(attrs) = value else { continue };
        match windows.get_mut(name) {
            Some(Value::Dict(existing)) => merge(existing, attrs),
            None => windows.insert(name.to_owned(), value.clone()),
            Some(_) => {}
        }
    }
}

fn export(windows: &Dictionary, output: Option<&Path>) -> io::Result<()> {
    let icons = extract(windows);
    if let Some(path) = output {
        // WINGs wmkdirhier refuses paths outside the personal root. The C
        // geticonset reports success without writing anything in that case.
        let Some(root) = user_root() else {
            return Ok(());
        };
        let Ok(relative) = path.strip_prefix(root) else {
            return Ok(());
        };
        if relative.components().any(|c| c == Component::ParentDir) {
            return Ok(());
        }
        defaults::write_file(path, icons)
    } else {
        println!("{}", defaults::description(&icons));
        Ok(())
    }
}

pub fn run(tool: Tool) -> ExitCode {
    tool_options::run(
        |program, help| tool.usage(program, help),
        |program, args| {
            if tool == Tool::Import && args.len() != 1 {
                return tool.usage(program, false);
            }
            let Ok(Value::Dict(windows)) = defaults::read(ATTRIBUTES) else {
                let path = defaults::domain_path(ATTRIBUTES).unwrap_or_else(|_| ATTRIBUTES.into());
                println!(
                    "{program}: could not load WindowMaker configuration file \"{}\".",
                    path.display()
                );
                return ExitCode::FAILURE;
            };
            let result = match tool {
                Tool::Export => {
                    let output = match args.as_slice() {
                        [file] => Some(Path::new(file)),
                        _ => None,
                    };
                    export(&windows, output)
                }
                Tool::Import => {
                    let path = Path::new(&args[0]);
                    let Ok(Value::Dict(icons)) = defaults::read_file(path) else {
                        println!(
                            "{program}: could not load icon set file \"{}\".",
                            path.display()
                        );
                        return ExitCode::FAILURE;
                    };
                    defaults::edit_existing(ATTRIBUTES, |current| apply(current, &icons))
                }
            };
            if let Err(error) = result {
                eprintln!("{program}: {error}");
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        },
    )
}
