//! Native getstyle/setstyle. Setstyle imports *all* keys from a trusted style
//! into the personal domain. It does not send an X11 reconfigure event.
//! Imports reject malformed text, paths outside the bundle and oversized files.
//! Existing packs are never overwritten. Explicit output files may be outside
//! the personal root, unlike the C writer which silently ignores such paths.
#[path = "fontconv.rs"]
mod fontconv;
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
    process::ExitCode,
};
use wmaker_wayland::{
    defaults,
    plist::{self, Dictionary, Value},
};

const DOMAIN: &str = "WindowMaker";
const MAX_STYLE: u64 = 16 * 1024 * 1024;
const FONTS: &[&str] = &[
    "ClipTitleFont",
    "WindowTitleFont",
    "MenuTitleFont",
    "MenuTextFont",
    "IconTitleFont",
    "LargeDisplayFont",
];
const STYLE: &[&str] = &[
    "HighlightColor",
    "HighlightTextColor",
    "ClipTitleColor",
    "CClipTitleColor",
    "FTitleColor",
    "PTitleColor",
    "UTitleColor",
    "FTitleBack",
    "PTitleBack",
    "UTitleBack",
    "ResizebarBack",
    "MenuTitleColor",
    "MenuTextColor",
    "MenuDisabledColor",
    "MenuTitleBack",
    "MenuTextBack",
    "IconBack",
    "IconTitleColor",
    "IconTitleBack",
    "FrameBorderWidth",
    "FrameBorderColor",
    "FrameFocusedBorderColor",
    "FrameSelectedBorderColor",
    "MenuStyle",
    "WindowTitleExtendSpace",
    "MenuTitleExtendSpace",
    "MenuTextExtendSpace",
];
const CURSORS: &[&str] = &[
    "NormalCursor",
    "ArrowCursor",
    "MoveCursor",
    "ResizeCursor",
    "TopLeftResizeCursor",
    "TopRightResizeCursor",
    "BottomLeftResizeCursor",
    "BottomRightResizeCursor",
    "VerticalResizeCursor",
    "HorizontalResizeCursor",
    "WaitCursor",
    "QuestionCursor",
    "TextCursor",
    "SelectCursor",
];

#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Get,
    Set,
}

impl Tool {
    fn usage(self, program: &str, help: bool) -> ExitCode {
        match self {
            Self::Get => {
                println!("Usage: {program} [-t] [-p] [-h] [-v] [file]");
                if help {
                    println!("Retrieves style/theme configuration and outputs to ~/GNUstep/Library/WindowMaker/Themes/file.themed/style or to stdout

  -h, --help           display this help and exit
  -v, --version        output version information and exit
  -t, --theme-options  output theme related options when producing a style file
  -p, --pack           produce output as a theme pack");
                }
            }
            Self::Set => {
                println!("Usage: {program} [OPTIONS] FILE");
                if help {
                    println!(
                        "Reads style/theme configuration from FILE and updates Window Maker.

  --no-fonts          ignore font related options
  --no-cursors        ignore cursor related options
  --ignore <option>   ignore changes in the specified option
  -h, --help          display this help and exit
  -v, --version       output version information and exit"
                    );
                }
            }
        }
        if help {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }
}

#[derive(Default)]
struct Options {
    theme: bool,
    pack: bool,
    no_fonts: bool,
    no_cursors: bool,
    ignore: Vec<String>,
}

pub fn run(tool: Tool) -> ExitCode {
    let mut args = env::args_os();
    let program = args
        .next()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut options = Options::default();
    let mut files = Vec::new();
    let mut positional = false;
    while let Some(arg) = args.next() {
        if positional || !arg.as_encoded_bytes().starts_with(b"-") || arg == "-" {
            files.push(PathBuf::from(arg));
            continue;
        }
        let arg = arg.to_string_lossy();
        let flags = match arg.as_ref() {
            "--" => {
                positional = true;
                continue;
            }
            "--version" => "v",
            "--help" => "h",
            "--pack" if tool == Tool::Get => "p",
            "--theme-options" if tool == Tool::Get => "t",
            "--no-fonts" if tool == Tool::Set => {
                options.no_fonts = true;
                continue;
            }
            "--no-cursors" if tool == Tool::Set => {
                options.no_cursors = true;
                continue;
            }
            s if tool == Tool::Set && (s == "--ignore" || s.starts_with("--ignore=")) => {
                let key = s
                    .strip_prefix("--ignore=")
                    .map(String::from)
                    .or_else(|| args.next()?.into_string().ok());
                let Some(key) = key else {
                    eprintln!("{program}: option '--ignore' requires an argument");
                    return tool.usage(&program, false);
                };
                if options.ignore.len() >= 128 {
                    println!("Maximum 128 `ignore' arguments");
                    return ExitCode::FAILURE;
                }
                options.ignore.push(key);
                continue;
            }
            s if s.starts_with("--") => {
                eprintln!("{program}: unrecognized option '{arg}'");
                return tool.usage(&program, false);
            }
            s => &s[1..],
        };
        for flag in flags.chars() {
            match flag {
                'h' => return tool.usage(&program, true),
                'v' => {
                    let version = option_env!("WMAKER_VERSION").unwrap_or("0.96.0");
                    println!("{program} (Window Maker {version})");
                    return ExitCode::SUCCESS;
                }
                't' if tool == Tool::Get => options.theme = true,
                'p' if tool == Tool::Get => options.pack = true,
                _ => {
                    eprintln!("{program}: invalid option -- '{flag}'");
                    return tool.usage(&program, false);
                }
            }
        }
    }
    if files.len() > 1 || (tool == Tool::Set && files.is_empty()) {
        return tool.usage(&program, false);
    }
    if options.pack && files.is_empty() {
        println!("{program}: you must supply a name for the theme pack");
        return ExitCode::FAILURE;
    }
    let Ok(personal @ Value::Dict(_)) = defaults::read(DOMAIN) else {
        let path = defaults::domain_path(DOMAIN).unwrap_or_default();
        if tool == Tool::Get {
            println!(
                "{program}: could not load WindowMaker configuration file \"{}\".",
                path.display()
            );
        } else {
            println!("{program}: could not load WindowMaker configuration file.");
        }
        return ExitCode::FAILURE;
    };
    let result = match tool {
        Tool::Get => export(&personal, &options, files.first().map(PathBuf::as_path)),
        Tool::Set => import(&personal, &options, &files[0]),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{program}: {err}");
            ExitCode::FAILURE
        }
    }
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, reason)
}

fn font(key: &str) -> bool {
    FONTS.iter().any(|name| key.eq_ignore_ascii_case(name))
}

fn texture_files(
    texture: &mut Value,
    mut change: impl FnMut(&str) -> io::Result<String>,
) -> io::Result<()> {
    let Value::Array(parts) = texture else {
        return Ok(());
    };
    if parts.len() < 3 {
        return Ok(());
    }
    let count = match parts[0]
        .string()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "bitmap" => 2,
        "tpixmap" | "spixmap" | "mpixmap" | "cpixmap" | "fpixmap" | "tvgradient" | "thgradient"
        | "tdgradient" => 1,
        _ => return Ok(()),
    };
    for item in &mut parts[1..=count] {
        let path = item
            .string()
            .ok_or_else(|| invalid("invalid texture path"))?;
        *item = Value::String(change(path)?);
    }
    Ok(())
}

fn expand(path: &str) -> PathBuf {
    let path = Path::new(path);
    for prefix in ["~", "$HOME", "$(HOME)"] {
        if let (Ok(relative), Some(home)) = (path.strip_prefix(prefix), env::var_os("HOME")) {
            return PathBuf::from(home).join(relative);
        }
    }
    path.into()
}

fn export(personal: &Value, options: &Options, file: Option<&Path>) -> io::Result<()> {
    let full = plist::domain(DOMAIN);
    let get = |key: &str| match personal.get(key) {
        Value::Empty => full.get(key),
        value => value,
    };
    let mut style = Dictionary::default();
    let mut assets = BTreeMap::new();
    let theme_keys = ["WorkspaceBack"]
        .iter()
        .chain(CURSORS)
        .filter(|_| options.theme || options.pack);
    for &key in ["TitleJustify"]
        .iter()
        .chain(FONTS)
        .chain(STYLE)
        .chain(theme_keys)
    {
        let mut value = get(key).clone();
        if matches!(value, Value::Empty) {
            continue;
        }
        if font(key) {
            fontconv::convert_font(&mut value, false, false);
        }
        if options.pack {
            texture_files(&mut value, |src| {
                let source = if src.contains('/') {
                    expand(src)
                } else {
                    get("PixmapPath")
                        .array()
                        .iter()
                        .filter_map(Value::string)
                        .map(|dir| expand(dir).join(src))
                        .find(|path| path.is_file())
                        .unwrap_or_else(|| PathBuf::from(src))
                }
                .canonicalize()
                .map_err(|err| io::Error::new(err.kind(), format!("{src}: {err}")))?;
                let name = Path::new(src)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| invalid("invalid asset name"))?;
                if name == "style"
                    || !source.is_file()
                    || assets.get(name).is_some_and(|other| other != &source)
                {
                    return Err(invalid("conflicting or invalid asset in theme pack"));
                }
                assets.insert(name.to_owned(), source);
                Ok(name.to_owned())
            })?;
        }
        style.insert(key.into(), value);
    }
    let mut text = defaults::description(&Value::Dict(style));
    text.push('\n');
    match file {
        None => io::stdout().lock().write_all(text.as_bytes()),
        Some(path) if options.pack => pack(path, text.as_bytes(), &assets),
        Some(path) => write_style(path, text.as_bytes()),
    }
}

fn write_style(path: &Path, contents: &[u8]) -> io::Result<()> {
    if path.file_name().is_none() {
        return Err(invalid("expected an output file name"));
    }
    let mode = match path.symlink_metadata() {
        Ok(info) if info.is_file() => Some(info.permissions()),
        Ok(_) => return Err(invalid("expected a regular output file")),
        Err(err) if err.kind() == ErrorKind::NotFound => None,
        Err(err) => return Err(err),
    };
    let temp = path.with_file_name(format!(".getstyle-{}", std::process::id()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&temp)?;
    let result = (|| {
        file.write_all(contents)?;
        if let Some(permissions) = mode {
            file.set_permissions(permissions)?;
        }
        file.sync_all()?;
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn pack(name: &Path, contents: &[u8], assets: &BTreeMap<String, PathBuf>) -> io::Result<()> {
    let name = name
        .to_str()
        .filter(|s| !s.is_empty() && !s.contains('/') && *s != "." && *s != "..")
        .ok_or_else(|| invalid("expected a simple theme name"))?;
    let parent = plist::user_root()
        .ok_or_else(|| invalid("no user directory"))?
        .join("Library/WindowMaker/Themes");
    fs::create_dir_all(&parent)?;
    let directory = File::open(&parent)?;
    directory.lock()?;
    let target = parent.join(format!("{name}.themed"));
    if target.symlink_metadata().is_ok() {
        return Err(io::Error::from(ErrorKind::AlreadyExists));
    }
    let staging = parent.join(format!(".getstyle-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&staging)?;
    let result = (|| {
        for (name, source) in assets {
            fs::copy(source, staging.join(name))?;
        }
        write_style(&staging.join("style"), contents)?;
        fs::rename(&staging, &target)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

// Match the headless getColor path. Named colors fall back to the first stop.
fn texture_color(texture: &Value) -> Option<Value> {
    let items = texture.array();
    let first = items.get(1)?;
    match items[0].string()?.to_ascii_lowercase().as_str() {
        "solid" | "mhgradient" | "mvgradient" | "mdgradient" => Some(first.clone()),
        "tpixmap" | "cpixmap" | "spixmap" => items.get(2).cloned(),
        "hgradient" | "vgradient" | "dgradient" => {
            let rgb = |v: &Value| {
                let hex = v.string()?.strip_prefix('#')?;
                if hex.len() == 6 {
                    u32::from_str_radix(hex, 16).ok()
                } else {
                    None
                }
            };
            let (Some(one), Some(two)) = (rgb(first), rgb(items.get(2)?)) else {
                return Some(first.clone());
            };
            let middle = (one & two) + (((one ^ two) & 0xfefefe) >> 1);
            Some(Value::String(format!("#{middle:06x}")))
        }
        _ => None,
    }
}

fn compatibility(style: &mut Dictionary) {
    let get = |key: &str| style.spelling(key).and_then(|s| style.get(s));
    let icon_missing = get("IconTitleColor").is_none() && get("IconTitleBack").is_none();
    let foreground = get("FTitleColor").cloned();
    let background = get("FTitleBack").and_then(texture_color);
    let resize = get("UTitleBack").and_then(texture_color);
    if icon_missing {
        if let Some(fg) = foreground {
            style.insert("IconTitleColor".into(), fg);
        }
        if let Some(bg) = background {
            style.insert("IconTitleBack".into(), bg);
        }
    }
    if style.spelling("ResizebarBack").is_none() {
        if let Some(color) = resize {
            style.insert(
                "ResizebarBack".into(),
                Value::Array(vec![Value::String("solid".into()), color]),
            );
        }
    }
    if style.spelling("MenuStyle").is_none() {
        style.insert("MenuStyle".into(), Value::String("normal".into()));
    }
}

fn merge(old: &Value, new: Value) -> Value {
    match (old, new) {
        (Value::Dict(base), Value::Dict(extra)) => {
            let mut combined = base.clone();
            for (key, value) in extra.ordered() {
                let spelling = base.spelling(key).unwrap_or(key);
                combined.insert(spelling.to_owned(), merge(old.get(key), value.clone()));
            }
            Value::Dict(combined)
        }
        (_, value) => value,
    }
}

fn qualify(value: &mut Value, key: &str, directory: &Path, budget: &mut u64) -> io::Result<()> {
    let prefix = env::var_os("HOME")
        .filter(|home| home.len() > 1)
        .and_then(|home| directory.strip_prefix(home).ok())
        .map(|relative| Path::new("~").join(relative))
        .unwrap_or_else(|| directory.to_path_buf());
    let mut qualify_path = |name: &str| {
        let file = Path::new(name);
        if file.file_name().is_none()
            || file
                .components()
                .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err(invalid("expected a relative asset path inside the theme"));
        }
        *budget = budget
            .checked_sub(prefix.as_os_str().len() as u64 + 1)
            .ok_or_else(|| invalid("expanded paths exceed 16 MiB"))?;
        // Missing assets can still be resolved by the theme engine later.
        // Refuse existing symlinks that lead out of the selected bundle.
        let mut source = directory.to_path_buf();
        for component in file.components() {
            source.push(component.as_os_str());
            match source.symlink_metadata() {
                Ok(info) if info.is_symlink() && !source.canonicalize()?.starts_with(directory) => {
                    return Err(invalid("asset symlink leaves theme directory"))
                }
                Ok(_) => (),
                Err(error) if error.kind() == ErrorKind::NotFound => break,
                Err(error) => return Err(error),
            }
        }
        prefix
            .join(file)
            .into_os_string()
            .into_string()
            .map_err(|_| invalid("invalid theme path"))
    };
    if key.eq_ignore_ascii_case("WorkspaceSpecificBack") {
        if let Value::Array(textures) = value {
            for texture in textures {
                texture_files(texture, &mut qualify_path)?;
            }
        }
    } else {
        texture_files(value, qualify_path)?;
    }
    Ok(())
}

fn import(personal: &Value, options: &Options, path: &Path) -> io::Result<()> {
    let directory = path.is_dir().then(|| path.canonicalize()).transpose()?;
    let source = match &directory {
        Some(dir) => {
            let file = dir.join("style").canonicalize()?;
            if !file.starts_with(dir) {
                return Err(invalid("style symlink leaves theme directory"));
            }
            file
        }
        None => path.to_owned(),
    };
    if !source.metadata()?.is_file() {
        return Err(invalid("expected a regular style file"));
    }
    let mut bytes = Vec::new();
    File::open(&source)?
        .take(MAX_STYLE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_STYLE {
        return Err(invalid("style exceeds 16 MiB"));
    }
    let Some(Value::Dict(mut style)) = plist::parse_exact(&bytes) else {
        return Err(invalid("expected a style dictionary"));
    };
    let mut budget = MAX_STYLE;
    compatibility(&mut style);
    let mut changes = Vec::new();
    for (key, item) in style.ordered() {
        if (options.no_fonts && font(key))
            || (options.no_cursors && CURSORS.iter().any(|s| s.eq_ignore_ascii_case(key)))
            || options.ignore.iter().any(|s| s.eq_ignore_ascii_case(key))
        {
            continue;
        }
        let mut value = item.clone();
        if font(key) {
            fontconv::convert_font(&mut value, false, false);
        }
        if let Some(dir) = &directory {
            qualify(&mut value, key, dir, &mut budget)?;
        }
        changes.push((key.to_owned(), merge(personal.get(key), value)));
    }
    defaults::update(DOMAIN, &changes)
}
