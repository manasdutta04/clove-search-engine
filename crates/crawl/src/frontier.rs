//! Decides which page is visited next.
//!
//! Every host has its own queue and at most one visit at a time. Between visits a host rests.
//! Among the hosts that are ready, those that many other sites link to come first, and a host
//! that already had many visits steps back, so that one huge site cannot fill the index.

use clove_core::address;
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    time::{Duration, Instant},
};
use url::Url;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Limits {
    /// Most pages from one host.
    pub pages_per_host: u32,
    /// Most waiting addresses for one host.
    pub queue_per_host: usize,
    /// Most hosts under one registered site.
    pub hosts_per_site: u32,
    /// Visit nothing but the hosts of the seeds.
    #[serde(default)]
    pub only_seeds: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { pages_per_host: 1000, queue_per_host: 5000, hosts_per_site: 50, only_seeds: false }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Host {
    queue: BinaryHeap<(Reverse<u32>, Reverse<u64>, String)>,
    /// Other sites that link here.
    referrers: HashSet<u64>,
    seed: bool,
    visited: u32,
    failures: u32,
    #[serde(skip)]
    busy: bool,
    #[serde(skip)]
    listed: bool,
}

impl Host {
    fn score(&self) -> u64 {
        // A seed counts like five sites that link here. More would keep new sites waiting while
        // the crawl reads its seeds to the last page.
        let wanted = 1 + self.referrers.len() as u64 * 8 + if self.seed { 40 } else { 0 };
        wanted * 1000 / (10 + u64::from(self.visited))
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Frontier {
    limits: Limits,
    hosts: HashMap<String, Host>,
    sites: HashMap<String, u32>,
    seen: HashSet<u64>,
    /// Pages that are in the store.
    #[serde(default)]
    kept: HashSet<u64>,
    /// Exact addresses that were visited again after a move.
    #[serde(default)]
    moved: HashSet<u64>,
    counter: u64,
    pub visited: u64,
    #[serde(skip)]
    ready: BinaryHeap<(u64, String)>,
    #[serde(skip)]
    resting: BinaryHeap<(Reverse<Instant>, String)>,
}

pub enum Next {
    Visit(Url),
    /// Nothing can be visited before this much time has passed.
    Wait(Duration),
    /// Nothing is left.
    Done,
}

fn hash(value: &str) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

/// A lower cost is visited sooner. Short, clean addresses are nearly always the better pages.
fn cost(url: &Url, seed: bool) -> u32 {
    if seed {
        return 0;
    }
    let depth = url.path().split('/').filter(|p| !p.is_empty()).count() as u32;
    let query = url.query().map_or(0, |q| 3 + 2 * q.matches('&').count() as u32);
    1 + depth + query + url.as_str().len() as u32 / 60
}

/// Addresses that lead into endless copies of the same thing, or to files that are not pages.
fn is_trap(url: &Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let mut sorted = parts.clone();
    sorted.sort_unstable();
    let repeated = sorted.windows(3).any(|w| w[0] == w[1] && w[1] == w[2]);
    const FILES: &[&str] = &[
        ".jpg", ".jpeg", ".png", ".gif", ".webp", ".svg", ".ico", ".css", ".js", ".json", ".xml", ".rss", ".zip",
        ".gz", ".tar", ".7z", ".rar", ".exe", ".dmg", ".iso", ".mp3", ".mp4", ".webm", ".avi", ".mov", ".pdf", ".doc",
        ".docx", ".xls", ".xlsx", ".ppt", ".pptx", ".epub", ".woff", ".woff2", ".apk", ".deb", ".rpm",
    ];
    const PLACES: &[&str] =
        &["login", "signin", "signup", "register", "cart", "checkout", "logout", "wp-admin", "cgi-bin"];
    parts.len() > 12
        || repeated
        || FILES.iter().any(|f| path.ends_with(f))
        || parts.iter().any(|p| PLACES.contains(p))
        || url.query().is_some_and(|q| q.matches('&').count() > 5)
}

impl Frontier {
    pub fn new(limits: Limits) -> Self {
        Frontier { limits, ..Frontier::default() }
    }

    /// Call this after loading a saved frontier. The limits may be others than last time.
    pub fn wake(&mut self, limits: Limits) {
        self.limits = limits;
        let names: Vec<String> = self.hosts.keys().cloned().collect();
        for name in names {
            self.list(&name);
        }
    }

    pub fn waiting(&self) -> usize {
        self.hosts.values().map(|h| h.queue.len()).sum()
    }

    pub fn hosts(&self) -> usize {
        self.hosts.len()
    }

    /// Adds an address that was found on a page of the host `from`, or a seed. Returns whether
    /// it is new.
    pub fn add(&mut self, url: &Url, from: Option<&str>) -> bool {
        let Some(name) = url.host_str() else { return false };
        let site = address::site(name);
        if self.limits.only_seeds && from.is_some() && !self.hosts.get(name).is_some_and(|h| h.seed) {
            return false;
        }
        if !self.hosts.contains_key(name) {
            if is_trap(url) {
                return false;
            }
            let hosts = self.sites.entry(site.to_string()).or_default();
            if *hosts >= self.limits.hosts_per_site {
                return false;
            }
            *hosts += 1;
            self.hosts.insert(name.to_string(), Host::default());
        }
        let host = self.hosts.get_mut(name).expect("just added");
        host.seed |= from.is_none();
        if let Some(from) = from.map(address::site)
            && from != site
            && host.referrers.len() < 1000
        {
            host.referrers.insert(hash(from));
        }
        if host.queue.len() >= self.limits.queue_per_host || is_trap(url) {
            return false;
        }
        if !self.seen.insert(hash(&address::same_page_key(url))) {
            return false;
        }
        self.counter += 1;
        host.queue.push((Reverse(cost(url, from.is_none())), Reverse(self.counter), url.to_string()));
        self.list(name);
        true
    }

    /// Follows a move from one address to another. Many sites move `/x` to `/x/`, or to a host
    /// with `www.`. That is the same page for us, so it would count as seen, but it still needs
    /// a visit. It gets one, and no more, so that two addresses cannot send us in circles.
    pub fn follow(&mut self, from: &Url, to: &Url) -> bool {
        // A seed that moved to another host is still a seed.
        let seed = from.host_str().and_then(|h| self.hosts.get(h)).is_some_and(|h| h.seed);
        if address::same_page_key(from) != address::same_page_key(to) {
            // If the front page has a new name, the whole site has. Other pages can lead anywhere.
            let whole_site = seed && from.path() == "/" && from.query().is_none();
            return self.add(to, if whole_site { None } else { from.host_str() });
        }
        if from == to || !self.moved.insert(hash(to.as_str())) {
            return false;
        }
        self.seen.remove(&hash(&address::same_page_key(to)));
        self.add(to, if seed { None } else { from.host_str() })
    }

    /// Adds a seed. It is visited even if it was seen before, unless we have it.
    pub fn seed(&mut self, url: &Url) -> bool {
        let key = hash(&address::same_page_key(url));
        if !self.kept.contains(&key) {
            self.seen.remove(&key);
        }
        self.add(url, None)
    }

    /// Asks for another visit to a page that we have, because it may have changed.
    pub fn again(&mut self, url: &Url) -> bool {
        self.seen.remove(&hash(&address::same_page_key(url)));
        // The page was counted when it was new.
        if let Some(host) = url.host_str().and_then(|h| self.hosts.get_mut(h)) {
            host.visited = host.visited.saturating_sub(1);
        }
        self.add(url, url.host_str())
    }

    /// Notes that we have this page, so that it is not visited. Returns whether that is news.
    pub fn have(&mut self, url: &Url) -> bool {
        let key = hash(&address::same_page_key(url));
        self.seen.insert(key);
        self.kept.insert(key)
    }

    /// Puts a host among those that are ready, if it has something to visit.
    fn list(&mut self, name: &str) {
        let Some(host) = self.hosts.get_mut(name) else { return };
        if self.limits.only_seeds && !host.seed {
            return;
        }
        let done = host.visited >= self.limits.pages_per_host || host.failures >= 8;
        if done {
            host.queue.clear();
        }
        if !host.queue.is_empty() && !host.busy && !host.listed {
            host.listed = true;
            self.ready.push((host.score(), name.to_string()));
        }
    }

    pub fn next(&mut self, now: Instant) -> Next {
        while self.resting.peek().is_some_and(|(at, _)| at.0 <= now) {
            let (_, name) = self.resting.pop().expect("just seen");
            if let Some(host) = self.hosts.get_mut(&name) {
                host.busy = false;
            }
            self.list(&name);
        }
        while let Some((_, name)) = self.ready.pop() {
            let Some(host) = self.hosts.get_mut(&name) else { continue };
            host.listed = false;
            let Some((_, _, url)) = host.queue.pop() else { continue };
            let Ok(url) = Url::parse(&url) else {
                self.list(&name);
                continue;
            };
            host.busy = true;
            host.visited += 1;
            self.visited += 1;
            return Next::Visit(url);
        }
        match self.resting.peek() {
            Some((at, _)) => Next::Wait(at.0 - now),
            None if self.hosts.values().any(|h| h.busy) => Next::Wait(Duration::from_millis(200)),
            None => Next::Done,
        }
    }

    /// Ends a visit. The host then rests until `until`.
    pub fn finish(&mut self, host: &str, worked: bool, until: Instant) {
        if let Some(h) = self.hosts.get_mut(host) {
            h.failures = if worked { 0 } else { h.failures + 1 };
        }
        self.resting.push((Reverse(until), host.to_string()));
    }

    /// Leaves a host alone for good.
    pub fn drop_host(&mut self, host: &str) {
        if let Some(h) = self.hosts.get_mut(host) {
            h.failures = u32::MAX / 2;
            h.queue.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn a_seed_with_a_new_name_is_followed() {
        let mut f = Frontier::new(Limits { only_seeds: true, ..Limits::default() });
        f.seed(&u("https://old.example/"));
        assert!(!f.follow(&u("https://old.example/partner"), &u("https://other.example/")));
        assert!(f.follow(&u("https://old.example/"), &u("https://new.example/")));
        assert!(f.add(&u("https://new.example/help"), Some("new.example")));
        assert!(!f.follow(&u("https://new.example/"), &u("https://old.example/")), "no circles");
    }

    fn visit(f: &mut Frontier, now: Instant) -> Option<String> {
        match f.next(now) {
            Next::Visit(url) => Some(url.to_string()),
            _ => None,
        }
    }

    #[test]
    fn one_visit_at_a_time_and_then_a_rest() {
        let mut f = Frontier::default();
        let now = Instant::now();
        f.add(&u("https://a.com/1"), None);
        f.add(&u("https://a.com/2"), None);
        assert!(visit(&mut f, now).is_some());
        assert!(visit(&mut f, now).is_none());
        let later = now + Duration::from_secs(5);
        f.finish("a.com", true, later);
        assert!(matches!(f.next(now), Next::Wait(d) if d == Duration::from_secs(5)));
        assert!(visit(&mut f, later).is_some());
        f.finish("a.com", true, later);
        assert!(matches!(f.next(later), Next::Done));
    }

    #[test]
    fn other_hosts_can_be_left_out() {
        let mut f = Frontier::default();
        f.add(&u("https://a.com/1"), None);
        f.add(&u("https://b.com/1"), Some("a.com"));
        let mut saved: Frontier = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        saved.wake(Limits { only_seeds: true, ..Limits::default() });
        assert!(!saved.add(&u("https://c.com/1"), Some("a.com")));
        assert!(saved.add(&u("https://a.com/2"), Some("a.com")));
        let now = Instant::now();
        assert_eq!(visit(&mut saved, now).as_deref(), Some("https://a.com/1"));
        saved.finish("a.com", true, now);
        assert_eq!(visit(&mut saved, now).as_deref(), Some("https://a.com/2"));
        saved.finish("a.com", true, now);
        assert!(matches!(saved.next(now), Next::Done));
    }

    #[test]
    fn the_same_page_only_once() {
        let mut f = Frontier::default();
        assert!(f.add(&u("https://a.com/x"), None));
        assert!(!f.add(&u("http://www.a.com/x/"), None));
        assert_eq!(f.waiting(), 1);
    }

    #[test]
    fn moves_to_another_form_of_the_same_page_are_followed_once() {
        let mut f = Frontier::default();
        f.add(&u("https://www.a.com/x"), None);
        assert!(f.follow(&u("https://www.a.com/x"), &u("https://a.com/x/")));
        assert!(f.follow(&u("https://a.com/x/"), &u("https://www.a.com/x")));
        assert!(!f.follow(&u("https://www.a.com/x"), &u("https://a.com/x/")));
        assert!(f.follow(&u("https://a.com/x"), &u("https://b.com/")));
        assert!(!f.follow(&u("https://a.com/x"), &u("https://b.com/")));
        assert!(f.have(&u("https://c.com/")) && !f.add(&u("https://c.com/"), None));
    }

    #[test]
    fn a_full_host_can_still_be_refreshed() {
        let mut f = Frontier::new(Limits { pages_per_host: 1, ..Limits::default() });
        let now = Instant::now();
        f.add(&u("https://a.com/x"), None);
        visit(&mut f, now);
        f.finish("a.com", true, now);
        assert!(f.again(&u("https://a.com/x")));
        assert_eq!(visit(&mut f, now).as_deref(), Some("https://a.com/x"));
    }

    #[test]
    fn a_page_counts_as_ours_only_once_it_is_kept() {
        let mut f = Frontier::default();
        f.add(&u("https://a.com/"), None);
        // Seen, but never kept, for example because it only leads somewhere else.
        assert!(f.have(&u("https://a.com/")) && !f.have(&u("https://a.com/")));
        assert!(!f.seed(&u("https://a.com/")));
        f.add(&u("https://b.com/"), Some("a.com"));
        assert!(f.seed(&u("https://b.com/")));
    }

    #[test]
    fn hosts_that_others_link_to_come_first() {
        let mut f = Frontier::default();
        f.add(&u("https://lonely.com/"), Some("a.com"));
        for from in ["a.com", "b.com", "c.com"] {
            f.add(&u("https://popular.com/"), Some(from));
        }
        f.add(&u("https://popular.com/2"), Some("d.com"));
        // The list keeps the score from when a host was added, so wake it again.
        f.ready.clear();
        f.hosts.values_mut().for_each(|h| h.listed = false);
        f.wake(Limits::default());
        assert!(visit(&mut f, Instant::now()).unwrap().contains("popular"));
    }

    #[test]
    fn limits_and_traps() {
        let mut f =
            Frontier::new(Limits { pages_per_host: 1, queue_per_host: 2, hosts_per_site: 2, only_seeds: false });
        for i in 0..5 {
            f.add(&u(&format!("https://a.com/{i}")), None);
            f.add(&u(&format!("https://h{i}.b.com/")), None);
        }
        assert_eq!((f.waiting(), f.hosts()), (4, 3));
        for bad in
            ["https://c.com/a/b/a/b/a/b", "https://c.com/x.PDF", "https://c.com/login", "https://c.com/?a&b&c&d&e&f&g"]
        {
            assert!(!f.add(&u(bad), None), "{bad}");
        }
    }

    #[test]
    fn can_be_saved() {
        let mut f = Frontier::default();
        f.add(&u("https://a.com/x"), None);
        let mut g: Frontier = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        g.wake(Limits::default());
        assert!(!g.add(&u("https://a.com/x"), None));
        assert!(visit(&mut g, Instant::now()).is_some());
    }

    #[test]
    fn a_failing_host_is_given_up() {
        let mut f = Frontier::default();
        let now = Instant::now();
        for i in 0..20 {
            f.add(&u(&format!("https://a.com/{i}")), None);
        }
        let mut visits = 0;
        while visit(&mut f, now).is_some() {
            visits += 1;
            f.finish("a.com", false, now);
        }
        assert_eq!(visits, 8);
    }
}
