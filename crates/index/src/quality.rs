//! Signs of poor pages, from the page alone. The rules are the same for every site.

use crate::tokens;
use clove_core::page::Page;
use std::collections::HashMap;

pub const LITTLE_TEXT: &str = "little text";

/// From 0 (worthless) to 1 (nothing wrong), with the reasons for what was taken off.
pub fn quality(page: &Page, words: &[String]) -> (f32, Vec<&'static str>) {
    let mut score = 1.0;
    let mut reasons = Vec::new();
    let mut take = |factor: f32, reason: &'static str| {
        score *= factor;
        reasons.push(reason);
    };
    if words.len() < 40 {
        take(0.6, LITTLE_TEXT);
    }
    if page.signals.link_share > 0.7 && words.len() > 40 {
        take(0.8, "mostly links");
    }
    if page.signals.trackers >= 4 {
        take(0.85, "many ad and tracking scripts");
    } else if page.signals.trackers >= 2 {
        take(0.93, "ad and tracking scripts");
    }
    if stuffed(words) {
        take(0.4, "the same words again and again");
    }
    let title_words = tokens::words(&page.title);
    if title_words.len() >= 6 {
        let mut different = title_words.clone();
        different.sort();
        different.dedup();
        if different.len() * 2 <= title_words.len() {
            take(0.6, "repeats itself in its title");
        }
    }
    if page.title.is_empty() {
        take(0.6, "no title");
    }
    (score, reasons)
}

/// True if a few words that carry meaning make up a large part of a long text.
fn stuffed(words: &[String]) -> bool {
    if words.len() < 150 {
        return false;
    }
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let words: Vec<&String> = words
        .iter()
        .filter(|w| w.len() > 2 && !tokens::is_common(w) && !w.bytes().all(|b| b.is_ascii_digit()))
        .collect();
    for w in &words {
        *counts.entry(w).or_default() += 1;
    }
    let mut counts: Vec<usize> = counts.into_values().collect();
    counts.sort_unstable_by(|a, b| b.cmp(a));
    let top: usize = counts.iter().take(3).sum();
    top * 100 > words.len() * 30
}

const ADULT: &[&str] =
    &["porn", "xxx", "hentai", "nsfw", "camgirl", "milf", "blowjob", "gangbang", "escort", "onlyfan"];

/// True if the page says that it is for adults, or its title and address leave no doubt.
pub fn adult(page: &Page) -> bool {
    if page.signals.adult {
        return true;
    }
    let host = url::Url::parse(&page.url).ok().and_then(|u| Some(u.host_str()?.to_string())).unwrap_or_default();
    let title = tokens::words(&page.title);
    let in_title = title.iter().filter(|w| ADULT.contains(&w.as_str())).count();
    let in_host = ["porn", "xxx", "hentai", "xvideo", "xnxx"].iter().any(|w| host.contains(w));
    let body = tokens::words(&page.body.chars().take(5000).collect::<String>());
    let in_body = body.iter().filter(|w| ADULT.contains(&w.as_str())).count();
    in_host || (in_title > 0 && in_body >= 3) || in_body >= 12
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(title: &str, body: &str) -> Page {
        Page { url: "https://a.com/".into(), title: title.into(), body: body.into(), ..Page::default() }
    }

    fn score(p: &Page) -> f32 {
        quality(p, &tokens::words(&p.body)).0
    }

    #[test]
    fn normal_text_is_fine_and_stuffed_text_is_not() {
        let normal: String = (0..300).map(|n| format!("word{} the ", n % 120)).collect();
        assert_eq!(score(&page("A good title", &normal)), 1.0);
        assert!(score(&page("Shoes", &"cheap shoes online the best ".repeat(60))) < 0.5);
        assert!(score(&page("buy buy shoes shoes shoes buy", &normal)) < 0.7);
    }

    #[test]
    fn talking_about_it_is_not_adult_content() {
        assert!(!adult(&page("How porn laws changed", "A report on new laws about porn sites.")));
        assert!(adult(&page("x", &"xxx porn ".repeat(10))));
        assert!(!adult(&page("Essex and Middlesex", "Counties in England.")));
    }
}
