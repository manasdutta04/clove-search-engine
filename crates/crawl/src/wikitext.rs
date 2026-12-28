//! Makes readable text out of the source of a wiki article.

use memchr::memmem;

/// The start of the article as plain text, about `most` bytes of it.
pub fn plain(source: &str, most: usize) -> String {
    let mut out = String::new();
    let mut at = 0;
    // Once a bracket has no end, no later one of its kind is searched for again. Otherwise a broken
    // article would be read again and again.
    let mut broken = [false; 4];
    while at < source.len() && out.len() < most {
        let rest = &source[at..];
        let line_start = at == 0 || source.as_bytes()[at - 1] == b'\n';
        let first = rest.as_bytes()[0];
        if rest.starts_with("<!--") {
            at += memmem::find(rest.as_bytes(), b"-->").map_or(rest.len(), |n| n + 3);
        } else if first == b'<' && rest[1..].starts_with(|c: char| c == '/' || c.is_ascii_alphabetic()) {
            at += tag(rest, &mut broken[3]);
        } else if rest.starts_with("{{") {
            match (!broken[0]).then(|| closing(rest, "{{", "}}")).flatten() {
                Some(end) => {
                    out.push_str(&template(&rest[2..end - 2]));
                    at += end;
                }
                None => {
                    broken[0] = true;
                    at += 2;
                }
            }
        } else if line_start && rest.starts_with("{|") {
            match (!broken[1]).then(|| closing(rest, "{|", "|}")).flatten() {
                Some(end) => at += end,
                None => {
                    broken[1] = true;
                    at += 2;
                }
            }
        } else if rest.starts_with("[[") {
            match (!broken[2]).then(|| closing(rest, "[[", "]]")).flatten() {
                Some(end) => {
                    out.push_str(&link(&rest[2..end - 2]));
                    // `[[File:a.png|[http://a.org a]]]` ends one bracket later.
                    at += end + usize::from(rest[end..].starts_with(']'));
                }
                None => {
                    broken[2] = true;
                    at += 2;
                }
            }
        } else if rest.starts_with("[http") {
            let end = rest.find([']', '\n']).unwrap_or(rest.len());
            out.push_str(rest[..end].split_once(' ').map_or("", |l| l.1));
            at += (end + 1).min(rest.len());
        } else if rest.starts_with("''") {
            at += rest.len() - rest.trim_start_matches('\'').len();
        } else if line_start && matches!(first, b'=' | b'*' | b'#' | b':' | b';' | b'|' | b'!') {
            if first == b'=' {
                // Headings are no sentences, so they would only be in the way.
                at += rest.find('\n').unwrap_or(rest.len());
            } else {
                at += rest.len() - rest.trim_start_matches(['*', '#', ':', ';', '|', '!', ' ']).len();
            }
        } else if first == b'&' {
            let (text, length) = entity(rest);
            out.push_str(text);
            at += length;
        } else if rest.starts_with("__") && rest[2..].starts_with(|c: char| c.is_ascii_uppercase()) {
            at += rest[2..].find("__").map_or(2, |n| n + 4);
        } else {
            let c = rest.chars().next().unwrap_or(' ');
            out.push(c);
            at += c.len_utf8();
        }
    }
    tidy(&out)
}

/// The length of a tag, with everything in it if that is not text.
fn tag(rest: &str, broken: &mut bool) -> usize {
    let end = rest.find('>').map_or(rest.len(), |n| n + 1);
    let name: String = rest[1..].chars().take_while(char::is_ascii_alphabetic).collect::<String>().to_lowercase();
    let skipped =
        ["ref", "math", "gallery", "timeline", "syntaxhighlight", "score", "imagemap", "chem", "templatestyles"];
    if *broken || rest[..end].ends_with("/>") || !skipped.contains(&name.as_str()) {
        return end;
    }
    let close = format!("</{name}");
    match memmem::find(&rest.as_bytes()[end..], close.as_bytes()) {
        Some(n) => rest[end + n..].find('>').map_or(rest.len(), |m| end + n + m + 1),
        None => {
            *broken = true;
            end
        }
    }
}

/// Where the bracket at the start of `rest` ends, with those inside it left out.
fn closing(rest: &str, open: &str, close: &str) -> Option<usize> {
    let (bytes, open, close) = (rest.as_bytes(), open.as_bytes(), close.as_bytes());
    let (mut depth, mut at) = (0, 0);
    while at + 1 < bytes.len() {
        if bytes[at..].starts_with(open) {
            depth += 1;
            at += 2;
        } else if bytes[at..].starts_with(close) {
            depth -= 1;
            at += 2;
            if depth == 0 {
                return Some(at);
            }
        } else {
            at += 1;
        }
    }
    None
}

/// A few templates stand for words in a sentence. All others are boxes, notes and signs.
fn template(inside: &str) -> String {
    let mut parts = inside.split('|').map(str::trim);
    let name = parts.next().unwrap_or("").to_lowercase();
    let plain: Vec<&str> = parts.filter(|p| !p.contains('=') && !p.contains(['{', '[', '<'])).collect();
    match name.as_str() {
        "lang" | "langx" | "transliteration" | "transl" => {
            plain.get(1).copied().unwrap_or("").trim_matches('\'').replace("''", "")
        }
        "nowrap" | "nobold" | "nobr" | "small" | "abbr" | "em" | "strong" | "code" | "mvar" | "nihongo"
        | "nihongo foot" | "nihongo2" => plain.first().copied().unwrap_or("").trim_matches('\'').replace("''", ""),
        "convert" | "cvt" => plain.iter().take(2).copied().collect::<Vec<_>>().join(" "),
        "val" | "formatnum" | "frac" => plain.first().copied().unwrap_or("").to_string(),
        "as of" => format!("As of {}", plain.first().copied().unwrap_or("")),
        "circa" | "c." | "ca." => format!("c. {}", plain.first().copied().unwrap_or("")),
        "snd" | "spnd" | "spaced ndash" | "dash" | "ndash" => " – ".into(),
        "mdash" | "em dash" => "—".into(),
        "nbsp" | "space" | "zwsp" => " ".into(),
        "'" | "`" => "'".into(),
        _ => String::new(),
    }
}

/// The words of a link, or nothing for pictures and categories.
fn link(inside: &str) -> String {
    let (target, label) = inside.split_once('|').unwrap_or((inside, inside));
    if let Some((space, _)) = target.split_once(':') {
        let space = space.trim().to_lowercase();
        if ["file", "image", "category", "media"].contains(&space.as_str()) {
            return String::new();
        }
    }
    // Short, so that brackets inside brackets cannot go on for ever.
    if label.len() < 500 && label.contains(['{', '<', '&', '\'']) {
        return plain(label, 500);
    }
    label.to_string()
}

fn entity(rest: &str) -> (&'static str, usize) {
    const KNOWN: &[(&str, &str)] = &[
        ("&nbsp;", " "),
        ("&thinsp;", " "),
        ("&hairsp;", " "),
        ("&ndash;", "–"),
        ("&mdash;", "—"),
        ("&minus;", "−"),
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&shy;", ""),
    ];
    KNOWN.iter().find(|(name, _)| rest.starts_with(name)).map_or(("&", 1), |(name, text)| (*text, name.len()))
}

/// Removes what is left where boxes and notes stood: double spaces, empty brackets, lone commas.
fn tidy(text: &str) -> String {
    let mut lines = Vec::new();
    for line in text.lines() {
        let mut line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        loop {
            let before = line.len();
            for (from, to) in [
                ("{{", ""),
                ("}}", ""),
                ("[[", ""),
                ("]]", ""),
                ("( ", "("),
                (" )", ")"),
                ("(;", "("),
                ("(,", "("),
                (";)", ")"),
                (",)", ")"),
                (";;", ";"),
                ("; ;", ";"),
                (", ,", ","),
                ("()", ""),
                (" ,", ","),
                (" .", "."),
                ("  ", " "),
            ] {
                if line.contains(from) {
                    line = line.replace(from, to);
                }
            }
            if line.len() == before {
                break;
            }
        }
        // A line without a letter is what is left of a table or a list of signs.
        if line.chars().any(char::is_alphabetic) {
            lines.push(line);
        }
    }
    lines.join("\n")
}

/// The articles that this one links to, each once, as titles in their usual form.
pub fn links(source: &str) -> Vec<String> {
    let mut out: Vec<String> = memmem::find_iter(source.as_bytes(), b"[[")
        .filter_map(|at| {
            let inside = &source[at + 2..];
            let end = inside.bytes().position(|b| matches!(b, b']' | b'|' | b'#' | b'\n' | b'[' | b'{'))?;
            title(&inside[..end])
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// `political  philosophy` and `Political_philosophy` are the same article. Nothing for other
/// kinds of pages.
pub fn title(name: &str) -> Option<String> {
    let name = name.replace('_', " ");
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.trim_start_matches(':');
    let mut chars = name.chars();
    let first = chars.next()?;
    if let Some((space, _)) = name.split_once(':') {
        let space = space.to_lowercase();
        if [
            "file",
            "image",
            "category",
            "wikipedia",
            "wp",
            "help",
            "template",
            "portal",
            "special",
            "user",
            "s",
            "wikt",
        ]
        .contains(&space.as_str())
        {
            return None;
        }
    }
    Some(first.to_uppercase().chain(chars).collect())
}

/// What the article says about itself in a few words.
pub fn short_description(source: &str) -> String {
    let found = ["{{Short description|", "{{short description|"].iter().find_map(|t| {
        let at = memmem::find(source.as_bytes(), t.as_bytes())? + t.len();
        let end = source[at..].find("}}")?;
        Some(source[at..at + end].split('|').next().unwrap_or("").trim())
    });
    found.filter(|d| !d.eq_ignore_ascii_case("none") && !d.contains(['{', '['])).unwrap_or("").to_string()
}

/// The site that the article names as the official one.
pub fn official_site(source: &str) -> Option<String> {
    for name in ["{{official website|", "{{Official website|", "{{URL|", "{{url|"] {
        let Some(at) = memmem::find(source.as_bytes(), name.as_bytes()) else { continue };
        // A box at the top has one address in it, the site of what the article is about. Further
        // down it may be the site of anything.
        if name.to_lowercase().starts_with("{{url") && at > 12_000 {
            continue;
        }
        let inside = &source[at + name.len()..];
        let end = inside.find(['|', '}', ' ', '\n'])?;
        let address = inside[..end].trim().trim_start_matches("1=");
        if !address.contains('.') {
            continue;
        }
        return Some(if address.starts_with("http") { address.to_string() } else { format!("https://{address}") });
    }
    None
}

/// Pages that only list the articles with a name.
pub fn only_lists_names(source: &str) -> bool {
    let start = source.len().saturating_sub(600);
    let start = (start..source.len()).find(|n| source.is_char_boundary(*n)).unwrap_or(source.len());
    let end = source[start..].to_lowercase();
    ["{{disambig", "{{hndis", "{{geodis", "{{surname", "{{given name", "disambiguation}}", "{{set index"]
        .iter()
        .any(|t| end.contains(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARTICLE: &str = "{{Short description|Country in South Asia}}
{{Infobox country|name=India|website={{URL|https://www.india.gov.in/}}|map=[[File:x.svg|{{nowrap|a}}]]}}
<!-- a [[Note]] -->
'''India''', officially the '''Republic of India''',{{efn|A note with [[Links]].}}<ref name=\"a\">{{cite web|title=x}}</ref> is a country in [[South Asia]] ({{IPA|x}}; {{lang|hi|भारत}}).<ref name=\"b\" /> It has {{convert|3287263|km2|abbr=on}} of land&nbsp;&ndash; the [[List of countries|seventh largest]].
[[File:Flag.svg|thumb|The [[flag]] of India]]
{| class=wikitable
| cell || {| inner |}
|}
== History ==
* People came [http://x.org long ago].
[[Category:India]] [[history of India#Early|early]]";

    #[test]
    fn plain_text() {
        assert_eq!(
            plain(ARTICLE, 10_000),
            "India, officially the Republic of India, is a country in South Asia (भारत). It has 3287263 km2 of land – the seventh largest.\nPeople came long ago.\nearly"
        );
        assert!(plain(ARTICLE, 20).len() < 40);
    }

    #[test]
    fn brackets_inside_brackets() {
        let source = "{{nihongo|'''Anime'''|アニメ}} is [[Hand drawing|{{nowrap|''hand-drawn''}}]] art.[[File:a.png|see [http://x.org it]]]";
        assert_eq!(plain(source, 1000), "Anime is hand-drawn art.");
    }

    #[test]
    fn facts_about_an_article() {
        assert_eq!(links(ARTICLE), ["Flag", "History of India", "Links", "List of countries", "Note", "South Asia"]);
        assert_eq!(short_description(ARTICLE), "Country in South Asia");
        assert_eq!(official_site(ARTICLE).as_deref(), Some("https://www.india.gov.in/"));
        assert!(only_lists_names("'''Mercury''' may be:\n{{Disambiguation}}") && !only_lists_names(ARTICLE));
    }

    #[test]
    fn broken_articles_end_soon() {
        let started = std::time::Instant::now();
        for part in ["{{", "[[", "{|\n", "<ref>", "<!--", "''", "[http://", "&", "__A", "é{{[["] {
            plain(&part.repeat(200_000), 10_000);
            links(&part.repeat(200_000));
        }
        assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    }
}
