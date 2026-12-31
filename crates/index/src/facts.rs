//! What we know about a page before anybody searches.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// Trust in the site, from 0 to 1. See [`crate::graph`].
    pub authority: f32,
    /// How many other sites link to this very page.
    pub votes: u32,
    /// How many pages of the same site link to it.
    pub inside: u32,
    /// Signs of a poor page, from 0 to 1. See [`crate::quality`].
    pub quality: f32,
    pub faults: Vec<String>,
    /// The front page of a host.
    pub home: bool,
    pub trackers: u32,
    /// What other sites call this page, and how many of them do. The most usual first.
    pub names: Vec<(String, u32)>,
    pub print: u64,
    /// How many articles of the same encyclopedia link here, if its files tell it.
    #[serde(skip_serializing_if = "is_zero")]
    pub mentions: u32,
    /// Other names from those files, each as one word.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
    /// What the site calls itself at the end of its titles.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    /// The site that the article names as the official one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub official: Option<String>,
    /// The site refuses our crawler. Its name comes from the article about it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// Whose site this is, as its front page says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub person: Option<clove_core::page::Person>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Facts {
    /// Votes on a scale from 0 to 1, where every further vote counts for less.
    pub fn vote_share(&self) -> f32 {
        ((1.0 + self.votes as f32).ln() / 101f32.ln()).min(1.0)
    }

    pub fn inside_share(&self) -> f32 {
        ((1.0 + self.inside as f32).ln() / 201f32.ln()).min(1.0)
    }

    pub fn mention_share(&self) -> f32 {
        ((1.0 + self.mentions as f32).ln() / 100_001f32.ln()).min(1.0)
    }

    /// How much a page is worth in general. The weights are explained in docs/ranking.md.
    pub fn standing(&self) -> f32 {
        (1.0 + 0.6 * self.authority + 0.5 * self.vote_share() + 0.25 * self.inside_share() + 0.5 * self.mention_share())
            * self.quality
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_grows_slowly() {
        let page = |votes, authority| Facts { votes, authority, quality: 1.0, ..Facts::default() }.standing();
        assert_eq!(page(0, 0.0), 1.0);
        assert!(page(1, 0.0) - page(0, 0.0) > page(50, 0.0) - page(49, 0.0));
        assert_eq!(page(100, 0.5), page(100_000, 0.5));
        assert_eq!(Facts::default().standing(), 0.0);
    }
}
