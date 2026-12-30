//! Instant answers. They are computed here, from the search and the clock alone.

use crate::{calc, clock, units};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub kind: &'static str,
    pub question: String,
    pub answer: String,
    /// A colour to show beside the answer, as `#rrggbb`.
    pub colour: Option<String>,
}

pub fn answer(search: &str) -> Option<Answer> {
    let search = search.trim();
    let make = |kind, question: String, answer: String| Answer { kind, question, answer, colour: None };
    if let Some(value) = calc::calculate(search) {
        let question = search.trim_end_matches(['=', '?', ' ']);
        // Whoever writes lakh and crore groups the digits that way too.
        let show = if calc::is_indian(search) { calc::show_indian } else { calc::show };
        return Some(make("Calculator", format!("{question} ="), show(value)));
    }
    if let Some((from, to)) = units::convert(search) {
        return Some(make("Units", format!("{from} ="), to));
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    if let Some((question, time)) = clock::time(search, now) {
        return Some(make("Time", question, time));
    }
    base(search).map(|(q, a)| make("Number systems", q, a)).or_else(|| colour(search))
}

/// `0xff in decimal`, `255 to hex`, `0b101 in decimal`
fn base(search: &str) -> Option<(String, String)> {
    let lower = search.to_lowercase();
    let (number, to) = lower.split_once(" in ").or_else(|| lower.split_once(" to "))?;
    let number = number.trim();
    let value = if let Some(h) = number.strip_prefix("0x") {
        u64::from_str_radix(h, 16).ok()?
    } else if let Some(b) = number.strip_prefix("0b") {
        u64::from_str_radix(b, 2).ok()?
    } else if let Some(o) = number.strip_prefix("0o") {
        u64::from_str_radix(o, 8).ok()?
    } else {
        number.parse().ok()?
    };
    let out = match to.trim() {
        "hex" | "hexadecimal" => format!("0x{value:x}"),
        "binary" | "bin" => format!("0b{value:b}"),
        "octal" | "oct" => format!("0o{value:o}"),
        "decimal" | "dec" => value.to_string(),
        _ => return None,
    };
    Some((format!("{number} ="), out))
}

/// `#cb668f`
fn colour(search: &str) -> Option<Answer> {
    let hex = search.strip_prefix('#')?;
    if !matches!(hex.len(), 3 | 6) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let full: String = if hex.len() == 3 { hex.chars().flat_map(|c| [c, c]).collect() } else { hex.to_string() };
    let part = |i: usize| u8::from_str_radix(&full[i..i + 2], 16).unwrap_or(0);
    let full = full.to_lowercase();
    Some(Answer {
        kind: "Colour",
        question: format!("#{full}"),
        answer: format!("rgb({}, {}, {})", part(0), part(2), part(4)),
        colour: Some(format!("#{full}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers() {
        let a = |s: &str| answer(s).map(|a| a.answer).unwrap_or_default();
        assert_eq!(a("2+2="), "4");
        assert_eq!(a("0xff in decimal"), "255");
        assert_eq!(a("255 to hex"), "0xff");
        assert_eq!(a("#CB668F"), "rgb(203, 102, 143)");
        assert_eq!(a("#fff"), "rgb(255, 255, 255)");
        assert_eq!(a("3 miles in km"), "4.828032 km");
        assert_eq!(a("2 crore + 3 lakh"), "2,03,00,000");
        assert_eq!(a("2 million + 5"), "2,000,005");
        assert_eq!(a("5 lakh in million"), "0.5 million");
        assert!(a("time in london").contains("day, "));
    }

    #[test]
    fn most_searches_have_no_answer() {
        for s in ["rust book", "#hashtag", "#12é", "how to boil eggs", "5 in binary search", "", "!w x"] {
            assert_eq!(answer(s), None, "{s}");
        }
    }
}
