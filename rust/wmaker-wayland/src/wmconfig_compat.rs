//! Explicit classic wmmenugen output for trusted descriptors. SHEXEC strings
//! are data for another Window Maker process. Neither parser executes them.
use super::{in_path, Menu, Output};
use std::{collections::HashMap, env, fs, path::Path};
use wmaker_wayland::{catalog, defaults::description, plist::Value};

fn terminal() -> String {
    env::var("WMMENU_TERMINAL").unwrap_or_else(|_| {
        [
            "x-terminal-emulator",
            "aterm",
            "eterm",
            "gnome-terminal",
            "konsole",
            "kterm",
            "mlterm",
            "rxvt",
            "mrxvt",
            "pterm",
            "xterm",
            "dtterm",
        ]
        .into_iter()
        .find(|s| in_path(s))
        .unwrap_or("(null)")
        .into()
    })
}

pub(super) fn command(text: &str, terminal: bool, emulator: &str) -> String {
    if terminal {
        format!("{emulator} -e \"{text}\"")
    } else {
        text.into()
    }
}

// Classic XDG menus strip file codes, discard double quotes, and prefer
// TryExec verbatim. Keep this out of the compositor's argv-based catalog.
fn exec(text: &str) -> Option<String> {
    let mut escaped = text.chars();
    let mut decoded = String::new();
    while let Some(c) = escaped.next() {
        decoded.push(if c == '\\' {
            match escaped.next()? {
                's' => ' ',
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                '\\' => '\\',
                _ => continue,
            }
        } else {
            c
        });
    }
    let mut chars = decoded.chars();
    let mut out = String::new();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' if quoted => match chars.next()? {
                c @ ('"' | '\u{60}' | '$' | '\\') => out.push(c),
                _ => return None,
            },
            '%' if !quoted => match chars.next()? {
                '%' => out.push('%'),
                ch if "fFuUdDnNickvm".contains(ch) => (),
                _ => return None,
            },
            _ => out.push(c),
        }
    }
    (!quoted).then(|| out.trim_end().into())
}

fn xdg(menu: &mut Menu, text: &str, names: &[String], emulator: &str) {
    let fields: HashMap<_, _> = text
        .lines()
        .map(str::trim_start)
        .skip_while(|s| *s != "[Desktop Entry]")
        .skip(1)
        .take_while(|s| !s.starts_with('['))
        .filter_map(|s| s.split_once('='))
        .map(|(key, value)| (key.trim_end(), value.trim_start()))
        .collect();
    let get = |key: &str| fields.get(key).copied();
    if get("Type").is_some_and(|s| s != "Application")
        || get("Hidden") == Some("true")
        || get("NoDisplay") == Some("true")
    {
        return;
    }
    let Some(raw) = get("TryExec").or_else(|| get("Exec")) else {
        return;
    };
    let Some(cmd) = get("TryExec").map(str::to_owned).or_else(|| exec(raw)) else {
        return;
    };
    let name = names
        .iter()
        .find_map(|key| get(key))
        .unwrap_or_else(|| raw.split(' ').next().unwrap_or_default());
    let group = catalog::category(get("Categories").unwrap_or_default(), false);
    let value = Value::Array(vec![
        Value::String(name.into()),
        Value::String("SHEXEC".into()),
        Value::String(command(&cmd, get("Terminal") == Some("true"), emulator)),
    ]);
    menu.groups
        .entry(group.into())
        .or_default()
        .items
        .push((name.into(), value));
}

pub fn run(program: &str, mut args: impl Iterator<Item = String>) -> Result<(), (u8, String)> {
    let mut parser = None;
    let mut menu = Menu::default();
    let emulator = terminal();
    let locale = env::var("LC_MESSAGES")
        .or_else(|_| env::var("LANG"))
        .unwrap_or_default();
    let names = catalog::name_keys(&locale);
    while let Some(arg) = args.next() {
        let next_parser = match arg.as_str() {
            "-parser" => Some(
                args.next()
                    .ok_or_else(|| (2, "Missing parser name after \"-parser\"".into()))?,
            ),
            "-h" | "-help" | "--help" => {
                println!(
                    "Usage: {program} -parser:<parser> fspec [fspec...]
Dynamically generate a menu in Property List format for Window Maker

  -h, --help\t\tdisplay this help and exit
  -parser=<name>\tspecify the format of the input, see below
  --version\t\toutput version information and exit

fspec: the file to be converted or the directory containing all the menu files

Known parsers:
  xdg\t\tDesktop Entry from FreeDesktop standard
  wmconfig\tfrom the menu generation tool by the same name"
                );
                return Ok(());
            }
            "--version" => {
                let version = option_env!("WMAKER_VERSION").unwrap_or("0.96.0");
                println!("{program} (Window Maker {version})");
                return Ok(());
            }
            _ => arg
                .strip_prefix("-parser=")
                .or_else(|| arg.strip_prefix("-parser:"))
                .map(str::to_owned),
        };
        if let Some(name) = next_parser {
            parser = Some(match name.as_str() {
                "wmconfig" => true,
                "xdg" => false,
                _ => return Err((2, format!("Unknown parser \"{name}\""))),
            });
            continue;
        }
        let wmconfig =
            parser.ok_or_else(|| (2, format!("argument \"{arg}\" with no valid parser")))?;
        let path = Path::new(&arg);
        let meta = fs::metadata(path).map_err(|error| {
            let message = error.to_string();
            let detail = message.split(" (os error ").next().unwrap_or(&message);
            (1, format!("unable to stat \"{arg}\", {detail}"))
        })?;
        if !meta.is_file() && !meta.is_dir() {
            return Err((1, format!("\"{arg}\" is not a file or directory")));
        }
        Menu::read(path, |text| {
            if wmconfig {
                menu.parse(text, Output::Classic(&emulator));
            } else {
                xdg(&mut menu, text, &names, &emulator);
            }
        })
        .map_err(|e| (1, e.to_string()))?;
    }
    if menu.groups.is_empty() && menu.items.is_empty() {
        return Err((1, "parsers failed to create a valid menu".into()));
    }
    let menu = menu.finish("Applications".into());
    // The original stack walker can only close a single remaining submenu.
    let last = menu.array().last().and_then(|m| m.array().last());
    if last.is_some_and(|item| {
        item.array()
            .get(1)
            .is_some_and(|field| !field.array().is_empty())
    }) {
        return Err((3, "unprocessed levels on the stack. fishy.".into()));
    }
    println!("{}", description(&menu));
    Ok(())
}
