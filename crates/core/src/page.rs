//! A page as the crawler stores it and the index reads it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    pub url: String,
    pub title: String,
    /// What the page says about itself in its description tag.
    pub description: String,
    pub headings: Vec<String>,
    /// The main text, without menus and footers.
    pub body: String,
    /// Two-letter language code, or empty if we are not sure.
    pub lang: String,
    /// When the page says it was published, as days since 1970.
    pub published: Option<i64>,
    /// When we fetched it, in seconds since 1970.
    pub fetched: i64,
    pub links: Vec<Link>,
    pub signals: Signals,
    /// Other names of what the page is about, if its source tells them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    /// How many pages of the same site link here, if its source tells it. The crawl knows only
    /// some of them.
    #[serde(skip_serializing_if = "is_zero")]
    pub mentions: u32,
    /// The page was here before and is not any more, or asks not to be found any more.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
    /// The server refused to show us this front page, so nothing but its address is known.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// Whose site this is, if its front page says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person: Option<Person>,
}

/// What somebody says about themselves on the front page of their own site.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    pub name: String,
    /// What else they are called, such as their first name.
    pub also: Vec<String>,
    /// What they do, in a few words.
    pub work: String,
    pub text: String,
    /// Their pages on other sites.
    pub links: Vec<String>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub url: String,
    pub text: String,
    /// The page asks search engines not to count this link.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nofollow: bool,
}

/// Facts about a page that say something about its quality.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Signals {
    /// Scripts loaded from other sites.
    pub foreign_scripts: u32,
    /// Known ad and tracking scripts.
    pub trackers: u32,
    /// Share of the text that is inside links, from 0 to 1.
    pub link_share: f32,
    /// The page calls itself adult content.
    pub adult: bool,
}

impl Page {
    /// The official site of what an encyclopedia article is about.
    pub fn official(&self) -> Option<&str> {
        let link = &self.links.first().filter(|_| self.mentions > 0)?.url;
        let host = url::Url::parse(link).ok()?.host_str()?.trim_start_matches("www.").to_string();
        // Templates that nobody filled in, and copies of sites that are gone.
        let real = !["example.com", "example.org", "example.net", "web.archive.org"].contains(&host.as_str());
        real.then_some(link)
    }
}
