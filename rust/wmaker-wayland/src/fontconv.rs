// SPDX-License-Identifier: GPL-2.0-or-later
//! Shared conversion of Window Maker XLFD names to fontconfig patterns.
//! Port of util/fontconv.c. XLFD fields in old styles can use non-UTF8 bytes.
use wmaker_wayland::plist::Value;

/// The original copies a token into a 32-byte buffer and reads its leading
/// decimal digits with strtol. Zero and negative sizes have the same meaning.
fn size(token: &[u8]) -> i32 {
    if token.len() >= 32 {
        return 0;
    }
    let token = token.trim_ascii_start();
    let digits = token.strip_prefix(b"+").unwrap_or(token);
    digits
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .fold(0_i64, |n, b| {
            n.saturating_mul(10).saturating_add(i64::from(b - b'0'))
        }) as i32
}

fn pattern(xlfd: &[u8], multibyte: bool, keep_xlfd: bool) -> Vec<u8> {
    const DEFAULT: &[u8] = b"sans serif:pixelsize=12";
    if xlfd.iter().filter(|b| **b == b'-').count() != 14 {
        return DEFAULT.to_vec();
    }
    let mut fields = xlfd[1..].split(|b| matches!(b, b'-' | b','));
    let family = fields.nth(1).unwrap_or_default();
    let weight = fields.next().unwrap_or_default();
    let slant = fields.next().unwrap_or_default();
    let pixels = size(fields.nth(2).unwrap_or_default());
    let points = size(fields.next().unwrap_or_default());
    let mut converted = if multibyte {
        b"sans serif".to_vec()
    } else if family.is_empty() || family.starts_with(b"*") {
        return DEFAULT.to_vec();
    } else {
        family[..family.len().min(63)].to_vec()
    };
    if points > 0 && pixels <= 0 {
        converted.extend_from_slice(format!("-{}", points / 10).as_bytes());
    }
    // Preserve mapWeightToName's historical same-length comparison.
    if !weight.is_empty()
        && !["medium", "normal", "regular"]
            .iter()
            .any(|normal| normal.len() == weight.len() && normal.as_bytes() != weight)
    {
        converted.push(b':');
        converted.extend_from_slice(&weight[..weight.len().min(30)]);
    }
    match slant.first() {
        Some(b'i') => converted.extend_from_slice(b":italic"),
        Some(b'o') => converted.extend_from_slice(b":oblique"),
        _ => (),
    }
    if pixels > 0 {
        converted.extend_from_slice(format!(":pixelsize={pixels}").as_bytes());
    } else if points <= 0 {
        converted.extend_from_slice(b":pixelsize=12");
    }
    if keep_xlfd {
        converted.extend_from_slice(b":xlfd=");
        converted.extend_from_slice(xlfd);
    }
    converted
}

/// Return true only for legacy names starting with a dash. The style tools
/// use the C locale. Only convertfonts opts in to locale-aware conversion.
pub fn convert_font(value: &mut Value, multibyte: bool, keep_xlfd: bool) -> bool {
    let bytes = match value {
        Value::String(text) => text.as_bytes(),
        Value::ByteString(bytes) => bytes.as_slice(),
        _ => return false,
    };
    if !bytes.starts_with(b"-") {
        return false;
    }
    *value = match String::from_utf8(pattern(bytes, multibyte, keep_xlfd)) {
        Ok(text) => Value::String(text),
        Err(err) => Value::ByteString(err.into_bytes()),
    };
    true
}
