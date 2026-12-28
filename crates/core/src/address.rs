//! Cleans web addresses, so that one page has one address.

use url::Url;

/// Parameters that only follow people around and never change the page.
const TRACKING: &[&str] = &[
    "fbclid",
    "gclid",
    "gclsrc",
    "dclid",
    "gbraid",
    "wbraid",
    "msclkid",
    "yclid",
    "twclid",
    "ttclid",
    "igshid",
    "igsh",
    "mc_cid",
    "mc_eid",
    "mkt_tok",
    "_hsenc",
    "_hsmi",
    "vero_id",
    "oly_anon_id",
    "oly_enc_id",
    "_openstat",
    "wickedid",
    "srsltid",
    "ref_src",
    "ref_url",
    "phpsessid",
    "jsessionid",
    "sid",
    "_ga",
    "_gl",
];

fn is_tracking(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.starts_with("utm_") || name.starts_with("pk_") || TRACKING.contains(&name.as_str())
}

/// Longest address we keep. Longer ones are nearly always traps.
pub const MAX_LEN: usize = 1024;

/// The clean form of an address, or `None` if it is not a web page we would visit.
pub fn clean(raw: &str) -> Option<Url> {
    clean_url(Url::parse(raw.trim()).ok()?)
}

/// Like [`clean`], for a link found on the page `base`.
pub fn join(base: &Url, link: &str) -> Option<Url> {
    clean_url(base.join(link.trim()).ok()?)
}

fn clean_url(mut url: Url) -> Option<Url> {
    if !matches!(url.scheme(), "http" | "https") || url.host_str()?.is_empty() {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    url.set_fragment(None);
    if let Some(host) = url.host_str().and_then(|h| h.strip_suffix('.')) {
        let host = host.to_string();
        url.set_host(Some(&host)).ok()?;
    }
    if url.query().is_some() {
        // Work on the raw text, so that the encoding of what we keep does not change.
        let kept: Vec<&str> = url
            .query()
            .unwrap_or("")
            .split('&')
            .filter(|p| !p.is_empty() && !is_tracking(p.split('=').next().unwrap_or("")))
            .collect();
        let query = kept.join("&");
        url.set_query((!query.is_empty()).then_some(query.as_str()));
    }
    (url.as_str().len() <= MAX_LEN).then_some(url)
}

/// A key that is equal for addresses that nearly always show the same page:
/// with and without `www.`, `https` or a slash at the end.
pub fn same_page_key(url: &Url) -> String {
    let host = url.host_str().unwrap_or("");
    let host = host.strip_prefix("www.").unwrap_or(host);
    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    let mut path = url.path().trim_end_matches('/');
    for index in ["/index.html", "/index.htm", "/index.php"] {
        path = path.strip_suffix(index).unwrap_or(path);
    }
    let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
    format!("{host}{port}{path}{query}")
}

/// The part of a host that one owner registered: `bbc.co.uk` for `news.bbc.co.uk`.
pub fn site(host: &str) -> &str {
    if host.parse::<std::net::IpAddr>().is_ok() {
        return host;
    }
    psl::domain_str(host).unwrap_or(host)
}

/// How an address is shown in results: `example.org › guide › start`.
pub fn breadcrumb(url: &Url) -> String {
    let host = url.host_str().unwrap_or("");
    let mut out = host.strip_prefix("www.").unwrap_or(host).to_string();
    for part in url.path().split('/').filter(|p| !p.is_empty()).take(4) {
        out.push_str(" › ");
        out.push_str(&decode(part));
    }
    out
}

/// Decodes `%20` and friends, but keeps characters that could mislead people.
fn decode(part: &str) -> String {
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex =
            (bytes[i] == b'%').then(|| part.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        match hex {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    match String::from_utf8(out) {
        Ok(s) if !s.chars().any(|c| c.is_control() || is_direction_mark(c)) => s,
        _ => part.to_string(),
    }
}

fn is_direction_mark(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: &str) -> String {
        clean(s).map(|u| u.to_string()).unwrap_or_default()
    }

    #[test]
    fn removes_tracking_and_fragments() {
        assert_eq!(c("https://A.com/x?utm_source=n&id=4&fbclid=z#top"), "https://a.com/x?id=4");
        assert_eq!(c("https://a.com/x?gclid=1"), "https://a.com/x");
    }

    #[test]
    fn keeps_the_encoding_of_real_parameters() {
        assert_eq!(c("https://a.com/?q=a%2Bb&x=%E2%82%AC"), "https://a.com/?q=a%2Bb&x=%E2%82%AC");
    }

    #[test]
    fn refuses_what_is_not_a_public_page() {
        for bad in ["ftp://a.com/", "javascript:alert(1)", "mailto:a@b.c", "https://u:p@a.com/", "nope"] {
            assert_eq!(c(bad), "", "{bad}");
        }
        assert_eq!(c(&format!("https://a.com/{}", "x".repeat(2000))), "");
    }

    #[test]
    fn joins_relative_links() {
        let base = Url::parse("https://a.com/b/c").unwrap();
        assert_eq!(join(&base, "../d#x").unwrap().as_str(), "https://a.com/d");
        assert!(join(&base, "tel:123").is_none());
    }

    #[test]
    fn one_page_one_key() {
        let key = |s: &str| same_page_key(&Url::parse(s).unwrap());
        assert_eq!(key("http://www.a.com/x/"), key("https://a.com/x"));
        assert_eq!(key("https://a.com/index.html"), key("https://a.com"));
        assert_ne!(key("https://a.com/x?p=1"), key("https://a.com/x?p=2"));
    }

    #[test]
    fn finds_the_registered_site() {
        assert_eq!(site("news.bbc.co.uk"), "bbc.co.uk");
        assert_eq!(site("alice.github.io"), "alice.github.io");
        assert_eq!(site("127.0.0.1"), "127.0.0.1");
    }

    #[test]
    fn breadcrumbs_are_readable_and_safe() {
        let b = |s: &str| breadcrumb(&Url::parse(s).unwrap());
        assert_eq!(b("https://www.a.com/wiki/Caf%C3%A9"), "a.com › wiki › Café");
        assert!(!b("https://a.com/%E2%80%AEgpj").contains('\u{202e}'));
    }
}
