//! Reads robots.txt, as described in RFC 9309.

/// What a site allows our crawler to do.
#[derive(Debug, Clone, Default)]
pub struct Robots {
    rules: Vec<(bool, String)>,
    /// Seconds the site wants between two visits.
    pub delay: Option<f32>,
    pub sitemaps: Vec<String>,
    all_closed: bool,
}

/// The standard says to read at least 500 KiB.
pub const MAX_BYTES: usize = 512 * 1024;

impl Robots {
    /// For a site that has no robots.txt.
    pub fn open() -> Robots {
        Robots::default()
    }

    /// For a site whose robots.txt cannot be read because its server is failing.
    pub fn closed() -> Robots {
        Robots { all_closed: true, ..Robots::default() }
    }

    /// `agent` is the name of the crawler, without a version.
    pub fn parse(text: &str, agent: &str) -> Robots {
        let agent = agent.to_ascii_lowercase();
        let mut ours = Robots::default();
        let mut everyone = Robots::default();
        let mut found_ours = false;
        let mut sitemaps = Vec::new();
        // A group is one or more user-agent lines, then rules.
        let (mut for_us, mut for_all, mut in_rules) = (false, false, false);
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.split('#').next().unwrap_or("");
            let Some((key, value)) = line.split_once(':') else { continue };
            let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
            match key.as_str() {
                "user-agent" => {
                    if in_rules {
                        (for_us, for_all, in_rules) = (false, false, false);
                    }
                    let name = value.to_ascii_lowercase();
                    if name == "*" {
                        for_all = true;
                    } else if name.split(['/', ' ']).next() == Some(agent.as_str()) {
                        for_us = true;
                        found_ours = true;
                    }
                }
                "sitemap" => {
                    if sitemaps.len() < 50 {
                        sitemaps.push(value.to_string());
                    }
                }
                "allow" | "disallow" | "crawl-delay" => {
                    in_rules = true;
                    for (applies, group) in [(for_us, &mut ours), (for_all, &mut everyone)] {
                        if !applies {
                            continue;
                        }
                        if key == "crawl-delay" {
                            group.delay = value.parse().ok().filter(|d: &f32| d.is_finite() && *d >= 0.0);
                        } else if !value.is_empty() {
                            group.rules.push((key == "allow", normal(value)));
                        }
                    }
                }
                _ => {}
            }
        }
        let mut out = if found_ours { ours } else { everyone };
        out.sitemaps = sitemaps;
        out
    }

    /// `path` is the path of the address with its query.
    pub fn allows(&self, path: &str) -> bool {
        if self.all_closed {
            return false;
        }
        let path = normal(path);
        // The longest rule wins. If two are equally long, allow wins.
        self.rules
            .iter()
            .filter(|(_, rule)| matches(rule.as_bytes(), path.as_bytes()))
            .max_by_key(|(allow, rule)| (rule.len(), *allow))
            .is_none_or(|(allow, _)| *allow)
    }
}

/// Makes `%7e` and `~` equal, and `%2f` and `%2F`.
fn normal(path: &str) -> String {
    let b = path.as_bytes();
    let mut out = String::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(code) = path.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            if code.is_ascii_alphanumeric() || matches!(code, b'-' | b'.' | b'_' | b'~') {
                out.push(code as char);
            } else {
                out.push_str(&format!("%{code:02X}"));
            }
            i += 3;
        } else {
            if b[i].is_ascii() {
                out.push(b[i] as char)
            } else {
                out.push_str(&format!("%{:02X}", b[i]))
            }
            i += 1;
        }
    }
    out
}

/// `*` stands for anything, `$` at the end for the end. Never takes more than
/// rule × path steps, whatever a site writes.
fn matches(rule: &[u8], path: &[u8]) -> bool {
    let (rule, whole) = match rule.strip_suffix(b"$") {
        Some(r) => (r, true),
        None => (rule, false),
    };
    let (mut r, mut p) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    loop {
        if r < rule.len() && rule[r] == b'*' {
            star = Some((r + 1, p));
            r += 1;
        } else if r == rule.len() && (!whole || p == path.len()) {
            return true;
        } else if r < rule.len() && p < path.len() && rule[r] == path[p] {
            r += 1;
            p += 1;
        } else if let Some((sr, sp)) = star.filter(|(_, sp)| *sp < path.len()) {
            star = Some((sr, sp + 1));
            r = sr;
            p = sp + 1;
        } else {
            return false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longest_rule_wins() {
        let r = Robots::parse("User-agent: *\nDisallow: /a\nAllow: /a/b\nDisallow: /*.pdf$", "clovebot");
        assert!(r.allows("/") && r.allows("/a/b/c") && r.allows("/x.pdf?y"));
        assert!(!r.allows("/a/c") && !r.allows("/x/y.pdf"));
    }

    #[test]
    fn our_own_group_replaces_the_general_one() {
        let text = "User-agent: *\nDisallow: /\n\nUser-agent: other\nUser-agent: CloveBot/1.0\nDisallow: /private\nCrawl-delay: 5";
        let r = Robots::parse(text, "CloveBot");
        assert!(r.allows("/x") && !r.allows("/private/x"));
        assert_eq!(r.delay, Some(5.0));
        assert!(!Robots::parse(text, "clove").allows("/x"));
    }

    #[test]
    fn groups_end_where_the_next_begins() {
        let r = Robots::parse("User-agent: a\nDisallow: /a\nUser-agent: b\nDisallow: /b", "b");
        assert!(r.allows("/a") && !r.allows("/b"));
    }

    #[test]
    fn empty_and_broken_files_are_open() {
        for text in ["", "Disallow", "User-agent: *\nDisallow:", "<html>Not found</html>"] {
            assert!(Robots::parse(text, "x").allows("/a"), "{text}");
        }
        assert!(!Robots::closed().allows("/"));
    }

    #[test]
    fn encodings_are_equal() {
        let r = Robots::parse("User-agent: *\nDisallow: /%7ejoe/\nDisallow: /é", "x");
        assert!(!r.allows("/~joe/a") && !r.allows("/%c3%a9"));
    }

    #[test]
    fn hostile_patterns_are_quick() {
        let r = Robots::parse(&format!("User-agent: *\nDisallow: /{}b", "*a".repeat(200)), "x");
        assert!(r.allows(&format!("/{}", "a".repeat(1000))));
    }

    #[test]
    fn sitemaps_and_comments() {
        let r = Robots::parse("Sitemap: https://a.com/s.xml # main\nUser-agent: * # all\nDisallow: /x # no", "x");
        assert_eq!(r.sitemaps, ["https://a.com/s.xml"]);
        assert!(!r.allows("/x"));
    }
}
