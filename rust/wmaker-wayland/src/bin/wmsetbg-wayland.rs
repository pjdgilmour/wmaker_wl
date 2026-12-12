//! Persist native wallpaper settings in the same GNUstep domain as wmsetbg.
use std::process::ExitCode;
use wmaker_wayland::{
    background::prepare,
    defaults::update,
    plist::{domain, parse_exact, Value},
};

const HELP: &str = "Usage: wmsetbg-wayland [OPTIONS] IMAGE
       wmsetbg-wayland [OPTIONS] --solid COLOR
       wmsetbg-wayland [OPTIONS] --parse TEXTURE
       wmsetbg-wayland --workspace N --clear

Write Window Maker wallpaper preferences. Changes persist across sessions.
  -s, --scale           Stretch to the full output (default)
  -t, --tile            Repeat the image
  -e, --center          Center at original size
  -a, --maxscale        Fit the whole image inside the output
  -f, --fillscale       Fill the output with a centered crop
  -b, --back-color C    Color behind the image (default gray20)
  -S, --smooth          Enable smooth image scaling
  -p, --parse TEXTURE   Read a Window Maker texture, e.g. '(vgradient,red,blue)'
  -w, --workspace N     Override workspace N (1–100)
      --clear           Restore the workspace's inherited background
  -u, --update-wmaker   Update WindowMaker (default)
  -D, --update-domain D Update another defaults domain
  -v, --version         Print version
  -h, --help            Print help";

fn workspace_value(current: &Value, index: usize, texture: Value) -> Result<Value, String> {
    let mut entries = match current {
        Value::Array(v) => v.clone(),
        Value::Empty => Vec::new(),
        _ => return Err("WorkspaceSpecificBack must be an array".into()),
    };
    if entries.len() <= index {
        entries.resize_with(index + 1, || Value::Array(Vec::new()));
    }
    entries[index] = texture;
    Ok(Value::Array(entries))
}

fn run(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let mut name = String::from("WindowMaker");
    let mut style = "spixmap";
    let mut back = String::from("gray20");
    let mut workspace = None;
    let mut smooth = false;
    let mut clear = false;
    let mut texture = None;
    let mut file = None;
    let mut positional = false;
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("missing value for {arg}"))
        };
        if positional || !arg.starts_with('-') {
            if file.replace(arg).is_some() {
                return Err("expected only one image".into());
            }
            continue;
        }
        match arg.as_str() {
            "--" => positional = true,
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            "-v" | "--version" => {
                println!("wmsetbg-wayland {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "-s" | "--scale" => style = "spixmap",
            "-t" | "--tile" => style = "tpixmap",
            "-a" | "--maxscale" | "--fit" => style = "mpixmap",
            "-e" | "--center" => style = "cpixmap",
            "-f" | "--fillscale" | "--fill" => style = "fpixmap",
            "-b" | "--back-color" => back = value()?,
            "-D" | "--update-domain" => name = value()?,
            "-u" | "--update-wmaker" => name = "WindowMaker".into(),
            "-S" | "--smooth" => smooth = true,
            "-w" | "--workspace" => {
                let n = value()?
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=100).contains(n))
                    .ok_or("workspace must be between 1 and 100")?;
                workspace = Some(n - 1);
            }
            "--clear" => clear = true,
            "--solid" | "--parse" | "-p" => {
                if texture.is_some() {
                    return Err("expected only one texture".into());
                }
                let raw = value()?;
                texture = Some(if arg == "--solid" {
                    Value::Array(vec![Value::String("solid".into()), Value::String(raw)])
                } else {
                    parse_exact(raw.as_bytes()).ok_or("invalid texture property list")?
                });
            }
            _ => return Err(format!("unknown option {arg}")),
        }
    }
    if clear && workspace.is_none() {
        return Err("--clear requires --workspace N".into());
    }
    wmaker_wayland::defaults::domain_path(&name).map_err(|e| e.to_string())?;
    let wm = domain(&name);
    let value = match (clear, texture, file) {
        (true, None, None) => Value::Array(vec![]),
        (false, Some(t), None) => prepare(t, &wm)?,
        (false, None, Some(path)) => prepare(
            Value::Array(vec![
                Value::String(style.into()),
                Value::String(path),
                Value::String(back),
            ]),
            &wm,
        )?,
        _ => return Err("specify one image, --solid, --parse or --clear".into()),
    };
    let mut changes = vec![if let Some(index) = workspace {
        (
            "WorkspaceSpecificBack".to_owned(),
            workspace_value(wm.get("WorkspaceSpecificBack"), index, value)?,
        )
    } else {
        ("WorkspaceBack".to_owned(), value)
    }];
    if smooth {
        changes.push((
            "SmoothWorkspaceBack".to_owned(),
            Value::String("YES".into()),
        ));
    }
    update(&name, &changes).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    match run(std::env::args().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("wmsetbg-wayland: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wmaker_wayland::defaults::description;

    #[test]
    fn updating_a_workspace_preserves_neighbours_and_fills_holes() {
        let old = parse_exact(b"((solid,red),(),(solid,green))").unwrap();
        let value = parse_exact(b"(solid,blue)").unwrap();
        let result = workspace_value(&old, 1, value.clone()).unwrap();
        assert_eq!(
            description(&result),
            "((solid, red), (solid, blue), (solid, green))"
        );
        let result = workspace_value(&old, 4, value).unwrap();
        assert_eq!(
            description(&result),
            "((solid, red), (), (solid, green), (), (solid, blue))"
        );
    }

    #[test]
    fn rejects_bad_workspace_and_malformed_texture() {
        for args in [
            vec!["-w", "0", "--clear"],
            vec!["-w", "101", "--clear"],
            vec!["--clear"],
            vec!["-p", "(solid)"],
            vec!["--solid", "bad-color"],
        ] {
            assert!(run(args.into_iter().map(str::to_owned)).is_err());
        }
    }
}
