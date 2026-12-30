//! The crawl itself: many visits at once, each host in peace.

use crate::{
    charset, extract,
    fetch::{Fetcher, Got},
    frontier::{Frontier, Limits, Next},
    robots::{self, Robots},
    sitemap,
    store::{self, Store},
};
use anyhow::{Context, Result};
use clove_core::{address, page::Page};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use url::Url;

#[derive(Debug, Clone)]
pub struct Options {
    pub folder: PathBuf,
    /// The name that sites use for us in robots.txt.
    pub name: String,
    /// The whole User-Agent header.
    pub agent: String,
    pub workers: usize,
    /// Stop after this many stored pages.
    pub pages: u64,
    /// Stop after this much time.
    pub time: Duration,
    /// Shortest rest of a host between two visits.
    pub rest: Duration,
    pub limits: Limits,
    /// Visit pages again that are older than this.
    pub refresh: Option<Duration>,
    /// Only for tests against a server on this machine.
    pub allow_private: bool,
}

#[derive(Default)]
pub struct Counts {
    pub stored: AtomicU64,
    pub blocked: AtomicU64,
    pub failed: AtomicU64,
    pub skipped: AtomicU64,
}

pub struct Crawler {
    options: Options,
    fetcher: Fetcher,
    frontier: Mutex<Frontier>,
    robots: Mutex<HashMap<String, Arc<Robots>>>,
    store: Mutex<Store>,
    pub counts: Counts,
    stop: AtomicBool,
    /// Pages that we visit again. If one is gone, the index has to hear about it.
    known: HashSet<String>,
}

/// A worker that panicked must not stop the others.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Addresses of the pages whose newest copy is older than `before`.
fn old_pages(folder: &Path, before: i64) -> Result<HashSet<String>> {
    let mut newest: HashMap<String, (i64, bool)> = HashMap::new();
    for file in store::segments(folder)? {
        for page in store::read(&file)? {
            let entry = newest.entry(page.url).or_insert((page.fetched, page.gone));
            *entry = (*entry).max((page.fetched, page.gone));
        }
    }
    Ok(newest.into_iter().filter(|(_, (fetched, gone))| *fetched < before && !gone).map(|(url, _)| url).collect())
}

/// A new frontier. If there are pages without one, because the last crawl was killed, it learns
/// from them what we have and where they lead.
fn recover(options: &Options, files: &[PathBuf]) -> Result<Frontier> {
    let mut frontier = Frontier::new(options.limits);
    learn(&mut frontier, options, files)?;
    Ok(frontier)
}

/// Adds the pages in the files as known, and what they link to as waiting.
fn learn(frontier: &mut Frontier, options: &Options, files: &[PathBuf]) -> Result<()> {
    let mut links = Vec::new();
    for file in files {
        for page in store::read(file)? {
            let Some(url) = address::clean(&page.url) else { continue };
            frontier.have(&url);
            let from = url.host_str().unwrap_or("").to_string();
            links.extend(page.links.into_iter().filter(|l| !l.nofollow).map(|l| (l.url, from.clone())));
        }
    }
    // Only now, when every page we have is known.
    for (link, from) in links {
        if let Some(target) = address::clean(&link).filter(|u| options.allow_private || crate::guard::may_visit(u)) {
            frontier.add(&target, Some(&from));
        }
    }
    Ok(())
}

impl Crawler {
    /// Goes on with the crawl in the folder, or starts one.
    pub fn open(options: Options) -> Result<Arc<Crawler>> {
        let store = Store::open(&options.folder.join("pages"))?;
        let saved = options.folder.join("frontier.json.gz");
        let mut frontier = if saved.exists() {
            let file = BufReader::new(File::open(&saved)?);
            serde_json::from_reader(BufReader::new(GzDecoder::new(file))).context("the saved crawl is damaged")?
        } else {
            recover(&options, &store::segments(&options.folder.join("pages"))?)?
        };
        frontier.wake(options.limits);
        let known = match options.refresh {
            Some(age) => old_pages(&options.folder.join("pages"), now() - age.as_secs() as i64)?,
            None => HashSet::new(),
        };
        for url in known.iter().filter_map(|u| address::clean(u)) {
            frontier.again(&url);
        }
        Ok(Arc::new(Crawler {
            fetcher: Fetcher::new(&options.agent, options.allow_private)?,
            options,
            frontier: Mutex::new(frontier),
            robots: Mutex::default(),
            store: Mutex::new(store),
            counts: Counts::default(),
            stop: AtomicBool::new(false),
            known,
        }))
    }

    pub fn seed(&self, urls: impl IntoIterator<Item = Url>) {
        let mut frontier = lock(&self.frontier);
        for url in urls {
            frontier.seed(&url);
        }
    }

    /// Reads the pages of another crawl. They are not visited again, but their links are followed.
    /// Call this after the seeds are known, because they may limit which hosts are visited.
    pub fn know(&self, folder: &Path) -> Result<()> {
        learn(&mut lock(&self.frontier), &self.options, &store::segments(&folder.join("pages"))?)
    }

    /// Ends the crawl after the visits that are running.
    pub fn stop(&self) {
        self.stop.store(true, Relaxed);
    }

    pub fn progress(&self) -> String {
        let f = lock(&self.frontier);
        format!(
            "{} stored, {} closed by robots.txt, {} skipped, {} failed, {} waiting on {} hosts",
            self.counts.stored.load(Relaxed),
            self.counts.blocked.load(Relaxed),
            self.counts.skipped.load(Relaxed),
            self.counts.failed.load(Relaxed),
            f.waiting(),
            f.hosts(),
        )
    }

    pub async fn run(self: &Arc<Self>) -> Result<()> {
        let end = Instant::now() + self.options.time;
        let mut workers = tokio::task::JoinSet::new();
        for _ in 0..self.options.workers {
            let me = self.clone();
            workers.spawn(async move { me.work(end).await });
        }
        // Save now and then, so that a crash or a power cut costs a few minutes at most.
        let me = self.clone();
        let saver = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(120)).await;
                let me = me.clone();
                let _ = tokio::task::spawn_blocking(move || me.checkpoint()).await;
            }
        });
        // The first worker that ends does so because the crawl is over. Slow servers do not get
        // to hold up the end.
        let mut patience = Duration::from_secs(u64::MAX / 4);
        while let Ok(Some(done)) = tokio::time::timeout(patience, workers.join_next()).await {
            match done {
                Ok(()) => patience = Duration::from_secs(10),
                Err(e) => tracing::error!("a worker stopped: {e}"),
            }
        }
        workers.shutdown().await;
        saver.abort();
        let _ = saver.await;
        lock(&self.store).close()?;
        self.save(&self.options.folder.join("frontier.json.gz"))
    }

    fn checkpoint(&self) {
        // Pages first: a page that is known but not kept would be lost for good.
        let done = lock(&self.store).close().and_then(|()| self.save(&self.options.folder.join("frontier.json.gz")));
        if let Err(e) = done {
            tracing::error!("cannot save the crawl: {e:#}");
        }
    }

    fn save(&self, path: &Path) -> Result<()> {
        // Write beside the old file first, so that a crash never leaves half a file.
        let part = path.with_extension("part");
        let mut out = GzEncoder::new(BufWriter::new(File::create(&part)?), Compression::fast());
        serde_json::to_writer(&mut out, &*lock(&self.frontier))?;
        out.finish()?.flush()?;
        std::fs::rename(&part, path)?;
        Ok(())
    }

    async fn work(&self, end: Instant) {
        loop {
            let enough = self.counts.stored.load(Relaxed) >= self.options.pages;
            if enough || self.stop.load(Relaxed) || Instant::now() >= end {
                return;
            }
            let next = lock(&self.frontier).next(Instant::now());
            match next {
                Next::Done => return,
                Next::Wait(time) => tokio::time::sleep(time.min(Duration::from_millis(500))).await,
                Next::Visit(url) => {
                    let host = url.host_str().unwrap_or("").to_string();
                    let started = Instant::now();
                    let (worked, asked) = self.visit(&url).await;
                    // A slow server gets a longer rest: it is probably busy.
                    let rest = asked.unwrap_or_default().max(self.options.rest).max(started.elapsed() * 2);
                    let rest = rest.min(Duration::from_secs(600));
                    lock(&self.frontier).finish(&host, worked, Instant::now() + rest);
                }
            }
        }
    }

    /// Returns whether the host works, and the rest it asked for.
    async fn visit(&self, url: &Url) -> (bool, Option<Duration>) {
        let robots = self.robots(url).await;
        let rest = robots.delay.map(|d| Duration::from_secs_f32(d.min(600.0)));
        if robots.delay.is_some_and(|d| d > 120.0) {
            // It would take days to read this site, so it does not want to be read.
            lock(&self.frontier).drop_host(url.host_str().unwrap_or(""));
        }
        let path = &url[url::Position::BeforePath..url::Position::AfterQuery];
        if !robots.allows(path) {
            self.counts.blocked.fetch_add(1, Relaxed);
            self.forget(url);
            // We did not ask the server for anything, so the next address can follow at once.
            return (true, rest);
        }
        match self.fetcher.page(url).await {
            Ok(Got::Page { bytes, content_type, robots: header }) => {
                self.read(url, bytes, content_type, header).await;
                (true, rest)
            }
            Ok(Got::Moved(target)) => {
                self.counts.skipped.fetch_add(1, Relaxed);
                lock(&self.frontier).follow(url, &target);
                (true, rest)
            }
            Ok(Got::Busy(seconds)) => {
                self.counts.failed.fetch_add(1, Relaxed);
                (false, Some(Duration::from_secs(seconds.unwrap_or(60).clamp(10, 600))))
            }
            Ok(Got::Nothing(status)) => {
                self.counts.skipped.fetch_add(1, Relaxed);
                if matches!(status, 404 | 410) {
                    self.forget(url);
                }
                // The site is there, but not for us. The index can still say where it is.
                let front = url.path() == "/" && url.query().is_none();
                if matches!(status, 401 | 403) && front && !self.known.contains(url.as_str()) {
                    self.keep(&Page { url: url.to_string(), fetched: now(), closed: true, ..Page::default() });
                }
                (true, rest)
            }
            Err(e) => {
                tracing::debug!("{url}: {e:#}");
                self.counts.failed.fetch_add(1, Relaxed);
                (false, rest)
            }
        }
    }

    async fn read(&self, url: &Url, bytes: Vec<u8>, content_type: String, header: String) {
        let (page_url, name) = (url.clone(), self.options.name.clone());
        // Reading a big page takes a while. Do not hold up the other visits.
        let read = tokio::task::spawn_blocking(move || {
            extract::extract(&charset::decode(&bytes, &content_type), &page_url, &header, &name)
        });
        let Ok(mut found) = read.await else {
            self.counts.failed.fetch_add(1, Relaxed);
            return;
        };
        {
            let mut frontier = lock(&self.frontier);
            for link in found.page.links.iter().filter(|l| !l.nofollow) {
                if let Some(target) = address::clean(&link.url).filter(|u| self.fetcher.may_visit(u)) {
                    frontier.add(&target, url.host_str());
                }
            }
            if let Some(real) = found.canonical.as_ref()
                && address::same_page_key(real) != address::same_page_key(url)
            {
                // Some sites name their front page as the real address of everything.
                let wrong = real.path() == "/" && url.path().split('/').filter(|p| !p.is_empty()).count() > 1;
                if !wrong {
                    // Keep the page under its real address. If we already know that address, this
                    // is only a copy.
                    if !frontier.have(real) {
                        self.counts.skipped.fetch_add(1, Relaxed);
                        return;
                    }
                    found.page.url = real.to_string();
                }
            }
        }
        if found.noindex || extract::is_gate(&found.page) || (found.page.title.is_empty() && found.page.body.len() < 50)
        {
            self.counts.skipped.fetch_add(1, Relaxed);
            if found.noindex {
                self.forget(url);
            }
            return;
        }
        found.page.fetched = now();
        if self.keep(&found.page) {
            if let Some(url) = address::clean(&found.page.url) {
                lock(&self.frontier).have(&url);
            }
            self.counts.stored.fetch_add(1, Relaxed);
        }
    }

    fn keep(&self, page: &Page) -> bool {
        let kept = lock(&self.store).add(page);
        if let Err(e) = &kept {
            tracing::error!("cannot store pages: {e:#}");
            self.stop();
        }
        kept.is_ok()
    }

    /// Notes that a page we had must leave the index.
    fn forget(&self, url: &Url) {
        if self.known.contains(url.as_str()) {
            self.keep(&Page { url: url.to_string(), fetched: now(), gone: true, ..Page::default() });
        }
    }

    async fn robots(&self, url: &Url) -> Arc<Robots> {
        let key = url[..url::Position::BeforePath].to_string();
        if let Some(known) = lock(&self.robots).get(&key) {
            return known.clone();
        }
        let place = url.join("/robots.txt").expect("a fixed path");
        let mut got = self.fetcher.file(&place, robots::MAX_BYTES).await;
        if let Err(e) = &got {
            // One lost connection must not close a site for the whole crawl.
            tracing::debug!("{place}: {e:#}");
            tokio::time::sleep(self.options.rest * 2).await;
            got = self.fetcher.file(&place, robots::MAX_BYTES).await;
            if let Err(e) = &got {
                tracing::debug!("again {place}: {e:#}");
            }
        }
        let robots = match got {
            Ok((200..=299, text)) => Robots::parse(&text, &self.options.name),
            // No file means no rules. A failing server means: stay away.
            Ok((400..=499, _)) => Robots::open(),
            _ => Robots::closed(),
        };
        let robots = Arc::new(robots);
        lock(&self.robots).insert(key, robots.clone());
        // For a few pages of each host, the links on the front page are enough.
        if self.options.limits.pages_per_host >= 20 {
            self.sitemaps(url, &robots).await;
        }
        robots
    }

    /// Reads up to three sitemaps, because the front page alone rarely leads everywhere.
    async fn sitemaps(&self, url: &Url, robots: &Robots) {
        let mut todo: Vec<String> = robots.sitemaps.iter().take(2).cloned().collect();
        let mut left = 3;
        while let Some(place) = todo.pop().filter(|_| left > 0) {
            left -= 1;
            let Some(place) = address::clean(&place) else { continue };
            tokio::time::sleep(self.options.rest).await;
            let Ok((_, xml)) = self.fetcher.file(&place, 5 * 1024 * 1024).await else { continue };
            let (found, is_index) = sitemap::parse(&xml, if left == 0 { 200 } else { 500 });
            if is_index {
                todo.extend(found.into_iter().take(2));
                continue;
            }
            let mut frontier = lock(&self.frontier);
            for target in found.iter().filter_map(|u| address::clean(u)) {
                // A sitemap may only list pages of its own host.
                if target.host_str() == url.host_str() {
                    frontier.add(&target, url.host_str());
                }
            }
        }
    }
}
