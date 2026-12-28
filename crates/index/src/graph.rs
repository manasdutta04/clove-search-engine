//! The link graph between sites, and how much trust it gives each of them.
//!
//! Links inside one site say nothing, and a thousand links from one site to another count once.
//! That makes it expensive to fake importance: every vote needs a site of its own.

use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct Graph {
    ids: HashMap<String, u32>,
    links: HashSet<(u32, u32)>,
}

impl Graph {
    fn id(&mut self, site: &str) -> u32 {
        if let Some(id) = self.ids.get(site) {
            return *id;
        }
        let id = self.ids.len() as u32;
        self.ids.insert(site.to_string(), id);
        id
    }

    pub fn link(&mut self, from: &str, to: &str) {
        if from != to {
            let pair = (self.id(from), self.id(to));
            self.links.insert(pair);
        }
    }

    /// PageRank of every site, as a value from 0 (nobody links here) to 1 (the best known site).
    /// The scale is logarithmic, because the differences are of many orders.
    pub fn authority(&self) -> HashMap<String, f32> {
        let n = self.ids.len();
        if n == 0 {
            return HashMap::new();
        }
        const DAMPING: f64 = 0.85;
        let mut out_degree = vec![0u32; n];
        let mut edges: Vec<(u32, u32)> = self.links.iter().copied().collect();
        // The order of a set is random. Sorting makes every build give the same numbers.
        edges.sort_unstable();
        for (from, _) in &edges {
            out_degree[*from as usize] += 1;
        }
        let mut rank = vec![1.0 / n as f64; n];
        for _ in 0..40 {
            let lost: f64 = rank.iter().zip(&out_degree).filter(|(_, d)| **d == 0).map(|(r, _)| r).sum();
            let base = (1.0 - DAMPING + DAMPING * lost) / n as f64;
            let mut next = vec![base; n];
            for (from, to) in &edges {
                next[*to as usize] += DAMPING * rank[*from as usize] / f64::from(out_degree[*from as usize]);
            }
            rank = next;
        }
        let low = rank.iter().copied().fold(f64::MAX, f64::min);
        let high = rank.iter().copied().fold(0.0, f64::max);
        let range = (high / low).ln();
        let scale = |r: f64| if range > 0.0 { ((r / low).ln() / range) as f32 } else { 0.0 };
        self.ids.iter().map(|(site, id)| (site.clone(), scale(rank[*id as usize]))).collect()
    }

    pub fn len(&self) -> (usize, usize) {
        (self.ids.len(), self.links.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_sites_count_more_than_many_links() {
        let mut g = Graph::default();
        for i in 0..20 {
            g.link(&format!("s{i}.com"), "good.com");
            g.link("one.com", "pushed.com");
        }
        g.link("good.com", "friend.com");
        let a = g.authority();
        assert_eq!(a["good.com"], 1.0);
        assert!(a["pushed.com"] < 0.5 && a["friend.com"] > a["pushed.com"]);
        assert_eq!(a["one.com"], 0.0);
    }

    #[test]
    fn small_and_empty_graphs() {
        assert!(Graph::default().authority().is_empty());
        let mut g = Graph::default();
        g.link("a.com", "a.com");
        assert_eq!(g.len(), (0, 0));
    }

    #[test]
    fn every_build_is_the_same() {
        let make = || {
            let mut g = Graph::default();
            for i in 0..200u32 {
                g.link(&format!("{}.com", i % 17), &format!("{}.com", i * 7 % 31));
            }
            g.authority()
        };
        assert_eq!(make(), make());
    }
}
