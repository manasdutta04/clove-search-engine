//! Shortcuts such as `!w clove`, which open the search of another site.

pub struct Shortcut {
    pub key: &'static str,
    pub name: &'static str,
    /// `{}` is where the search goes.
    pub search: &'static str,
    pub home: &'static str,
}

macro_rules! shortcuts {
    ($($key:literal, $name:literal, $home:literal, $search:literal;)*) => {
        &[$(Shortcut { key: $key, name: $name, home: $home, search: $search }),*]
    };
}

pub const ALL: &[Shortcut] = shortcuts! {
    "a", "Amazon", "https://www.amazon.com/", "https://www.amazon.com/s?k={}";
    "archive", "Internet Archive", "https://archive.org/", "https://archive.org/search?query={}";
    "arxiv", "arXiv", "https://arxiv.org/", "https://arxiv.org/search/?query={}&searchtype=all";
    "aw", "ArchWiki", "https://wiki.archlinux.org/", "https://wiki.archlinux.org/index.php?search={}";
    "b", "Bing", "https://www.bing.com/", "https://www.bing.com/search?q={}";
    "brave", "Brave Search", "https://search.brave.com/", "https://search.brave.com/search?q={}";
    "cb", "Codeberg", "https://codeberg.org/", "https://codeberg.org/explore/repos?q={}";
    "crates", "crates.io", "https://crates.io/", "https://crates.io/search?q={}";
    "ddg", "DuckDuckGo", "https://duckduckgo.com/", "https://duckduckgo.com/?q={}";
    "dh", "Docker Hub", "https://hub.docker.com/", "https://hub.docker.com/search?q={}";
    "e", "eBay", "https://www.ebay.com/", "https://www.ebay.com/sch/i.html?_nkw={}";
    "eco", "Ecosia", "https://www.ecosia.org/", "https://www.ecosia.org/search?q={}";
    "g", "Google", "https://www.google.com/", "https://www.google.com/search?q={}";
    "gh", "GitHub", "https://github.com/", "https://github.com/search?q={}";
    "gi", "Google Images", "https://images.google.com/", "https://www.google.com/search?tbm=isch&q={}";
    "gl", "GitLab", "https://gitlab.com/explore", "https://gitlab.com/search?search={}";
    "gm", "Google Maps", "https://www.google.com/maps", "https://www.google.com/maps/search/{}";
    "gob", "Go packages", "https://pkg.go.dev/", "https://pkg.go.dev/search?q={}";
    "gs", "Google Scholar", "https://scholar.google.com/", "https://scholar.google.com/scholar?q={}";
    "gt", "Google Translate", "https://translate.google.com/", "https://translate.google.com/?sl=auto&text={}";
    "hn", "Hacker News", "https://news.ycombinator.com/", "https://hn.algolia.com/?q={}";
    "imdb", "IMDb", "https://www.imdb.com/", "https://www.imdb.com/find/?q={}";
    "k", "Kagi", "https://kagi.com/", "https://kagi.com/search?q={}";
    "m", "Mojeek", "https://www.mojeek.com/", "https://www.mojeek.com/search?q={}";
    "marginalia", "Marginalia", "https://marginalia-search.com/", "https://marginalia-search.com/search?query={}";
    "mdn", "MDN", "https://developer.mozilla.org/", "https://developer.mozilla.org/en-US/search?q={}";
    "mw", "Merriam-Webster", "https://www.merriam-webster.com/", "https://www.merriam-webster.com/dictionary/{}";
    "nix", "Nix packages", "https://search.nixos.org/packages", "https://search.nixos.org/packages?query={}";
    "npm", "npm", "https://www.npmjs.com/", "https://www.npmjs.com/search?q={}";
    "osm", "OpenStreetMap", "https://www.openstreetmap.org/", "https://www.openstreetmap.org/search?query={}";
    "pubmed", "PubMed", "https://pubmed.ncbi.nlm.nih.gov/", "https://pubmed.ncbi.nlm.nih.gov/?term={}";
    "pypi", "PyPI", "https://pypi.org/", "https://pypi.org/search/?q={}";
    "q", "Qwant", "https://www.qwant.com/", "https://www.qwant.com/?q={}";
    "r", "Reddit", "https://www.reddit.com/", "https://www.reddit.com/search/?q={}";
    "rust", "Rust standard library", "https://doc.rust-lang.org/std/", "https://doc.rust-lang.org/std/?search={}";
    "so", "Stack Overflow", "https://stackoverflow.com/", "https://stackoverflow.com/search?q={}";
    "sp", "Startpage", "https://www.startpage.com/", "https://www.startpage.com/sp/search?query={}";
    "steam", "Steam", "https://store.steampowered.com/", "https://store.steampowered.com/search/?term={}";
    "w", "Wikipedia", "https://en.wikipedia.org/", "https://en.wikipedia.org/w/index.php?search={}";
    "wa", "Wolfram Alpha", "https://www.wolframalpha.com/", "https://www.wolframalpha.com/input?i={}";
    "wb", "Wayback Machine", "https://web.archive.org/", "https://web.archive.org/web/*/{}";
    "wd", "Wikidata", "https://www.wikidata.org/", "https://www.wikidata.org/w/index.php?search={}";
    "wt", "Wiktionary", "https://en.wiktionary.org/", "https://en.wiktionary.org/w/index.php?search={}";
    "yt", "YouTube", "https://www.youtube.com/", "https://www.youtube.com/results?search_query={}";
};

/// Longer names for the same shortcuts.
const ALIASES: &[(&str, &str)] = &[
    ("amazon", "a"),
    ("bing", "b"),
    ("docker", "dh"),
    ("ebay", "e"),
    ("github", "gh"),
    ("google", "g"),
    ("maps", "gm"),
    ("reddit", "r"),
    ("wiki", "w"),
    ("wikipedia", "w"),
    ("wayback", "wb"),
    ("youtube", "yt"),
    ("duckduckgo", "ddg"),
    ("d", "ddg"),
];

fn find(key: &str) -> Option<&'static Shortcut> {
    let key = key.to_lowercase();
    let key = ALIASES.iter().find(|(a, _)| *a == key).map_or(key.as_str(), |(_, k)| k);
    ALL.iter().find(|s| s.key == key)
}

/// The address to open if a search holds a shortcut we know, at its start or its end.
pub fn target(search: &str) -> Option<String> {
    let words: Vec<&str> = search.split_whitespace().collect();
    let last = words.len().checked_sub(1)?;
    let (at, shortcut) = [0, last].into_iter().find_map(|i| Some((i, find(words[i].strip_prefix('!')?)?)))?;
    let rest: Vec<&str> = words.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, w)| *w).collect();
    if rest.is_empty() {
        return Some(shortcut.home.to_string());
    }
    Some(shortcut.search.replace("{}", &encode(&rest.join(" "))))
}

/// Encodes text for any part of an address.
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_the_other_search() {
        let want = Some("https://en.wikipedia.org/w/index.php?search=clove%20tree".to_string());
        assert_eq!(target("!w clove tree"), want);
        assert_eq!(target("clove tree !W"), want);
        assert_eq!(target("!wiki clove tree"), want);
        assert_eq!(target("!gh").as_deref(), Some("https://github.com/"));
    }

    #[test]
    fn other_exclamation_marks_are_searched() {
        for s in ["", "hello!", "!nosuch thing", "what !w is this", "!"] {
            assert_eq!(target(s), None, "{s}");
        }
    }

    #[test]
    fn a_search_cannot_leave_its_place() {
        assert_eq!(target("!g a&b=c#d").unwrap(), "https://www.google.com/search?q=a%26b%3Dc%23d");
    }

    #[test]
    fn the_list_is_sound() {
        for s in ALL {
            assert_eq!(s.search.matches("{}").count(), 1, "{}", s.key);
            assert!(s.search.starts_with("https://") && s.home.starts_with("https://"));
            assert_eq!(ALL.iter().filter(|o| o.key == s.key).count(), 1, "{}", s.key);
        }
        for (alias, key) in ALIASES {
            assert!(ALL.iter().any(|s| s.key == *key) && !ALL.iter().any(|s| s.key == *alias));
        }
    }
}
