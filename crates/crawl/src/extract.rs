//! Reads the useful parts out of a page.

use clove_core::{
    address, day,
    page::{Link, Page, Person, Signals},
};
use scraper::{ElementRef, Html, Node, Selector};
use std::sync::LazyLock;
use url::Url;

const MAX_BODY: usize = 60_000;
const MAX_LINKS: usize = 600;
const MAX_HEADINGS: usize = 40;

/// Parts that are around the text, not in it.
const SKIP: &[&str] = &[
    "script", "style", "noscript", "template", "svg", "canvas", "iframe", "object", "select", "button", "form", "nav",
    "footer", "aside", "dialog", "head", "video", "audio", "math",
];
const SKIP_ROLES: &[&str] = &["navigation", "banner", "contentinfo", "search", "complementary", "dialog", "menu"];
const BLOCKS: &[&str] = &[
    "p",
    "div",
    "br",
    "li",
    "ul",
    "ol",
    "tr",
    "td",
    "th",
    "table",
    "section",
    "article",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "pre",
    "blockquote",
    "dd",
    "dt",
    "figcaption",
    "main",
    "header",
    "hr",
];
/// Parts of the names of scripts that show ads or follow people.
const TRACKERS: &[&str] = &[
    "googletagmanager.",
    "google-analytics.",
    "googlesyndication.",
    "doubleclick.",
    "facebook.net",
    "hotjar.",
    "criteo.",
    "taboola.",
    "outbrain.",
    "scorecardresearch.",
    "segment.com",
    "mixpanel.",
    "amazon-adsystem.",
    "adnxs.",
    "quantserve.",
    "clarity.ms",
    "pubmatic.",
    "rubiconproject.",
    "chartbeat.",
    "optimizely.",
];

/// What a page says about how it may be used.
#[derive(Debug)]
pub struct Extracted {
    pub page: Page,
    /// The page asks to stay out of search engines.
    pub noindex: bool,
    /// The page asks that its links are not followed.
    pub nofollow: bool,
    /// The page says that this other address is the real one.
    pub canonical: Option<Url>,
}

fn select(css: &str) -> Selector {
    Selector::parse(css).expect("a fixed selector")
}

macro_rules! selector {
    ($css:literal) => {{
        static S: LazyLock<Selector> = LazyLock::new(|| select($css));
        &*S
    }};
}

/// The icons that a page names, the most fitting first: at least 32 pixels, but not much more.
pub fn icons(html: &str, url: &Url) -> Vec<Url> {
    let doc = Html::parse_document(shallow(html));
    let base = doc.select(selector!("base[href]")).next().and_then(|b| url.join(b.attr("href")?).ok());
    let base = base.as_ref().unwrap_or(url);
    let mut found: Vec<(u32, Url)> = doc
        .select(selector!("link[rel][href]"))
        .filter(|l| {
            let rel = l.attr("rel").unwrap_or("").to_lowercase();
            rel.split_whitespace().any(|r| matches!(r, "icon" | "apple-touch-icon"))
        })
        .filter_map(|l| {
            let to = base.join(l.attr("href")?).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
            let kind = l.attr("type").unwrap_or("");
            if kind.contains("svg") || to.path().ends_with(".svg") {
                return None;
            }
            let size = l.attr("sizes").and_then(|s| s.to_lowercase().split('x').next()?.parse::<u32>().ok());
            Some((size.map_or(500, |s| if s >= 32 { s } else { 2000 - s }), to))
        })
        .collect();
    found.sort_by_key(|f| f.0);
    found.dedup_by(|a, b| a.1 == b.1);
    found.into_iter().map(|f| f.1).collect()
}

/// `robots_header` is the `X-Robots-Tag` header, or empty.
pub fn extract(html: &str, url: &Url, robots_header: &str, agent: &str) -> Extracted {
    let html = shallow(html);
    let doc = Html::parse_document(html);
    let base = doc
        .select(selector!("base[href]"))
        .next()
        .and_then(|b| url.join(b.attr("href")?).ok())
        .unwrap_or_else(|| url.clone());

    let (mut noindex, mut nofollow) = (false, false);
    let mut directives = vec![robots_header.to_lowercase()];
    let mut meta = Meta::default();
    for tag in doc.select(selector!("meta[content]")) {
        let content = tag.attr("content").unwrap_or("").trim();
        let name = tag.attr("name").or(tag.attr("property")).or(tag.attr("itemprop")).unwrap_or("").to_lowercase();
        match name.as_str() {
            "robots" => directives.push(content.to_lowercase()),
            n if n == agent.to_lowercase() => directives.push(content.to_lowercase()),
            "description" => meta.description = content.to_string(),
            "og:description" => meta.og_description = content.to_string(),
            "og:title" => meta.og_title = content.to_string(),
            "article:published_time" | "datepublished" | "date" | "dc.date" | "citation_publication_date" => {
                meta.published = meta.published.or_else(|| day::from_timestamp(&content.replace('/', "-")));
            }
            "rating" => {
                let c = content.to_lowercase();
                meta.adult |= matches!(c.as_str(), "adult" | "mature") || c.starts_with("rta-5042");
            }
            _ => {}
        }
    }
    for d in directives.iter().flat_map(|d| d.split([',', ' '])) {
        noindex |= matches!(d.trim(), "noindex" | "none");
        nofollow |= matches!(d.trim(), "nofollow" | "none");
    }

    let first_text = |s: &Selector| doc.select(s).map(|e| tidy(&e.text().collect::<String>())).find(|t| !t.is_empty());
    let title = first_text(selector!("head title"))
        .or_else(|| Some(tidy(&meta.og_title)).filter(|t| !t.is_empty()))
        .or_else(|| first_text(selector!("h1")))
        .unwrap_or_default();
    let headings = doc
        .select(selector!("h1, h2, h3"))
        .map(|h| cut(&tidy(&h.text().collect::<String>()), 200))
        .filter(|h| !h.is_empty())
        .take(MAX_HEADINGS)
        .collect();

    // Prefer the part that the page marks as its main content, if there is enough in it.
    let (mut body, mut link_share) = (String::new(), 0.0);
    for area in [selector!("main, [role=main]"), selector!("article"), selector!("body")] {
        if let Some((text, share)) = doc.select(area).map(main_text).max_by_key(|(t, _)| t.len()) {
            (body, link_share) = (text, share);
            if body.len() >= 400 {
                break;
            }
        }
    }

    let mut links = Vec::new();
    for a in doc.select(selector!("a[href]")).take(MAX_LINKS * 3) {
        let Some(target) = a.attr("href").and_then(|h| address::join(&base, h)) else { continue };
        if target == *url || links.len() == MAX_LINKS {
            continue;
        }
        let rel = a.attr("rel").unwrap_or("").to_lowercase();
        let mut text = tidy(&a.text().collect::<String>());
        if text.is_empty() {
            text = a.select(selector!("img[alt]")).next().and_then(|i| i.attr("alt")).map(tidy).unwrap_or_default();
        }
        links.push(Link {
            url: target.into(),
            text: cut(&text, 120),
            nofollow: nofollow || ["nofollow", "ugc", "sponsored"].iter().any(|r| rel.contains(r)),
        });
    }

    let host_site = address::site(url.host_str().unwrap_or("")).to_string();
    let mut signals = Signals { link_share, adult: meta.adult, ..Signals::default() };
    for script in doc.select(selector!("script[src]")) {
        let Some(src) = script.attr("src").and_then(|s| base.join(s).ok()) else { continue };
        let host = src.host_str().unwrap_or("");
        if address::site(host) != host_site {
            signals.foreign_scripts += 1;
            signals.trackers += u32::from(TRACKERS.iter().any(|t| host.contains(t)));
        }
    }

    let published = meta.published.or_else(|| json_date(html)).or_else(|| {
        let t = doc.select(selector!("article time[datetime], time[pubdate]")).next()?;
        day::from_timestamp(t.attr("datetime")?)
    });
    let canonical = doc
        .select(selector!("link[rel=canonical][href]"))
        .next()
        .and_then(|l| address::join(&base, l.attr("href")?))
        // A page may only speak for its own site.
        .filter(|c| address::site(c.host_str().unwrap_or("")) == host_site);

    let person = Some(url).filter(|u| u.path() == "/" && u.query().is_none()).and_then(|u| owner(&doc, u));
    let declared = doc.root_element().attr("lang").unwrap_or("").get(..2).unwrap_or("").to_lowercase();
    let lang = language(&format!("{title}. {body}"), &declared);
    let description = if meta.description.is_empty() { meta.og_description } else { meta.description };
    Extracted {
        page: Page {
            url: url.to_string(),
            title: cut(&title, 300),
            description: cut(&tidy(&description), 500),
            headings,
            body,
            lang,
            published,
            fetched: 0,
            links,
            signals,
            gone: false,
            closed: false,
            names: Vec::new(),
            mentions: 0,
            person,
        },
        noindex,
        nofollow,
        canonical,
    }
}

/// The person whose site this is, from the data for machines (schema.org) on its front page. A page about
/// several people is not the site of one of them.
fn owner(doc: &Html, url: &Url) -> Option<Person> {
    use serde_json::Value;
    fn all(value: &Value, out: &mut Vec<Value>) {
        match value {
            Value::Array(list) => list.iter().for_each(|v| all(v, out)),
            Value::Object(o) => {
                let kind = o.get("@type");
                let is = |v: &Value| v.as_str() == Some("Person");
                if kind.is_some_and(|k| is(k) || k.as_array().is_some_and(|l| l.iter().any(is))) {
                    out.push(value.clone());
                }
                // Only what the page itself is about, not the author of some article on it.
                for key in ["@graph", "mainEntity"] {
                    if let Some(inside) = o.get(key) {
                        all(inside, out);
                    }
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for script in doc.select(selector!("script[type='application/ld+json']")) {
        if let Ok(value) = serde_json::from_str(&script.text().collect::<String>()) {
            all(&value, &mut found);
        }
    }
    let text = |v: &Value, key: &str, max: usize| cut(&tidy(v.get(key).and_then(Value::as_str).unwrap_or("")), max);
    let [one] = found.as_slice() else { return None };
    let name = text(one, "name", 80);
    let site = |u: &Url| address::site(u.host_str().unwrap_or("")).to_string();
    let elsewhere =
        one.get("url").and_then(Value::as_str).and_then(|u| Url::parse(u).ok()).is_some_and(|u| site(&u) != site(url));
    if name.is_empty() || elsewhere {
        return None;
    }
    let list = |key: &str| -> Vec<&str> {
        match one.get(key) {
            Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
            Some(Value::String(text)) => vec![text],
            _ => Vec::new(),
        }
    };
    let also = list("alternateName").into_iter().map(|n| cut(&tidy(n), 80)).filter(|n| !n.is_empty()).take(8).collect();
    let mut links: Vec<String> = Vec::new();
    for link in list("sameAs").into_iter().filter_map(address::clean).map(String::from) {
        if links.len() < 8 && !links.contains(&link) {
            links.push(link);
        }
    }
    Some(Person { name, also, work: text(one, "jobTitle", 100), text: text(one, "description", 500), links })
}

/// True for the pages that servers show to machines in place of the real one.
pub fn is_gate(page: &Page) -> bool {
    const TITLES: &[&str] = &[
        "just a moment",
        "client challenge",
        "attention required",
        "access denied",
        "are you a robot",
        "403 forbidden",
        "404 not found",
        "page not found",
        "security check",
        "robot check",
        "please wait",
        "verifying your",
        "ddos-guard",
        "making sure you're not a bot",
        "checking your browser",
        "pardon our interruption",
    ];
    let title = page.title.to_lowercase();
    // Long pages with such a title are about the subject.
    page.body.len() < 1500 && TITLES.iter().any(|t| title.starts_with(t))
}

#[derive(Default)]
struct Meta {
    description: String,
    og_description: String,
    og_title: String,
    published: Option<i64>,
    adult: bool,
}

/// The text of a part of the page and the share of it that is inside links. Goes through the
/// tree without recursion, because a page can nest its tags a hundred thousand deep.
fn main_text(root: ElementRef) -> (String, f32) {
    use ego_tree::iter::Edge;
    let mut out = String::new();
    let (mut skipping, mut in_link) = (0u32, 0u32);
    let (mut total, mut linked) = (0usize, 0usize);
    for edge in root.traverse() {
        let (node, open) = match edge {
            Edge::Open(n) => (n, true),
            Edge::Close(n) => (n, false),
        };
        match node.value() {
            Node::Element(e) => {
                let step = |n: &mut u32| if open { *n += 1 } else { *n = n.saturating_sub(1) };
                let hidden = e.attr("hidden").is_some()
                    || e.attr("aria-hidden") == Some("true")
                    || e.attr("role").is_some_and(|r| SKIP_ROLES.contains(&r))
                    || e.attr("style").is_some_and(|s| s.replace(' ', "").contains("display:none"));
                if node.id() != root.id() && (hidden || SKIP.contains(&e.name())) {
                    step(&mut skipping);
                }
                if e.name() == "a" {
                    step(&mut in_link);
                }
                if BLOCKS.contains(&e.name()) {
                    out.push('\n');
                }
            }
            Node::Text(t) if open && skipping == 0 => {
                total += t.trim().len();
                linked += if in_link > 0 { t.trim().len() } else { 0 };
                if out.len() < MAX_BODY {
                    out.push_str(t);
                }
            }
            _ => {}
        }
    }
    let text: Vec<String> = out.lines().map(tidy).filter(|l| !l.is_empty()).collect();
    let share = if total == 0 { 0.0 } else { linked as f32 / total as f32 };
    (cut(&text.join("\n"), MAX_BODY), share)
}

/// Cuts a page off where its tags are nested absurdly deep. The time to read such a page grows
/// with the square of its depth, so a hostile page could keep a worker busy for hours.
fn shallow(html: &str) -> &str {
    const DEEPEST: usize = 600;
    // Tags that people often leave open, or that never close.
    const OPEN: &[&[u8]] = &[
        b"p", b"li", b"br", b"hr", b"img", b"input", b"meta", b"link", b"td", b"th", b"tr", b"dt", b"dd", b"option",
        b"source", b"wbr", b"col", b"area", b"base", b"embed", b"param", b"track", b"path", b"tbody", b"thead", b"use",
        b"circle", b"rect", b"line", b"polygon", b"stop", b"ellipse", b"image",
    ];
    let bytes = html.as_bytes();
    let mut depth = 0usize;
    for at in memchr::memchr_iter(b'<', bytes) {
        let rest = &bytes[at + 1..];
        let closing = rest.first() == Some(&b'/');
        let name = &rest[usize::from(closing)..];
        let length = name.iter().take(12).take_while(|b| b.is_ascii_alphanumeric()).count();
        let name = &name[..length];
        if name.is_empty() || OPEN.iter().any(|o| o.eq_ignore_ascii_case(name)) {
            continue;
        }
        if closing {
            depth = depth.saturating_sub(1);
        } else {
            depth += 1;
            if depth > DEEPEST {
                return &html[..at];
            }
        }
    }
    html
}

/// The date in structured data, found without reading all of it.
fn json_date(html: &str) -> Option<i64> {
    let at = html.find("\"datePublished\"")? + 15;
    let rest: String = html[at..].chars().take(40).collect();
    let value = rest.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?.to_string();
    day::from_timestamp(&value)
}

/// One space between words, none around them.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split(|c: char| c.is_whitespace() || c.is_control() || c == '\u{200b}') {
        if !word.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(word);
        }
    }
    out
}

fn cut(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

/// The language of the text itself. What the page declares only settles close calls, because
/// many pages declare English by habit.
fn language(text: &str, declared: &str) -> String {
    let sample = cut(text, 4000);
    match whatlang::detect(&sample) {
        Some(found) if found.is_reliable() => two_letters(found.lang().code()).to_string(),
        _ => declared.to_string(),
    }
}

fn two_letters(code: &str) -> &str {
    match code {
        "eng" => "en",
        "deu" => "de",
        "fra" => "fr",
        "spa" => "es",
        "por" => "pt",
        "ita" => "it",
        "nld" => "nl",
        "rus" => "ru",
        "ukr" => "uk",
        "pol" => "pl",
        "ces" => "cs",
        "slk" => "sk",
        "swe" => "sv",
        "dan" => "da",
        "nob" => "no",
        "fin" => "fi",
        "hun" => "hu",
        "ron" => "ro",
        "bul" => "bg",
        "ell" => "el",
        "tur" => "tr",
        "ara" => "ar",
        "heb" => "he",
        "pes" => "fa",
        "hin" => "hi",
        "ben" => "bn",
        "tam" => "ta",
        "tel" => "te",
        "mar" => "mr",
        "guj" => "gu",
        "kan" => "kn",
        "mal" => "ml",
        "pan" => "pa",
        "urd" => "ur",
        "cmn" => "zh",
        "jpn" => "ja",
        "kor" => "ko",
        "vie" => "vi",
        "tha" => "th",
        "ind" => "id",
        "cat" => "ca",
        "hrv" => "hr",
        "srp" => "sr",
        "slv" => "sl",
        "lit" => "lt",
        "lav" => "lv",
        "est" => "et",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn x(html: &str) -> Extracted {
        extract(html, &Url::parse("https://www.a.com/dir/page").unwrap(), "", "clovebot")
    }

    const LONG: &str = "The clove tree is an evergreen that grows up to twelve metres tall, with large leaves and crimson flowers grouped in clusters at the ends of its branches. ";

    #[test]
    fn icons_of_a_page() {
        let url = Url::parse("https://a.org/x/").unwrap();
        let html = r#"<head><link rel="shortcut icon" href="/16.png" sizes="16x16"><link rel="icon" href="i.svg">
            <link rel="apple-touch-icon" sizes="180x180" href="//cdn.org/180.png"><link rel="icon" sizes="48x48" href="48.png">
            <link rel="stylesheet" href="s.css"><link rel="icon" href="data:image/png;base64,AA"></head>"#;
        let all: Vec<String> = icons(html, &url).into_iter().map(String::from).collect();
        assert_eq!(all, ["https://a.org/x/48.png", "https://cdn.org/180.png", "https://a.org/16.png"]);
    }

    #[test]
    fn keeps_the_text_and_drops_the_frame() {
        let e = x(&format!(
            "<html><head><title> Clove \n tree </title><meta name=description content='About cloves'></head><body>
             <nav>Home Shop</nav><main><h1>Cloves</h1><p>{}</p><script>var x</script><p hidden>secret</p></main>
             <footer>Copyright</footer></body></html>",
            LONG.repeat(4)
        ));
        assert_eq!(e.page.title, "Clove tree");
        assert_eq!(e.page.description, "About cloves");
        assert_eq!(e.page.headings, ["Cloves"]);
        assert_eq!(e.page.lang, "en");
        for gone in ["Home", "Copyright", "var x", "secret"] {
            assert!(!e.page.body.contains(gone), "{gone}");
        }
        assert!(e.page.body.starts_with("Cloves\nThe clove tree"));
    }

    #[test]
    fn a_thin_main_part_is_not_trusted() {
        let e = x(&format!("<main>Hi</main><div>{}</div>", LONG.repeat(4)));
        assert!(e.page.body.contains("evergreen"));
    }

    #[test]
    fn wishes_of_the_page_are_kept() {
        assert!(x("<meta name=robots content='NOINDEX, follow'>").noindex);
        let e = x("<meta name=clovebot content=none>");
        assert!(e.noindex && e.nofollow);
        assert!(!x("<meta name=otherbot content=noindex>").noindex);
        assert!(extract("", &Url::parse("https://a.com").unwrap(), "noindex", "c").noindex);
    }

    #[test]
    fn links() {
        let e = x("<base href='/b/'><a href=c?utm_source=x>Next <b>page</b></a><a href='#top'>t</a>
                   <a rel='nofollow ugc' href='https://z.org'><img alt='Zed'></a><a href='javascript:x()'>j</a>");
        let got: Vec<_> = e.page.links.iter().map(|l| (l.url.as_str(), l.text.as_str(), l.nofollow)).collect();
        assert_eq!(got[0], ("https://www.a.com/b/c", "Next page", false));
        assert_eq!(got.last().unwrap(), &("https://z.org/", "Zed", true));
    }

    #[test]
    fn canonical_only_inside_the_site() {
        assert_eq!(x("<link rel=canonical href='/real'>").canonical.unwrap().as_str(), "https://www.a.com/real");
        assert!(x("<link rel=canonical href='https://bank.com/'>").canonical.is_none());
    }

    #[test]
    fn whose_site_it_is() {
        let at = |address: &str, data: &str| {
            let html = format!("<script type='application/ld+json'>{data}</script><p>Hello");
            extract(&html, &Url::parse(address).unwrap(), "", "bot").page.person
        };
        let ann = r#"{"@type":"Person","name":" Ann  Clove ","alternateName":["Ann","ann04"],"jobTitle":"Cook","description":"Cooks.","url":"https://ann.example",
            "sameAs":["https://github.com/ann","javascript:alert(1)","https://github.com/ann"]}"#;
        let person = at("https://www.ann.example/", ann).unwrap();
        assert_eq!((person.name.as_str(), person.work.as_str(), person.text.as_str()), ("Ann Clove", "Cook", "Cooks."));
        assert_eq!(person.links, ["https://github.com/ann"]);
        assert_eq!(person.also, ["Ann", "ann04"]);
        assert!(at("https://ann.example/", &format!(r#"{{"@graph":[{{"@type":"WebSite"}},{ann}]}}"#)).is_some());
        // Not on other pages, not for another site, and not if there are several.
        assert_eq!(at("https://ann.example/blog", ann), None);
        assert_eq!(at("https://bob.example/", ann), None);
        assert_eq!(at("https://ann.example/", &format!("[{ann},{ann}]")), None);
        assert_eq!(at("https://ann.example/", r#"{"@type":"Article","author":{"@type":"Person","name":"Ann"}}"#), None);
        assert_eq!(at("https://ann.example/", "{ no data"), None);
    }

    #[test]
    fn gates_are_not_pages() {
        assert!(is_gate(&x("<title>Just a moment...</title><p>Checking").page));
        assert!(!is_gate(&x(&format!("<title>Access denied: a history of locks</title><p>{}", LONG.repeat(20))).page));
    }

    #[test]
    fn dates_and_signals() {
        let e = x("<script src='https://www.googletagmanager.com/x.js'></script><script src='/own.js'></script>
                   <script type='application/ld+json'>{\"datePublished\": \"2024-05-17T10:00\"}</script>
                   <meta name=rating content=adult>");
        assert_eq!(e.page.published, day::parse_day("2024-05-17"));
        assert_eq!((e.page.signals.foreign_scripts, e.page.signals.trackers), (1, 1));
        assert!(e.page.signals.adult);
    }

    #[test]
    fn very_deep_pages_do_not_crash_or_take_long() {
        let started = std::time::Instant::now();
        let e = x(&format!("<p>shallow</p>{}deep{}", "<div>".repeat(500_000), "</div>".repeat(500_000)));
        assert!(e.page.body.contains("shallow"));
        assert!(started.elapsed().as_secs() < 2);
    }

    #[test]
    fn long_flat_pages_are_whole() {
        let e = x(&format!("{}<div>the end</div>", "<div><p>a<li>b<br></div>".repeat(3000)));
        assert!(e.page.body.ends_with("the end"));
    }
}
