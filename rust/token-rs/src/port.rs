//! WINGs command tokenization, shared by the C API and Wayland Dock.
#![forbid(unsafe_code)]

/// Emit the unquoted bytes of one token. The return value is the offset
/// just after its first separator, or zero if the input ended.
fn scan(word: &[u8], mut emit: impl FnMut(u8)) -> usize {
    let mut quote = 0;
    let mut escaped = false;
    let mut started = false;
    for (i, &byte) in word.iter().enumerate() {
        if byte == 0 {
            break;
        }
        if escaped {
            escaped = false;
            emit(byte);
        } else if byte == b'\\' {
            // Even inside single quotes, a backslash escapes the next byte.
            escaped = true;
        } else if byte == quote {
            quote = 0;
        } else if quote == 0 && matches!(byte, b'"' | b'\'') {
            quote = byte;
        } else if quote == 0 && matches!(byte, b' ' | b'\t') {
            if started {
                return i + 1;
            }
            continue;
        } else {
            emit(byte);
        }
        started = true;
    }
    0
}

/// Copy a token to the caller's buffer, including its trailing NUL if the
/// buffer is nonempty. WINGs always supplies at least word.len() + 1 bytes.
pub fn wm_token_next(word: &[u8], dest: &mut [u8]) -> usize {
    let mut remaining = dest.len().saturating_sub(1);
    let mut output = dest.iter_mut();
    let next = scan(word, |byte| {
        if remaining != 0 {
            remaining -= 1;
            if let Some(slot) = output.next() {
                *slot = byte;
            }
        }
    });
    if let Some(slot) = output.next() {
        *slot = 0;
    }
    next
}

/// Like wtokensplit, stop at an empty token (even an explicit pair of
/// quotes). No shell expansion is performed.
#[inline]
pub fn split(command: &str) -> impl Iterator<Item = String> + '_ {
    let mut rest = command.as_bytes();
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let mut token = Vec::new();
        let offset = scan(rest, |byte| token.push(byte));
        if token.is_empty() {
            rest = &[];
            return None;
        }
        rest = if offset == 0 {
            &[]
        } else {
            rest.get(offset..).unwrap_or_default()
        };
        // Removing only ASCII quotes and escapes preserves UTF-8.
        String::from_utf8(token).ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_concatenate_and_escape_in_both_modes() {
        assert_eq!(
            split(r#"  app "a b"'c' 'it\'s' \"é\" file\ name "#).collect::<Vec<_>>(),
            ["app", "a bc", "it's", "\"é\"", "file name"]
        );
    }

    #[test]
    fn empty_token_ends_split_and_unclosed_quotes_are_allowed() {
        assert_eq!(split("app '' ignored").collect::<Vec<_>>(), ["app"]);
        assert_eq!(
            split("a\tb 'c\nd\\").collect::<Vec<_>>(),
            ["a", "b", "c\nd"]
        );
        assert_eq!(split("é\0ignored").collect::<Vec<_>>(), ["é"]);
    }

    #[test]
    fn byte_offsets_are_independent_of_destination_capacity() {
        let mut out = [255; 3];
        assert_eq!(wm_token_next(b"\t\xffx'y'  z", &mut out), 7);
        assert_eq!(out, [255, b'x', 0]);
        assert_eq!(wm_token_next(b"'' next", &mut out), 3);
        assert_eq!(out[0], 0);
        assert_eq!(wm_token_next(b"x ", &mut []), 2);
        assert_eq!(wm_token_next(b"a\0 z", &mut out), 0);
        assert_eq!(&out[..2], b"a\0");
    }
}
