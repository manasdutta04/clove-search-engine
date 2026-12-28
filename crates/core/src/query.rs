//! The query language: words, "phrases", -without, and filters such as `site:`.

use crate::day::parse_day;

/// A search, taken apart.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    pub words: Vec<String>,
    pub phrases: Vec<String>,
    pub without: Vec<String>,
    pub without_phrases: Vec<String>,
    pub sites: Vec<String>,
    pub without_sites: Vec<String>,
    pub in_title: Vec<String>,
    pub in_url: Vec<String>,
    pub lang: Option<String>,
    /// Only pages dated on or after this day, as days since 1970.
    pub after: Option<i64>,
    /// Only pages dated before this day.
    pub before: Option<i64>,
}

/// Longest search we answer. The rest is cut off.
pub const MAX_CHARS: usize = 400;
/// Most words we look up in one search.
pub const MAX_WORDS: usize = 32;

#[derive(Debug)]
struct Token {
    minus: bool,
    filter: Option<String>,
    text: String,
    quoted: bool,
}

const FILTERS: &[&str] = &["site", "intitle", "inurl", "lang", "after", "before"];

fn tokens(input: &str) -> Vec<Token> {
    let chars: Vec<char> =
        input.chars().take(MAX_CHARS).map(|c| if matches!(c, '“' | '”' | '„' | '«' | '»') { '"' } else { c }).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let mut token = Token { minus: false, filter: None, text: String::new(), quoted: false };
        if chars[i] == '-' && chars.get(i + 1).is_some_and(|c| !c.is_whitespace() && *c != '-') {
            token.minus = true;
            i += 1;
        }
        while i < chars.len() && !chars[i].is_whitespace() {
            if chars[i] == '"' && token.text.is_empty() {
                token.quoted = true;
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    token.text.push(chars[i]);
                    i += 1;
                }
                i += 1;
                break;
            }
            if chars[i] == ':' && token.filter.is_none() {
                let name = token.text.to_lowercase();
                if FILTERS.contains(&name.as_str()) && chars.get(i + 1).is_some_and(|c| !c.is_whitespace()) {
                    token.filter = Some(name);
                    token.text.clear();
                    i += 1;
                    continue;
                }
            }
            token.text.push(chars[i]);
            i += 1;
        }
        if !token.text.trim().is_empty() {
            out.push(token);
        }
    }
    out
}

fn site_name(s: &str) -> String {
    let s = s.to_lowercase();
    let s = s.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("*.");
    let s = s.split('/').next().unwrap_or("");
    s.strip_prefix("www.").unwrap_or(s).trim_matches('.').to_string()
}

impl Query {
    pub fn parse(input: &str) -> Query {
        let mut q = Query::default();
        let mut count = 0;
        for t in tokens(input) {
            count += t.text.split_whitespace().count();
            if count > MAX_WORDS {
                break;
            }
            let text = t.text.trim().to_string();
            match (t.filter.as_deref(), t.minus) {
                (Some("site"), minus) => {
                    let name = site_name(&text);
                    if !name.is_empty() {
                        if minus { q.without_sites.push(name) } else { q.sites.push(name) }
                    }
                }
                (Some("intitle"), false) => q.in_title.push(text),
                (Some("inurl"), false) => q.in_url.push(text),
                (Some("lang"), false) => q.lang = Some(text.to_lowercase()),
                (Some("after"), false) if parse_day(&text).is_some() => q.after = parse_day(&text),
                (Some("before"), false) if parse_day(&text).is_some() => q.before = parse_day(&text),
                (Some(name), _) => q.words.push(format!("{name}:{text}")),
                (None, true) if t.quoted => q.without_phrases.push(text),
                (None, true) => q.without.push(text),
                (None, false) if t.quoted => q.phrases.push(text),
                (None, false) => q.words.push(text),
            }
        }
        q
    }

    /// True if there is nothing to look for. Only leaving things out is not a search.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
            && self.phrases.is_empty()
            && self.sites.is_empty()
            && self.in_title.is_empty()
            && self.in_url.is_empty()
    }

    /// The words that people would expect to see marked in a result.
    pub fn visible_words(&self) -> Vec<String> {
        [&self.words, &self.phrases, &self.in_title]
            .into_iter()
            .flatten()
            .flat_map(|s| s.split_whitespace())
            .map(str::to_lowercase)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn words_phrases_and_exclusions() {
        let q = Query::parse(r#"rust "borrow checker" -game -"video game" c++"#);
        assert_eq!(q.words, v(&["rust", "c++"]));
        assert_eq!(q.phrases, v(&["borrow checker"]));
        assert_eq!(q.without, v(&["game"]));
        assert_eq!(q.without_phrases, v(&["video game"]));
    }

    #[test]
    fn filters() {
        let q = Query::parse("site:https://www.Example.org/a -site:b.com intitle:\"two words\" LANG:DE x");
        assert_eq!(q.sites, v(&["example.org"]));
        assert_eq!(q.without_sites, v(&["b.com"]));
        assert_eq!(q.in_title, v(&["two words"]));
        assert_eq!(q.lang.as_deref(), Some("de"));
        assert_eq!(q.words, v(&["x"]));
    }

    #[test]
    fn colons_dashes_and_open_quotes_are_just_text() {
        assert_eq!(
            Query::parse("std::vec e-mail - 10:30 site:").words,
            v(&["std::vec", "e-mail", "-", "10:30", "site:"])
        );
        assert_eq!(Query::parse("\"never closed").phrases, v(&["never closed"]));
        assert_eq!(Query::parse("“curly quotes”").phrases, v(&["curly quotes"]));
    }

    #[test]
    fn dates() {
        assert_eq!(Query::parse("after:2024 x").after, parse_day("2024-01-01"));
        assert_eq!(Query::parse("after:yesterday").words, v(&["after:yesterday"]));
    }

    #[test]
    fn huge_input_is_cut() {
        assert!(Query::parse(&"a ".repeat(10_000)).words.len() <= MAX_WORDS);
        assert!(Query::parse("-only -minus").is_empty());
    }
}
