//! Takes the best known articles from the files that Wikipedia publishes for reuse.
//!
//! The file is read as it comes and never kept. It is made of many small bzip2 files, one after
//! the other, with a hundred pages in each, so several can be unpacked at the same time.
//!
//! An article is as important as the number of other articles that link to it. That is only known
//! at the end, so the first pass keeps the start of every article, and the second one chooses.

use crate::{
    store::{self, Store},
    wikitext,
};
use anyhow::{Context, Result, bail};
use clove_core::{
    address,
    page::{Link, Page},
};
use memchr::memmem;
use std::{
    collections::HashMap,
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufRead, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use url::Url;

/// How every bzip2 file starts, with the start of its first block. Ten bytes do not come up by
/// chance.
const START: &[u8] = b"BZh91AY&SY";
/// Bytes of text kept of each article: the first paragraphs.
const TEXT: usize = 1500;
/// Shorter articles are hardly more than a sentence.
const SHORTEST: usize = 1500;
/// Most other names kept for one article.
const NAMES: usize = 12;

pub struct Options {
    /// An address or a file.
    pub from: String,
    /// The language of the Wikipedia, as in its address.
    pub lang: String,
    /// The crawl folder that gets the articles.
    pub folder: PathBuf,
    /// How many articles to keep.
    pub keep: usize,
    pub agent: String,
}

fn hash(title: &str) -> u64 {
    let mut h = DefaultHasher::new();
    title.hash(&mut h);
    h.finish()
}

/// Links to each title, in parts, so that threads seldom wait for each other.
struct Counts(Vec<Mutex<HashMap<u64, u32>>>);

impl Counts {
    fn new() -> Counts {
        Counts((0..64).map(|_| Mutex::default()).collect())
    }

    fn add(&self, titles: &[u64]) {
        let mut parts: Vec<Vec<u64>> = vec![Vec::new(); self.0.len()];
        for t in titles {
            parts[(t % 64) as usize].push(*t);
        }
        for (part, titles) in self.0.iter().zip(parts).filter(|(_, t)| !t.is_empty()) {
            let mut part = part.lock().unwrap_or_else(PoisonError::into_inner);
            for t in titles {
                *part.entry(t).or_default() += 1;
            }
        }
    }

    fn all(self) -> HashMap<u64, u32> {
        self.0.into_iter().flat_map(|p| p.into_inner().unwrap_or_else(PoisonError::into_inner)).collect()
    }
}

pub fn import(options: &Options) -> Result<usize> {
    let work = options.folder.join("first-pass");
    if work.exists() {
        bail!("{} is left from an import that was stopped. Remove it first", work.display());
    }
    fs::create_dir_all(&work).with_context(|| format!("cannot make {}", work.display()))?;
    let counts = Counts::new();
    let articles = first_pass(options, &work, &counts)?;
    tracing::info!("{articles} articles read, now choosing {}", options.keep);
    let kept = choose(options, &work, counts.all())?;
    fs::remove_dir_all(&work)?;
    Ok(kept)
}

fn first_pass(options: &Options, work: &Path, counts: &Counts) -> Result<u64> {
    let source: Box<dyn Read + Send> = if options.from.starts_with("https://") {
        Box::new(Download::new(&options.from, &options.agent)?)
    } else {
        Box::new(File::open(&options.from).with_context(|| format!("cannot open {}", options.from))?)
    };
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(4).max(2));
    let (send, receive) = mpsc::sync_channel::<Vec<u8>>(threads * 2);
    let receive = Mutex::new(receive);
    let (articles, bad) = (AtomicU64::new(0), AtomicU64::new(0));
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|n| {
                let (receive, articles, bad) = (&receive, &articles, &bad);
                let place = work.join(format!("part-{n}"));
                scope.spawn(move || -> Result<()> {
                    let mut store = Store::open(&place)?;
                    let mut redirects = BufWriter::new(File::create(place.join("redirects.tsv"))?);
                    loop {
                        let next = receive.lock().unwrap_or_else(PoisonError::into_inner).recv();
                        let Ok(packed) = next else { break };
                        let mut text = Vec::new();
                        if bzip2::read::BzDecoder::new(&packed[..]).read_to_end(&mut text).is_err() {
                            bad.fetch_add(1, Relaxed);
                            continue;
                        }
                        for entry in entries(&String::from_utf8_lossy(&text)) {
                            match entry {
                                Entry::Redirect { from, to } => writeln!(redirects, "{from}\t{to}")?,
                                Entry::Article { title, source } => {
                                    counts.add(&wikitext::links(&source).iter().map(|t| hash(t)).collect::<Vec<_>>());
                                    if let Some(page) = article(&title, &source, &options.lang) {
                                        store.add(&page)?;
                                        articles.fetch_add(1, Relaxed);
                                    }
                                }
                            }
                        }
                    }
                    redirects.flush()?;
                    store.close()
                })
            })
            .collect();
        let read = split(source, |part| send.send(part).context("all workers stopped"), &articles);
        drop(send);
        for worker in workers {
            worker.join().map_err(|_| anyhow::anyhow!("a worker crashed"))??;
        }
        read
    })?;
    let bad = bad.into_inner();
    if bad > 0 {
        tracing::warn!("{bad} parts could not be unpacked");
    }
    Ok(articles.into_inner())
}

/// Cuts the stream into the small files that it is made of.
fn split(mut source: impl Read, mut give: impl FnMut(Vec<u8>) -> Result<()>, articles: &AtomicU64) -> Result<()> {
    let finder = memmem::Finder::new(START);
    let mut buffer: Vec<u8> = Vec::new();
    let mut piece = vec![0; 1 << 20];
    let (mut total, mut told) = (0u64, Instant::now());
    // Everything before this was searched already.
    let mut searched = 1;
    loop {
        let n = source.read(&mut piece)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        buffer.extend_from_slice(&piece[..n]);
        while let Some(at) = buffer.get(searched..).and_then(|b| finder.find(b)) {
            let rest = buffer.split_off(searched + at);
            give(std::mem::replace(&mut buffer, rest))?;
            searched = 1;
        }
        searched = buffer.len().saturating_sub(START.len()).max(1);
        if buffer.len() > 256 << 20 {
            bail!("this is not a multistream file");
        }
        if told.elapsed() > Duration::from_secs(30) {
            told = Instant::now();
            tracing::info!("{} MB read, {} articles", total >> 20, articles.load(Relaxed));
        }
    }
    if buffer.starts_with(START) { give(buffer) } else { Ok(()) }
}

enum Entry {
    Redirect { from: String, to: String },
    Article { title: String, source: String },
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = memmem::find(text.as_bytes(), start.as_bytes())? + start.len();
    let to = memmem::find(&text.as_bytes()[from..], end.as_bytes())? + from;
    text.get(from..to)
}

fn unescape(text: &str) -> String {
    // The ampersand comes last, or `&amp;lt;` would become a bracket.
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#039;", "'").replace("&amp;", "&")
}

fn entries(xml: &str) -> impl Iterator<Item = Entry> {
    xml.split("<page>").skip(1).filter_map(|page| {
        if between(page, "<ns>", "</ns>")? != "0" {
            return None;
        }
        let title = unescape(between(page, "<title>", "</title>")?);
        if let Some(to) = between(page, "<redirect title=\"", "\"") {
            return Some(Entry::Redirect { from: title, to: unescape(to) });
        }
        let at = memmem::find(page.as_bytes(), b"<text")?;
        Some(Entry::Article { title, source: unescape(between(&page[at..], ">", "</text>")?) })
    })
}

/// The address of an article, in the same form as in our own crawl.
fn address_of(lang: &str, title: &str) -> Option<Url> {
    let mut url = Url::parse(&format!("https://{lang}.wikipedia.org/")).ok()?;
    url.set_path(&format!("/wiki/{}", title.replace('%', "%25").replace(' ', "_")));
    address::clean(url.as_str())
}

fn article(title: &str, source: &str, lang: &str) -> Option<Page> {
    if source.len() < SHORTEST || wikitext::only_lists_names(source) {
        return None;
    }
    let body = wikitext::plain(source, TEXT);
    if body.len() < 100 {
        return None;
    }
    let site = wikitext::official_site(source).and_then(|s| address::clean(&s)).filter(crate::guard::may_visit);
    Some(Page {
        url: address_of(lang, title)?.into(),
        title: title.to_string(),
        description: wikitext::short_description(source),
        body,
        // The Wikipedia in simple English is the only one whose name is not a language.
        lang: if lang == "simple" { "en" } else { lang }.to_string(),
        links: site.into_iter().map(|s| Link { url: s.into(), text: title.into(), nofollow: false }).collect(),
        // Holds the length until the choice is made.
        mentions: source.len() as u32,
        ..Page::default()
    })
}

/// Links count most, but a long article is worth more than a short one with as many links.
fn worth(links: u32, length: u32) -> f64 {
    f64::from(links) * f64::from(length.min(100_000)).sqrt()
}

fn choose(options: &Options, work: &Path, mut counts: HashMap<u64, u32>) -> Result<usize> {
    let parts: Vec<PathBuf> = fs::read_dir(work)?.map(|e| Ok(e?.path())).collect::<Result<_>>()?;
    let redirects = |use_it: &mut dyn FnMut(&str, &str)| -> Result<()> {
        for part in &parts {
            for line in BufReader::new(File::open(part.join("redirects.tsv"))?).lines() {
                if let Some((from, to)) = line?.split_once('\t') {
                    use_it(from, to);
                }
            }
        }
        Ok(())
    };
    // A link to a redirect is a link to the article behind it.
    let mut more: Vec<(u64, u32)> = Vec::new();
    redirects(&mut |from, to| {
        if let Some(n) = counts.get(&hash(from)) {
            more.push((hash(to), *n));
        }
    })?;
    for (to, n) in more {
        let count = counts.entry(to).or_default();
        *count = count.saturating_add(n);
    }

    let mut files = Vec::new();
    for part in &parts {
        files.extend(store::segments(part)?);
    }
    let mut all: Vec<(f64, u64)> = Vec::new();
    for file in &files {
        for page in store::read(file)? {
            let key = hash(&page.title);
            all.push((worth(counts.get(&key).copied().unwrap_or(0), page.mentions), key));
        }
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    all.truncate(options.keep);
    let mut names: HashMap<u64, Vec<(u32, String)>> = all.into_iter().map(|(_, key)| (key, Vec::new())).collect();
    redirects(&mut |from, to| {
        if let Some(names) = names.get_mut(&hash(to)) {
            names.push((counts.get(&hash(from)).copied().unwrap_or(0), from.to_string()));
        }
    })?;

    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
    let mut store = Store::open(&options.folder.join("pages"))?;
    let mut kept = 0;
    for file in &files {
        for mut page in store::read(file)? {
            let key = hash(&page.title);
            let Some(mut others) = names.remove(&key) else { continue };
            // The names that other articles use most.
            others.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            page.names = others.into_iter().take(NAMES).map(|(_, name)| name).collect();
            page.mentions = counts.get(&key).copied().unwrap_or(0);
            page.title += " - Wikipedia";
            page.fetched = now;
            store.add(&page)?;
            kept += 1;
        }
    }
    store.close()?;
    Ok(kept)
}

/// A download that goes on where it was when the connection breaks.
struct Download {
    client: reqwest::blocking::Client,
    url: String,
    /// The version of the file. If it changes on the server, the two halves would not fit.
    version: Option<String>,
    response: Option<reqwest::blocking::Response>,
    at: u64,
    size: Option<u64>,
}

impl Download {
    fn new(url: &str, agent: &str) -> Result<Download> {
        let client = reqwest::blocking::Client::builder()
            .user_agent(agent)
            .connect_timeout(Duration::from_secs(30))
            .timeout(None)
            .tcp_keepalive(Duration::from_secs(30))
            .build()?;
        let mut new = Download { client, url: url.into(), version: None, response: None, at: 0, size: None };
        new.connect()?;
        Ok(new)
    }

    fn connect(&mut self) -> Result<()> {
        let mut request = self.client.get(&self.url).header("accept-encoding", "identity");
        if self.at > 0 {
            request = request.header("range", format!("bytes={}-", self.at));
            if let Some(version) = &self.version {
                request = request.header("if-range", version);
            }
        }
        let response = request.send()?.error_for_status()?;
        if self.at > 0 && response.status() != 206 {
            bail!("the file changed on the server");
        }
        if self.at == 0 {
            self.size = response.content_length();
            self.version = response.headers().get("etag").and_then(|v| v.to_str().ok()).map(String::from);
        }
        self.response = Some(response);
        Ok(())
    }
}

impl Read for Download {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        for wait in [0, 5, 15, 60, 120, 300] {
            if self.size.is_some_and(|s| self.at >= s) {
                return Ok(0);
            }
            if self.response.is_none() {
                std::thread::sleep(Duration::from_secs(wait));
                if let Err(e) = self.connect() {
                    tracing::warn!("cannot go on yet: {e:#}");
                    continue;
                }
            }
            match self.response.as_mut().map(|r| r.read(out)) {
                Some(Ok(n)) if n > 0 => {
                    self.at += n as u64;
                    return Ok(n);
                }
                Some(Ok(_)) if self.size.is_none() => return Ok(0),
                _ => {
                    tracing::warn!("the connection broke after {} MB", self.at >> 20);
                    self.response = None;
                }
            }
        }
        Err(std::io::Error::other("the download does not go on"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(title: &str, ns: u32, inside: &str) -> String {
        format!("<page><title>{title}</title><ns>{ns}</ns>{inside}</page>")
    }

    fn text(source: &str) -> String {
        let long = " It is a place that many people have written about at length.".repeat(30);
        format!("<revision><text bytes=\"1\" xml:space=\"preserve\">{source}{long}</text></revision>")
    }

    #[test]
    fn keeps_the_articles_that_others_link_to() {
        let streams = [
            "<mediawiki><siteinfo></siteinfo>".to_string(),
            [
                page(
                    "India",
                    0,
                    &text(
                        "{{Short description|Country in South Asia}}'''India''' is a country &amp;ndash; in [[Asia]].",
                    ),
                ),
                page("Bharat", 0, "<redirect title=\"India\" />"),
                page("Talk:India", 1, &text("[[Nowhere]]")),
                page("Nowhere", 0, &text("'''Nowhere''' links to [[India]].")),
            ]
            .concat(),
            [
                page("Asia", 0, &text("'''Asia''' has [[India|a country]] and [[Tom &amp; Jerry?]].")),
                page("Tom &amp; Jerry?", 0, &text("'''Tom''' lives in [[bharat]], [[Asia]].")),
                page(
                    "Tom",
                    0,
                    &text("'''Tom''' may be: {{disambiguation}}")
                        .replace("length.</text>", "length. {{disambiguation}}</text>"),
                ),
            ]
            .concat(),
        ];
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("x.bz2");
        let mut out = File::create(&file).unwrap();
        for s in &streams {
            let mut packer = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::best());
            packer.write_all(s.as_bytes()).unwrap();
            out.write_all(&packer.finish().unwrap()).unwrap();
        }
        drop(out);
        let options = Options {
            from: file.to_str().unwrap().into(),
            lang: "en".into(),
            folder: dir.path().join("wiki"),
            keep: 3,
            agent: "test".into(),
        };
        assert_eq!(import(&options).unwrap(), 3);
        let mut pages: Vec<Page> = store::segments(&options.folder.join("pages"))
            .unwrap()
            .iter()
            .flat_map(|f| store::read(f).unwrap())
            .collect();
        pages.sort_by(|a, b| a.url.cmp(&b.url));
        let urls: Vec<&str> = pages.iter().map(|p| p.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://en.wikipedia.org/wiki/Asia",
                "https://en.wikipedia.org/wiki/India",
                "https://en.wikipedia.org/wiki/Tom_&_Jerry%3F"
            ]
        );
        let india = &pages[1];
        assert_eq!((india.title.as_str(), india.mentions), ("India - Wikipedia", 3));
        assert_eq!(
            (india.names.as_slice(), india.description.as_str()),
            (&["Bharat".to_string()][..], "Country in South Asia")
        );
        assert!(india.body.starts_with("India is a country – in Asia."), "{}", india.body);
        assert!(!options.folder.join("first-pass").exists());
    }
}
