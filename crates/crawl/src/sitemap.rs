//! Finds page addresses in sitemaps.

/// Addresses in a sitemap, and whether they lead to more sitemaps.
pub fn parse(xml: &str, limit: usize) -> (Vec<String>, bool) {
    let is_index = xml.contains("<sitemapindex");
    let mut found = Vec::new();
    let mut rest = xml;
    while found.len() < limit {
        let Some(start) = rest.find("<loc>") else { break };
        rest = &rest[start + 5..];
        let Some(end) = rest.find("</loc>") else { break };
        let text = rest[..end].trim();
        let text = text.strip_prefix("<![CDATA[").and_then(|t| t.strip_suffix("]]>")).unwrap_or(text);
        found.push(text.trim().replace("&amp;", "&"));
        rest = &rest[end..];
    }
    if found.is_empty() && !xml.trim_start().starts_with('<') {
        // The plain text form: one address on each line.
        found = xml.lines().map(str::trim).filter(|l| l.starts_with("http")).take(limit).map(String::from).collect();
    }
    (found, is_index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_forms() {
        let (urls, index) = parse(
            "<urlset><url><loc> https://a.com/?a=1&amp;b=2 </loc></url><url><loc><![CDATA[https://a.com/x]]></loc></url></urlset>",
            10,
        );
        assert_eq!(
            (urls.len(), urls[0].as_str(), urls[1].as_str(), index),
            (2, "https://a.com/?a=1&b=2", "https://a.com/x", false)
        );
        assert!(parse("<sitemapindex><sitemap><loc>https://a.com/1.xml</loc></sitemap></sitemapindex>", 10).1);
        assert_eq!(parse("https://a.com/1\nhttps://a.com/2\n", 1).0.len(), 1);
        assert!(parse("<loc>never closed", 5).0.is_empty());
    }
}
