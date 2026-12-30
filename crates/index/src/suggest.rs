//! Completes what someone types, from titles and link texts on the web pages in the index.
//! Searches of other people are never used, because we do not keep them.

pub struct Suggester {
    /// Sorted by text.
    entries: Vec<(String, u32)>,
}

impl Suggester {
    pub fn new(mut entries: Vec<(String, u32)>) -> Suggester {
        entries.sort();
        Suggester { entries }
    }

    pub fn complete(&self, typed: &str, most: usize) -> Vec<&str> {
        let typed = typed.trim_start().to_lowercase();
        if typed.trim().is_empty() || typed.len() > 100 {
            return Vec::new();
        }
        let start = self.entries.partition_point(|(t, _)| t.as_str() < typed.as_str());
        let mut found: Vec<&(String, u32)> =
            self.entries[start..].iter().take_while(|(t, _)| t.starts_with(&typed)).collect();
        found.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.len().cmp(&b.0.len())).then(a.0.cmp(&b.0)));
        found.into_iter().take(most).map(|(t, _)| t.as_str()).collect()
    }
}

/// The text as a suggestion, or `None` if nobody would search for it.
pub fn usable(text: &str) -> Option<String> {
    let text = text.trim().trim_end_matches(['.', ',', ':', '!', '»', '›', '→']).trim().to_lowercase();
    let words = text.split_whitespace().count();
    let plain =
        text.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '\'' | '+' | '#' | '.' | '&' | '’'));
    const EMPTY: &[&str] = &[
        "here",
        "home",
        "read more",
        "more",
        "click here",
        "link",
        "website",
        "source",
        "learn more",
        "next",
        "about",
        "about us",
        "contact",
        "contact us",
        "privacy policy",
        "privacy",
        "terms",
        "terms of use",
        "terms of service",
        "log in",
        "login",
        "sign in",
        "sign up",
        "subscribe",
        "donate",
        "menu",
        "search",
        "skip to content",
        "skip to main content",
        "cookie policy",
        "this",
        "english",
        "blog",
        "download",
        "previous",
        "share",
        "edit",
    ];
    let good = (1..=6).contains(&words)
        && (3..=60).contains(&text.chars().count())
        && plain
        && text.chars().any(char::is_alphabetic)
        && !text.contains("www.")
        && !ends_with_number_of_item(&text)
        && !EMPTY.contains(&text.as_str());
    good.then_some(text)
}

/// `python q28865`: the number of an entry in Wikidata, which links to the pages about it.
fn ends_with_number_of_item(text: &str) -> bool {
    let number = text.rsplit_once(' ').and_then(|(_, last)| last.strip_prefix('q'));
    number.is_some_and(|n| n.len() >= 3 && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The part of a title that names the page: `Clove - Wikipedia` gives `Clove`.
pub fn title_name(title: &str) -> &str {
    [" - ", " | ", " — ", " – ", " · ", " :: "]
        .iter()
        .filter_map(|s| title.find(s))
        .min()
        .map_or(title, |at| &title[..at])
}

/// The name of a site at the end of a title: `Wikipedia` in `Clove - Wikipedia`.
pub fn title_site(title: &str) -> Option<&str> {
    let end = [" - ", " | ", " — ", " – ", " · ", " :: "]
        .iter()
        .filter_map(|s| title.rfind(s).map(|at| at + s.len()))
        .max()
        .map(|at| title[at..].trim())?;
    // Only plain characters, so that it cannot change how the address next to it looks.
    let plain = |c: char| c.is_alphanumeric() || " &.'’-!+:".contains(c);
    (end.chars().count() <= 40 && end.chars().any(char::is_alphabetic) && end.chars().all(plain)).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_known_come_first() {
        let s = Suggester::new(
            [("python", 90), ("python tutorial", 40), ("pytorch", 60), ("rust", 99)]
                .map(|(t, n)| (t.to_string(), n))
                .to_vec(),
        );
        assert_eq!(s.complete("PY", 5), ["python", "pytorch", "python tutorial"]);
        assert_eq!(s.complete("python ", 5), ["python tutorial"]);
        assert_eq!(s.complete("py", 1).len(), 1);
        assert!(s.complete("  ", 5).is_empty() && s.complete("zz", 5).is_empty());
    }

    #[test]
    fn only_useful_texts() {
        assert_eq!(usable(" Clove tree. ").as_deref(), Some("clove tree"));
        for bad in
            ["Click here", "https://a.com/x", "", "12", "one two three four five six seven", "a", "Python Q28865"]
        {
            assert_eq!(usable(bad), None, "{bad}");
        }
        assert!(usable("Audi Q7").is_some() && usable("q1234").is_some());
        assert_eq!(title_name("Clove - Wikipedia"), "Clove");
        assert_eq!(title_name("Rust | std - Docs"), "Rust");
        assert_eq!(title_site("Rust | std - Docs"), Some("Docs"));
        assert_eq!(title_site("Rust"), None);
        assert_eq!(title_site("Pay - \u{202e}moc.knab"), None);
    }
}
