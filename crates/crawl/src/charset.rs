//! Turns the bytes of a page into text.

use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};

/// Uses, in this order: the byte order mark, the header, the page itself, and a guess.
pub fn decode(bytes: &[u8], content_type: &str) -> String {
    if let Some((encoding, _)) = Encoding::for_bom(bytes) {
        return encoding.decode(bytes).0.into_owned();
    }
    let named = label_after(content_type.as_bytes()).or_else(|| label_after(&bytes[..bytes.len().min(2048)]));
    if let Some(encoding) = named {
        return encoding.decode(bytes).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        // A page cut off in the middle of a character is still UTF-8.
        Err(e) if e.valid_up_to() + 4 > bytes.len() => UTF_8.decode(bytes).0.into_owned(),
        Err(_) => WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

fn label_after(text: &[u8]) -> Option<&'static Encoding> {
    const KEY: &[u8] = b"charset=";
    let at = text.windows(KEY.len()).position(|w| w.eq_ignore_ascii_case(KEY))? + KEY.len();
    let label: Vec<u8> = text[at..]
        .iter()
        .skip_while(|b| matches!(b, b'"' | b'\'' | b' '))
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'))
        .copied()
        .collect();
    Encoding::for_label(&label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_charset() {
        assert_eq!(decode("café".as_bytes(), "text/html"), "café");
        assert_eq!(decode(b"caf\xe9", "text/html; charset=ISO-8859-1"), "café");
        assert_eq!(decode(b"<meta charset='windows-1251'>\xcf", "text/html"), "<meta charset='windows-1251'>П");
        assert_eq!(decode(b"caf\xe9 au lait", "text/html"), "café au lait");
        assert_eq!(decode(b"\xef\xbb\xbfhi", "text/html; charset=latin1"), "hi");
        assert!(decode(&"x é".as_bytes()[..3], "").starts_with("x "));
    }
}
