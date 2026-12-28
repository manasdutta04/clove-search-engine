//! Finds link farms: thousands of throwaway sites of one page, which link to nothing but each other.
//!
//! The rule only looks at the shape of the links, never at the language or the topic. A page is a
//! part of a farm if it has no links to pages of its own site, if it links to many others, and if
//! most of those that we know look just the same. A normal list of links fails the last part,
//! because the sites on it have pages of their own.

use crate::build::hash;
use clove_core::{address, page::Page};
use std::collections::HashSet;
use url::Url;

/// Fewer other sites than this are no farm.
const LEAST: usize = 15;

/// What counts about a page that looks like a part of a farm.
pub struct Suspect {
    pub key: u64,
    site: u64,
    others: Vec<u64>,
}

pub fn site_of(url: &Url) -> u64 {
    hash(address::site(url.host_str().unwrap_or("")))
}

/// Only pages with the shape of a farm. Most pages have links inside their site.
pub fn suspect(page: &Page, url: &Url, key: u64) -> Option<Suspect> {
    if page.links.len() < LEAST {
        return None;
    }
    let site = site_of(url);
    let mut others = HashSet::new();
    for link in &page.links {
        let Some(to) = address::clean(&link.url) else { continue };
        if site_of(&to) != site {
            others.insert(site_of(&to));
        } else if address::same_page_key(&to) != address::same_page_key(url) {
            return None;
        }
    }
    // Many links to each of a few sites are something else, such as a menu of one company.
    let enough = others.len() >= LEAST && others.len() * 5 >= page.links.len() * 4;
    enough.then(|| Suspect { key, site, others: others.into_iter().collect() })
}

/// The pages that are parts of a farm. `known` are all sites that have a page.
pub fn farms(suspects: &[Suspect], known: &HashSet<u64>) -> HashSet<u64> {
    let alike: HashSet<u64> = suspects.iter().map(|s| s.site).collect();
    suspects
        .iter()
        .filter(|s| {
            let seen = s.others.iter().filter(|o| known.contains(o)).count();
            let same = s.others.iter().filter(|o| alike.contains(o)).count();
            same >= 3 && same * 2 > seen
        })
        .map(|s| s.key)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use clove_core::page::Link;

    fn look(url: &str, links: Vec<String>) -> (u64, u64, Option<Suspect>) {
        let page = Page {
            url: url.into(),
            links: links.into_iter().map(|url| Link { url, text: "x".into(), nofollow: false }).collect(),
            ..Page::default()
        };
        let url = Url::parse(url).unwrap();
        let key = hash(url.as_str());
        (key, site_of(&url), suspect(&page, &url, key))
    }

    #[test]
    fn only_sites_that_link_to_each_other_and_nothing_else() {
        let mut all = Vec::new();
        for n in 0..40 {
            all.push(look(
                &format!("http://a.farm{n}.top/"),
                (0..20).map(|m| format!("http://b.farm{}.top/", (n + m + 1) % 40)).collect(),
            ));
        }
        // Normal sites, with pages of their own.
        for n in 0..40 {
            all.push(look(
                &format!("https://site{n}.org/"),
                (0..20).map(|m| format!("https://site{n}.org/{m}")).collect(),
            ));
        }
        // A page with a list of good sites, and nothing else on it.
        let list = look("https://list.org/", (0..30).map(|n| format!("https://site{n}.org/")).collect());
        assert!(list.2.is_some());
        let honest = list.0;
        all.push(list);
        let known = all.iter().map(|a| a.1).collect();
        let suspects: Vec<Suspect> = all.into_iter().filter_map(|a| a.2).collect();
        let found = farms(&suspects, &known);
        assert_eq!(found.len(), 40);
        assert!(!found.contains(&honest));
    }
}
