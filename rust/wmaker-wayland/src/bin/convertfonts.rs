// SPDX-License-Identifier: GPL-2.0-or-later
// Original convertfonts.c copyright (c) 2004 Dan Pascu.
//! Convert legacy XLFD font names in a personal Window Maker style file.
#[path = "../fontconv.rs"]
mod fontconv;

use std::{
    env,
    ffi::CStr,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    process::ExitCode,
};
use wmaker_wayland::{
    defaults,
    plist::{user_root, Value},
};

const FONTS: &[&str] = &[
    "IconTitleFont",
    "ClipTitleFont",
    "LargeDisplayFont",
    "MenuTextFont",
    "MenuTitleFont",
    "WindowTitleFont",
    "SystemFont",
    "BoldSystemFont",
];

fn usage(program: &str, help: bool) -> ExitCode {
    println!("Usage: {program} [-h] [-v] [--keep-xlfd] <style_file>");
    if !help {
        return ExitCode::FAILURE;
    }
    println!(
        "Converts fonts in a style file into fontconfig format

  -h, --help     display this help and exit
  -v, --version  output version information and exit
  --keep-xlfd    preserve the original xlfd by appending a ':xlfd=<xlfd>' hint
                 to the font name. This property is not used by the fontconfig
                 matching engine to find the font, but it is useful as a hint
                 about what the original font was to allow hand tuning the
                 result or restoring the xlfd. The default is to not add it
                 as it results in long, unreadable and confusing names."
    );
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let mut args = env::args_os();
    let program = args
        .next()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut files = Vec::new();
    let mut keep = false;
    let mut positional = false;
    for arg in args {
        if positional || !arg.as_encoded_bytes().starts_with(b"-") || arg == "-" {
            files.push(PathBuf::from(arg));
            continue;
        }
        if arg == "--" {
            positional = true;
            continue;
        }
        let arg = arg.to_string_lossy();
        let option = if let Some(name) = arg.strip_prefix("--") {
            let key = name.split('=').next().unwrap_or_default();
            let Some(long) = ["keep-xlfd", "help", "version"]
                .into_iter()
                .find(|s| !key.is_empty() && s.starts_with(key))
            else {
                eprintln!("{program}: unrecognized option '{arg}'");
                return usage(&program, false);
            };
            if key != name {
                eprintln!("{program}: option '--{long}' doesn't allow an argument");
                return usage(&program, false);
            }
            if long == "keep-xlfd" {
                keep = true;
                continue;
            }
            long.chars().next().unwrap()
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
    let [path] = files.as_slice() else {
        return usage(&program, false);
    };
    match path.symlink_metadata() {
        Ok(metadata) if metadata.is_file() => (),
        Ok(_) => {
            eprintln!("{program}: `{}' is not a regular file", path.display());
            return ExitCode::FAILURE;
        }
        Err(err) => {
            let message = err.to_string();
            let detail = message.split(" (os error ").next().unwrap_or(&message);
            eprintln!("{}: {detail}", path.display());
            return ExitCode::FAILURE;
        }
    }
    match convert_file(path, keep) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            match error.kind() {
                ErrorKind::InvalidInput => println!(
                    "{program}: '{}' is not a well formatted style file",
                    path.display()
                ),
                ErrorKind::InvalidData => println!("{program}: could not load style file"),
                _ => eprintln!("{}: {error}", path.display()),
            }
            ExitCode::FAILURE
        }
    }
}

/// Detect the common multibyte locales that trigger convertFont's generic
/// family fallback. Read the active codeset without changing the global locale.
fn multibyte_locale() -> bool {
    // SAFETY: the empty C string selects the environment locale. The codeset
    // belongs to our private locale and is copied before freeing it once.
    let codeset = unsafe {
        let locale = libc::newlocale(libc::LC_CTYPE_MASK, c"".as_ptr(), std::ptr::null_mut());
        if locale.is_null() {
            return false;
        }
        let name = libc::nl_langinfo_l(libc::CODESET, locale);
        let bytes = if name.is_null() {
            Vec::new()
        } else {
            CStr::from_ptr(name).to_bytes().to_ascii_uppercase()
        };
        libc::freelocale(locale);
        bytes
    };
    [
        b"UTF".as_slice(),
        b"EUC",
        b"GB",
        b"BIG5",
        b"SHIFT_JIS",
        b"SJIS",
        b"JOHAB",
        b"ISO-2022",
    ]
    .iter()
    .any(|prefix| codeset.starts_with(prefix))
}

fn convert_file(path: &Path, keep: bool) -> io::Result<()> {
    let multibyte = multibyte_locale();
    let convert = |path: &Path| {
        let Value::Dict(mut fields) = defaults::read_file(path)? else {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "expected a style dictionary",
            ));
        };
        for &name in FONTS {
            let Some(spelling) = fields.spelling(name).map(str::to_owned) else {
                continue;
            };
            let Some(mut value) = fields.get(&spelling).cloned() else {
                continue;
            };
            if !matches!(value, Value::String(_) | Value::ByteString(_)) {
                return Err(io::Error::new(
                    ErrorKind::InvalidData,
                    "expected a font name",
                ));
            }
            if fontconv::convert_font(&mut value, multibyte, keep) {
                fields.remove(&spelling);
                fields.insert(name.to_owned(), value);
            }
        }
        Ok(Value::Dict(fields))
    };
    // WINGs only writes paths under wusergnusteppath(). Preserve the C
    // command's successful read-only behavior elsewhere, including relative
    // names, without following symlinks out of that tree.
    let personal = user_root().filter(|root| path.starts_with(root));
    if let Some(root) = personal {
        let file = path.canonicalize()?;
        if file.starts_with(root.canonicalize()?) {
            return defaults::replace_file(&file, |_| convert(&file));
        }
    }
    convert(path).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_hint_depends_on_the_original_xlfd() {
        let xlfd = "-f-fixed-bold-i-normal--0-129-75-75-p-90-iso8859-1";
        let mut value = Value::String(xlfd.into());
        assert!(fontconv::convert_font(&mut value, true, true));
        let expected = format!("sans serif-12:bold:italic:xlfd={xlfd}");
        assert_eq!(value.string(), Some(expected.as_str()));
        assert!(!fontconv::convert_font(&mut value, false, false));
        assert_eq!(value.string(), Some(expected.as_str()));
    }

    #[test]
    fn invalid_xlfd_uses_default_without_hint() {
        let mut value = Value::String("-bad".into());
        assert!(fontconv::convert_font(&mut value, false, true));
        assert_eq!(value.string(), Some("sans serif:pixelsize=12"));
    }
}
