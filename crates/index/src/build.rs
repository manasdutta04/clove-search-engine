//! Builds an index from the pages of a crawl.
//!
//! The first pass over the pages gathers what can only be known from all of them together: links,
//! link texts, copies and words. The second pass writes the index.

use crate::{
    facts::Facts,
    farms::{self, Suspect},
    graph::Graph,
    quality, schema, suggest, texts, tokens, twins,
};
use anyhow::{Context, Result, bail};
use clove_core::{address, page::Page};
use clove_crawl::store;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tantivy::{
    Index, TantivyDocument, Term,
    collector::DocSetCollector,
    query::TermQuery,
    schema::{IndexRecordOption, Value},
};
use url::Url;

pub(crate) fn hash(value: &str) -> u64 {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}

/// Where the newest copy of a page is.
#[derive(Clone, Copy)]
struct Place {
    /// From an import of an encyclopedia. It knows more about a page than a visit can tell, such as
    /// its other names, so it wins over a visit even if that is newer.
    article: bool,
    /// Only the address is known, so every real copy is better.
    closed: bool,
    file: u32,
    line: u32,
    fetched: i64,
    gone: bool,
}

#[derive(Default)]
struct Gathered {
    places: HashMap<u64, Place>,
    graph: Graph,
    /// For each page: the texts of links from other sites, with a hash of the site.
    anchors: HashMap<u64, Vec<(String, u64)>>,
    inside: HashMap<u64, u32>,
    /// Pages with the same text: the print, and the pages that have it.
    prints: HashMap<u64, Vec<(u64, String, usize)>>,
    words: HashMap<String, u32>,
    /// For each host: its pages, and how many of their titles have the same end.
    title_ends: HashMap<String, (u32, HashMap<String, u32>)>,
    /// For each official site: the best known article that names it.
    owners: HashMap<u64, Owner>,
}

/// What an article says about the thing whose official site it names.
struct Owner {
    mentions: u32,
    name: String,
    kind: String,
    names: Vec<String>,
    adult: bool,
}

impl Owner {
    fn of(article: &Page) -> Owner {
        let start = article.body.lines().next().unwrap_or("");
        let words = tokens::words(&format!("{} {} {start}", article.title, article.description));
        Owner {
            mentions: article.mentions,
            name: suggest::title_name(&article.title).to_string(),
            kind: article.description.clone(),
            names: article.names.clone(),
            // The site itself cannot tell us.
            adult: words.iter().any(|w| w.starts_with("porn") || w == "erotic" || w == "escort"),
        }
    }

    /// The page of a closed site, as far as others tell what it is.
    fn page(&self, closed: Page) -> Page {
        let mut page = Page { title: self.name.clone(), description: self.kind.clone(), ..closed };
        page.names = self.names.clone();
        page.signals.adult = self.adult;
        page
    }
}

impl Gathered {
    /// The name of a site, if at least half of its pages and no fewer than three have it.
    fn name_of(&self, host: &str) -> Option<String> {
        let (pages, ends) = self.title_ends.get(host)?;
        let (name, count) = ends.iter().max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))?;
        (*count >= 3 && count * 2 >= *pages).then(|| name.clone())
    }
}

/// Most link texts kept for one page.
const MAX_ANCHORS: usize = 200;

/// Numbers about an index, for the status page.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Stats {
    pub pages: usize,
    pub sites: usize,
    pub links: usize,
    pub built: i64,
}

/// Makes one part of all parts. A search looks up every word in every part, and on a small server
/// each of these may have to come from the disk.
fn merge(index: &Index) -> Result<()> {
    let parts = index.searchable_segment_ids()?;
    if parts.len() > 1 {
        let mut writer = index.writer_with_num_threads::<TantivyDocument>(1, 60_000_000)?;
        writer.merge(&parts).wait()?;
        writer.garbage_collect_files().wait()?;
        writer.wait_merging_threads()?;
    }
    Ok(())
}

/// Builds a new index in `folder` from one or more folders of pages, and makes it the current one.
pub fn build(pages: &[PathBuf], folder: &Path) -> Result<Stats> {
    let mut files = Vec::new();
    for place in pages {
        files.extend(store::segments(place)?);
    }
    if files.is_empty() {
        bail!("there are no pages in {}", pages.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "));
    }
    let gathered = gather(&files, newest(&files)?)?;
    let authority = gathered.graph.authority();
    let copies = copies(&gathered, &authority);
    tracing::info!("read {} pages, {} of them copies", gathered.places.len(), copies.len());

    let built = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
    let name = format!("index-{}", SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis());
    let place = folder.join(&name);
    fs::create_dir_all(&place).with_context(|| format!("cannot make {}", place.display()))?;

    let (schema, fields) = schema::schema();
    let index = Index::create_in_dir(&place, schema)?;
    schema::register(&index);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    let mut writer = index.writer_with_num_threads(threads, 60_000_000 * threads)?;
    let suggestions: Mutex<HashMap<String, u32>> = Mutex::default();
    let count = AtomicUsize::new(0);
    let texts = texts::Writer::create(&place)?;
    each_file(&files, |number, file| {
        for (line, page) in store::read(file)?.enumerate() {
            let Some(url) = address::clean(&page.url) else { continue };
            let key = hash(&address::same_page_key(&url));
            if !gathered.is_newest(key, number, line) || copies.contains(&key) {
                continue;
            }
            // An article says what a closed site is. If there is none, people may still look for it by its
            // address.
            let page = match gathered.owners.get(&key) {
                _ if !page.closed => page,
                Some(owner) => owner.page(page),
                None => {
                    let host = url.host_str().unwrap_or("");
                    Page { title: host.strip_prefix("www.").unwrap_or(host).to_string(), ..page }
                }
            };
            let (mut document, facts) = document(&page, &url, key, &gathered, &authority);
            document.add_u64(fields.text_at, texts.add(&page.body)?);
            if let Some(text) = suggest::usable(suggest::title_name(&page.title)).filter(|_| !quality::adult(&page)) {
                let weight = 1 + facts.votes * 10 + facts.inside.min(10) + (facts.authority * 20.0) as u32;
                let mut all = suggestions.lock().unwrap_or_else(|e| e.into_inner());
                let entry = all.entry(text).or_default();
                *entry = (*entry).max(weight);
            }
            writer.add_document(document)?;
            count.fetch_add(1, Relaxed);
        }
        Ok(())
    })?;
    writer.commit()?;
    writer.wait_merging_threads()?;
    merge(&index)?;
    texts.finish()?;

    let mut suggestions = suggestions.into_inner().unwrap_or_else(|e| e.into_inner());
    // A text that several sites use for a link is something people know by that name.
    for (key, anchors) in &gathered.anchors {
        if !gathered.places.contains_key(key) {
            continue;
        }
        let mut by_text: HashMap<String, u32> = HashMap::new();
        for text in anchors.iter().filter_map(|(t, _)| suggest::usable(t)) {
            *by_text.entry(text).or_default() += 1;
        }
        for (text, sites) in by_text.into_iter().filter(|(_, n)| *n >= 2) {
            *suggestions.entry(text).or_default() += sites * 10;
        }
    }
    write_counts(&place.join("suggestions.tsv"), suggestions)?;
    write_counts(&place.join("words.tsv"), gathered.words.into_iter().filter(|(_, n)| *n >= 3))?;
    let (sites, links) = gathered.graph.len();
    let stats = Stats { pages: count.into_inner(), sites, links, built };
    fs::write(place.join("stats.json"), serde_json::to_vec(&stats)?)?;

    // Switch in one step. A server that is running keeps its open index until it looks here.
    let part = folder.join("current.part");
    fs::write(&part, &name)?;
    fs::rename(&part, folder.join("current"))?;
    remove_old(folder, &name);
    Ok(stats)
}

/// Puts a new visit to a few sites into the current index, without building it again. Their old pages go.
/// Returns how many pages are new or were read again.
///
/// What other sites say about them stays as it was: only a whole build looks at all links.
pub fn refresh(pages: &Path, folder: &Path) -> Result<usize> {
    let files = store::segments(pages)?;
    if files.is_empty() {
        bail!("there are no pages in {}", pages.display());
    }
    let mut g = gather(&files, newest(&files)?)?;
    let place = folder.join(fs::read_to_string(folder.join("current"))?.trim());
    let index = Index::open_in_dir(&place)?;
    schema::register(&index);
    let (_, f) = schema::schema();

    let mut fresh: HashMap<String, Vec<(Url, u64, Page)>> = HashMap::new();
    for (number, file) in files.iter().enumerate() {
        for (line, page) in store::read(file)?.enumerate() {
            let Some(url) = address::clean(&page.url) else { continue };
            let key = hash(&address::same_page_key(&url));
            if g.is_newest(key, number as u32, line) && !page.closed {
                fresh.entry(url.host_str().unwrap_or("").to_string()).or_default().push((url, key, page));
            }
        }
    }

    let searcher = index.reader()?.searcher();
    let mut authority = HashMap::new();
    let mut old = Vec::new();
    fresh.retain(|host, new| {
        let query = TermQuery::new(Term::from_field_text(f.sites, host), IndexRecordOption::Basic);
        let mut known: Vec<(Url, Facts)> = Vec::new();
        for at in searcher.search(&query, &DocSetCollector).into_iter().flatten() {
            let Ok(doc) = searcher.doc::<TantivyDocument>(at) else { continue };
            let text = |field| doc.get_first(field).and_then(|v| v.as_str()).unwrap_or("");
            let Ok(url) = Url::parse(text(f.url)) else { continue };
            if url.host_str() == Some(host) {
                known.push((url, serde_json::from_str(text(f.facts)).unwrap_or_default()));
            }
        }
        // A site that is broken today must not lose its pages.
        if !new.iter().any(|(url, ..)| url.path() == "/") || new.len() * 2 < known.len() {
            tracing::warn!("{host} has only {} of {} pages today, so nothing changes", new.len(), known.len());
            return false;
        }
        for (url, facts) in known {
            authority.insert(address::site(host).to_string(), facts.authority);
            let called = facts.names.iter().flat_map(|(name, n)| vec![name.clone(); *n as usize]);
            let votes = called.chain(std::iter::repeat(String::new())).take(facts.votes as usize);
            let votes = votes.enumerate().map(|(n, text)| (text, n as u64)).collect();
            g.anchors.insert(hash(&address::same_page_key(&url)), votes);
            old.push(url);
        }
        true
    });
    if fresh.is_empty() {
        return Ok(0);
    }

    // The programs that search see the change at once: they look for new parts of the index by themselves.
    let mut writer = index.writer_with_num_threads::<TantivyDocument>(1, 20_000_000)?;
    let texts = texts::Writer::append(&place)?;
    for url in &old {
        writer.delete_term(Term::from_field_text(f.url, url.as_str()));
    }
    let mut count = 0;
    for (url, key, page) in fresh.values().flatten() {
        writer.delete_term(Term::from_field_text(f.url, url.as_str()));
        let (mut document, _) = document(page, url, *key, &g, &authority);
        document.add_u64(f.text_at, texts.add(&page.body)?);
        writer.add_document(document)?;
        count += 1;
    }
    texts.finish()?;
    writer.commit()?;
    writer.wait_merging_threads()?;
    // The files are not those of the build any more.
    fs::write(place.join("refreshed"), "")?;
    Ok(count)
}

/// Keeps the current index and the one before it, which a server may still have open.
fn remove_old(folder: &Path, current: &str) {
    let mut old: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("index-") && n != current))
        .collect();
    old.sort();
    old.pop();
    for place in old {
        if let Err(e) = fs::remove_dir_all(&place) {
            tracing::warn!("cannot remove {}: {e}", place.display());
        }
    }
}

fn write_counts(path: &Path, counts: impl IntoIterator<Item = (String, u32)>) -> Result<()> {
    let mut counts: Vec<(String, u32)> = counts.into_iter().collect();
    counts.sort();
    let mut out = BufWriter::new(File::create(path)?);
    for (text, count) in counts {
        writeln!(out, "{text}\t{count}")?;
    }
    Ok(out.flush()?)
}

/// Reads all files, several at the same time.
fn each_file(files: &[PathBuf], work: impl Fn(u32, &Path) -> Result<()> + Sync) -> Result<()> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(files.len());
    std::thread::scope(|s| {
        let all: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| -> Result<()> {
                    loop {
                        let n = next.fetch_add(1, Relaxed);
                        let Some(file) = files.get(n) else { return Ok(()) };
                        work(n as u32, file).with_context(|| format!("in {}", file.display()))?;
                    }
                })
            })
            .collect();
        all.into_iter().try_for_each(|t| t.join().unwrap_or_else(|_| bail!("a thread stopped")))
    })
}

/// Where the newest copy of each page is. Older copies must not count for anything: their links
/// may be gone, and the page itself too. Link farms are left out as well.
fn newest(files: &[PathBuf]) -> Result<HashMap<u64, Place>> {
    let all: Mutex<HashMap<u64, Place>> = Mutex::default();
    let sites: Mutex<HashSet<u64>> = Mutex::default();
    let suspects: Mutex<Vec<Suspect>> = Mutex::default();
    each_file(files, |number, file| {
        let (mut found, mut hosts, mut looks) = (Vec::new(), HashSet::new(), Vec::new());
        for (line, page) in store::read(file)?.enumerate() {
            let Some(url) = address::clean(&page.url) else { continue };
            let place = Place {
                file: number,
                line: line as u32,
                fetched: page.fetched,
                gone: page.gone,
                article: page.mentions > 0,
                closed: page.closed,
            };
            let key = hash(&address::same_page_key(&url));
            hosts.insert(farms::site_of(&url));
            if let Some(look) = farms::suspect(&page, &url, key) {
                tracing::debug!("the shape of a link farm: {key} {url}");
                looks.push(look);
            }
            found.push((key, place));
        }
        sites.lock().unwrap_or_else(|e| e.into_inner()).extend(hosts);
        suspects.lock().unwrap_or_else(|e| e.into_inner()).extend(looks);
        let mut all = all.lock().unwrap_or_else(|e| e.into_inner());
        for (key, place) in found {
            let order = |p: &Place| (p.article, !p.closed, p.fetched, p.file, p.line);
            if all.get(&key).is_none_or(|p| order(p) < order(&place)) {
                all.insert(key, place);
            }
        }
        Ok(())
    })?;
    let mut all = all.into_inner().unwrap_or_else(|e| e.into_inner());
    let suspects = suspects.into_inner().unwrap_or_else(|e| e.into_inner());
    let farms = farms::farms(&suspects, &sites.into_inner().unwrap_or_else(|e| e.into_inner()));
    all.retain(|key, p| !p.gone && !farms.contains(key));
    farms.iter().for_each(|key| tracing::debug!("a link farm: {key}"));
    tracing::info!("left out {} pages of link farms", farms.len());
    Ok(all)
}

impl Gathered {
    fn is_newest(&self, key: u64, file: u32, line: usize) -> bool {
        self.places.get(&key).is_some_and(|p| (p.file, p.line) == (file, line as u32))
    }
}

fn gather(files: &[PathBuf], places: HashMap<u64, Place>) -> Result<Gathered> {
    let known = Gathered { places, ..Gathered::default() };
    let all = Mutex::new(Gathered::default());
    each_file(files, |number, file| {
        for (line, page) in store::read(file)?.enumerate() {
            let Some(url) = address::clean(&page.url) else { continue };
            let key = hash(&address::same_page_key(&url));
            if !known.is_newest(key, number, line) {
                continue;
            }
            let own_site = address::site(url.host_str().unwrap_or("")).to_string();
            let words = tokens::words(&page.body);
            let print = twins::print(&words);
            let mut plain: HashSet<String> = HashSet::new();
            for word in page.title.split_whitespace().chain(page.body.split_whitespace()) {
                let word = word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
                if (3..=24).contains(&word.chars().count()) && word.chars().all(char::is_alphabetic) {
                    plain.insert(word);
                }
            }
            let mut links: Vec<(String, u64, String, bool)> = Vec::new();
            let mut once = HashSet::new();
            for link in &page.links {
                let Some(target) = address::clean(&link.url) else { continue };
                let to = hash(&address::same_page_key(&target));
                if to != key && once.insert(to) {
                    links.push((
                        address::site(target.host_str().unwrap_or("")).to_string(),
                        to,
                        link.text.clone(),
                        link.nofollow,
                    ));
                }
            }
            let owner = Some(&page).filter(|p| p.mentions > 0).and_then(|p| address::clean(&official(p)?));
            let owner = owner.map(|site| (hash(&address::same_page_key(&site)), Owner::of(&page)));
            // All slow work is done. Only now take the lock.
            let mut g = all.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((site, owner)) = owner {
                let order = |o: &Owner| (o.mentions, std::cmp::Reverse(o.name.clone()));
                if g.owners.get(&site).is_none_or(|o| order(o) < order(&owner)) {
                    g.owners.insert(site, owner);
                }
            }
            if print != 0 {
                let twins = g.prints.entry(print).or_default();
                if !twins.iter().any(|t| t.0 == key) {
                    twins.push((key, own_site.clone(), page.url.len()));
                }
            }
            let ends = g.title_ends.entry(url.host_str().unwrap_or("").to_string()).or_default();
            ends.0 += 1;
            // A site with a new end on every page has no name there.
            if let Some(end) = suggest::title_site(&page.title)
                && (ends.1.len() < 500 || ends.1.contains_key(end))
            {
                *ends.1.entry(end.to_string()).or_default() += 1;
            }
            for word in plain {
                *g.words.entry(word).or_default() += 1;
            }
            // `vogue.it` and `vogue.fr` belong together. All of them link to `vogue.in` in their menus,
            // with the word "India", and that must not count as the opinion of a dozen sites.
            let own_name = site_name(&own_site);
            let own_hash = hash(&own_name);
            for (site, to, text, nofollow) in links {
                if site_name(&site) == own_name {
                    *g.inside.entry(to).or_default() += 1;
                } else if !nofollow {
                    g.graph.link(&own_site, &site);
                    let texts = g.anchors.entry(to).or_default();
                    // One vote and one text from each site.
                    if texts.len() < MAX_ANCHORS && !texts.iter().any(|(_, s)| *s == own_hash) {
                        texts.push((text, own_hash));
                    }
                }
            }
        }
        Ok(())
    })?;
    let gathered = all.into_inner().unwrap_or_else(|e| e.into_inner());
    Ok(Gathered { places: known.places, ..gathered })
}

/// Pages whose text is also on a better place. The best known site keeps it, then the page with
/// the shortest address.
fn copies(g: &Gathered, authority: &HashMap<String, f32>) -> HashSet<u64> {
    let mut out = HashSet::new();
    for same in g.prints.values().filter(|s| s.len() > 1) {
        let worth = |(key, site, length): &(u64, String, usize)| {
            let votes = g.anchors.get(key).map_or(0, Vec::len);
            (authority.get(site).copied().unwrap_or(0.0), votes, std::cmp::Reverse(*length), *key)
        };
        let best = same.iter().max_by(|a, b| worth(a).partial_cmp(&worth(b)).unwrap_or(std::cmp::Ordering::Equal));
        out.extend(same.iter().filter(|s| Some(s.0) != best.map(|b| b.0)).map(|s| s.0));
    }
    out
}

/// The official site of what an article is about. If the article names none, one of its other names may
/// be an address: `Hotstar.com`, if it is also called `Hotstar`.
fn official(page: &Page) -> Option<String> {
    if page.mentions == 0 {
        return None;
    }
    if let Some(site) = page.official() {
        return Some(site.to_string());
    }
    let title = tokens::name(suggest::title_name(&page.title));
    let is_called = |name: &str| title == name || page.names.iter().any(|n| tokens::name(n) == name);
    let mut hosts = page
        .names
        .iter()
        .map(|n| n.to_lowercase())
        .filter(|n| n.ends_with(".com") && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.'));
    hosts.find(|h| address::site(h) == h && is_called(&site_name(h))).map(|h| format!("https://{h}/"))
}

/// `github` for `github.com`, as one word in the form that searches have too.
pub fn site_name(host: &str) -> String {
    let label = address::site(host).split('.').next().unwrap_or("");
    tokens::name(&label.replace('-', ""))
}

/// How the index keeps the name of a person. No other name has a colon.
pub fn person_key(name: &str) -> String {
    format!("person:{}", tokens::plain(name).replace(|c: char| !c.is_alphanumeric(), ""))
}

/// All names of a site: `axis` and `axisbank` for `axis.bank.in`, where only banks can have a name.
pub fn site_names(host: &str) -> Vec<String> {
    let site = address::site(host);
    let bank = site.strip_suffix(".bank.in").or_else(|| site.strip_suffix(".bank"));
    let bank = bank.map(|name| tokens::name(&format!("{}bank", name.replace('-', ""))));
    [Some(site_name(host)), bank].into_iter().flatten().filter(|n| !n.is_empty()).collect()
}

/// `/in/en/`, `/en-us` or `/home`: where many sites send everybody who asks for `/`.
fn is_like_front(path: &str) -> bool {
    let place = |part: &str| {
        let (a, b) = part.split_once(['-', '_']).unwrap_or((part, "xx"));
        let short = |s: &str| s.len() == 2 && s.bytes().all(|b| b.is_ascii_alphabetic());
        short(a) && short(b)
    };
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        [one] => place(one) || matches!(*one, "home" | "landing"),
        [one, two] => place(one) && (place(two) || *two == "home"),
        _ => false,
    }
}

fn document(
    page: &Page,
    url: &Url,
    key: u64,
    g: &Gathered,
    authority: &HashMap<String, f32>,
) -> (TantivyDocument, Facts) {
    let (_, f) = schema::schema();
    let host = url.host_str().unwrap_or("");
    let words = tokens::words(&page.body);
    let (quality, faults) = if page.closed { (1.0, Vec::new()) } else { quality::quality(page, &words) };
    let anchors = g.anchors.get(&key);
    let mut names: HashMap<String, u32> = HashMap::new();
    for (text, _) in anchors.into_iter().flatten() {
        *names.entry(tokens::name(text)).or_default() += 1;
    }
    let mut names: Vec<(String, u32)> =
        names.into_iter().filter(|(n, c)| *c >= 2 && (2..=60).contains(&n.len())).collect();
    names.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    names.truncate(8);
    let facts = Facts {
        names,
        authority: authority.get(address::site(host)).copied().unwrap_or(0.0),
        votes: anchors.map_or(0, |a| a.len() as u32),
        inside: g.inside.get(&key).copied().unwrap_or(0),
        quality,
        faults: faults.into_iter().map(String::from).collect(),
        home: url.query().is_none()
            && (url.path() == "/"
                || is_like_front(url.path())
                    && matches!(page.lang.as_str(), "" | "en")
                    && url.join("/").is_ok_and(|f| !g.places.contains_key(&hash(&address::same_page_key(&f))))),
        trackers: page.signals.trackers,
        print: twins::print(&words),
        mentions: page.mentions,
        site: g.name_of(host),
        also: page.names.iter().filter(|_| !page.closed).map(|n| tokens::name(n)).filter(|n| !n.is_empty()).collect(),
        official: official(page),
        closed: page.closed,
        person: page.person.clone().filter(|_| !quality::adult(page)),
    };
    let mut d = TantivyDocument::default();
    d.add_text(f.url, url.as_str());
    let mut name = host;
    loop {
        d.add_text(f.sites, name);
        match name.split_once('.') {
            Some((_, rest)) if rest.contains('.') => name = rest,
            _ => break,
        }
    }
    d.add_text(f.title, &page.title);
    d.add_text(f.headings, page.headings.join("\n"));
    if !page.names.is_empty() {
        d.add_text(f.anchors, page.names.join("\n"));
    }
    if let Some(anchors) = anchors {
        // Each different text once: many links with the same text are already counted as votes.
        let mut texts: Vec<&str> = anchors.iter().map(|(t, _)| t.as_str()).filter(|t| !t.is_empty()).collect();
        texts.sort_unstable();
        texts.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        d.add_text(f.anchors, texts.join("\n"));
    }
    d.add_text(f.url_words, address::breadcrumb(url).replace(['.', '_', '-', '/'], " "));
    d.add_text(f.description, &page.description);
    d.add_text(f.body, &page.body);
    for (name, _) in &facts.names {
        d.add_text(f.names, name);
    }
    if page.mentions > 0 {
        d.add_text(f.names, tokens::name(suggest::title_name(&page.title)));
        facts.also.iter().for_each(|name| d.add_text(f.names, name));
    }
    if page.closed {
        page.names.iter().chain([&page.title]).for_each(|name| d.add_text(f.names, tokens::name(name)));
    }
    if facts.home {
        site_names(host).iter().for_each(|name| d.add_text(f.names, name));
    }
    if let Some(person) = &facts.person {
        // `cloves` is another name than `clove`, so these are not changed like the words of a text.
        let names: HashSet<String> = person.also.iter().chain([&person.name]).map(|n| person_key(n)).collect();
        names.iter().for_each(|name| d.add_text(f.names, name));
    }
    d.add_text(f.lang, &page.lang);
    d.add_bool(f.adult, quality::adult(page));
    if let Some(day) = page.published {
        d.add_i64(f.published, day);
    }
    d.add_text(f.facts, serde_json::to_string(&facts).unwrap_or_default());
    d.add_f64(f.standing, f64::from(facts.standing()));
    (d, facts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_sites() {
        assert_eq!(site_names("www.axis.bank.in"), ["axis", "axisbank"]);
        assert_eq!(site_names("onlinesbi.sbi.bank.in"), ["sbi", "sbibank"]);
        assert_eq!(site_names("docs.github.com"), ["github"]);
        assert_eq!(site_names("news.bbc.co.uk"), ["bbc"]);
    }

    #[test]
    fn front_pages_at_other_addresses() {
        for path in ["/in/en/", "/en-us", "/en_IN/", "/home", "/en/home"] {
            assert!(is_like_front(path), "{path}");
        }
        for path in ["/", "/help", "/in/help", "/en/us/x", "/in/en/safety", "/home/kit"] {
            assert!(!is_like_front(path), "{path}");
        }
    }

    #[test]
    fn an_address_among_the_names() {
        let site = |title: &str, names: &[&str]| {
            let names = names.iter().map(|n| n.to_string()).collect();
            official(&Page { title: format!("{title} - Wikipedia"), names, mentions: 50, ..Page::default() })
        };
        assert_eq!(site("Gmail", &["Google Mail", "Gmail.com"]).as_deref(), Some("https://gmail.com/"));
        assert_eq!(site("Disney+ Hotstar", &["Hotstar", "Hotstar.com"]).as_deref(), Some("https://hotstar.com/"));
        // Not every address is that of the thing itself.
        assert_eq!(site("Dot-com bubble", &["Dot com", "Pets.com"]), None);
        assert_eq!(site("Gmail", &["@gmail.com", "mail.gmail.com"]), None);
    }
}
