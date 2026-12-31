//! Answers a search.
//!
//! First the index chooses a few hundred pages by their words and their standing. Then those are
//! put in order with rules that would be too slow for all pages. Every rule that changes the
//! place of a page is written down in its result, so that people can see why it is there.

use crate::{
    build::Stats,
    facts::Facts,
    icons::Icons,
    meaning,
    photos::Photos,
    schema::{self, Fields},
    snippet::{self, Marked},
    spelling::Speller,
    suggest::Suggester,
    texts::Texts,
    tokens, twins,
    weights::Weights,
};
use anyhow::{Context, Result};
use clove_core::{address, query::Query};
use std::{
    collections::{HashMap, HashSet},
    fs,
    ops::Bound,
    path::{Path, PathBuf},
};
use tantivy::{
    DocId, Index, IndexReader, Score, SegmentReader, TantivyDocument, Term,
    collector::{Count, DocSetCollector, TopDocs},
    query::{
        BooleanQuery, BoostQuery, ConstScoreQuery, DisjunctionMaxQuery, Occur, PhraseQuery, Query as Lookup,
        RangeQuery, TermQuery,
    },
    schema::{Field, IndexRecordOption, Value},
};
use url::Url;

/// Pages that are looked at closely.
const CANDIDATES: usize = 300;
pub const PER_PAGE: usize = 10;

pub struct Searcher {
    reader: IndexReader,
    fields: Fields,
    speller: Speller,
    suggester: Suggester,
    pub stats: Stats,
    pub place: PathBuf,
    texts: Texts,
    icons: Icons,
    photos: Photos,
    pub weights: Weights,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Safe {
    #[default]
    On,
    Off,
}

#[derive(Debug, Clone, Default)]
pub struct Wishes {
    /// The first page is 0.
    pub page: usize,
    pub safe: Safe,
    /// Only pages in this language, and those whose language is not known.
    pub lang: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub url: String,
    pub crumbs: String,
    /// What the site calls itself.
    pub site: Option<String>,
    /// The icon of the site, as a small PNG.
    pub icon: Option<Vec<u8>>,
    pub title: Marked,
    pub snippet: Marked,
    pub published: Option<i64>,
    pub lang: String,
    pub trackers: u32,
    /// The site refuses our crawler, so nobody has looked at the page.
    pub closed: bool,
    pub score: f32,
    /// What helped or hurt this page, and by which factor.
    pub reasons: Vec<(String, f32)>,
}

#[derive(Debug, Clone, Default)]
pub struct Results {
    pub hits: Vec<Hit>,
    /// Pages in the index that fit.
    pub total: usize,
    pub more: bool,
    pub spelling: Option<String>,
    /// What an encyclopedia says about the thing with this name, or a person on their own site.
    pub about: Option<About>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct About {
    pub name: String,
    /// A few words, such as `Country in South Asia`.
    pub kind: String,
    pub text: String,
    pub url: String,
    pub official: Option<String>,
    /// The person says this on their own site. Nobody has checked it.
    pub own: bool,
    /// Their pages on other sites.
    pub links: Vec<String>,
    pub photo: Option<clove_crawl::photos::Photo>,
}

/// How many words of the search a page needs.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Look {
    All,
    Most,
    Any,
}

struct Candidate {
    url: Url,
    title: String,
    description: String,
    text_at: u64,
    lang: String,
    published: Option<i64>,
    facts: Facts,
    score: f32,
    reasons: Vec<(String, f32)>,
}

impl Searcher {
    /// Opens the current index in the folder.
    pub fn open(folder: &Path) -> Result<Searcher> {
        let name = fs::read_to_string(folder.join("current"))
            .with_context(|| format!("there is no index in {}", folder.display()))?;
        let place = folder.join(name.trim());
        let index = Index::open_in_dir(&place)?;
        schema::register(&index);
        let (_, fields) = schema::schema();
        let suggestions = read_counts(&place.join("suggestions.tsv"))?;
        let speller = Speller::new(read_counts(&place.join("words.tsv"))?)
            .with_names(suggestions.iter().map(|(name, known)| (name.as_str(), *known)));
        Ok(Searcher {
            reader: index.reader()?,
            fields,
            speller,
            suggester: Suggester::new(suggestions),
            stats: serde_json::from_slice(&fs::read(place.join("stats.json"))?)?,
            texts: Texts::open(&place)?,
            icons: Icons::open(&place)?,
            photos: Photos::open(&place)?,
            place,
            weights: Weights::default(),
        })
    }

    /// Reads the files that every search needs once, so that they are in memory before anybody waits
    /// for them. The places of words are left out: they are large, and few searches need the same.
    /// Returns how many bytes were read.
    pub fn warm(&self) -> Result<u64> {
        /// Small servers have little more than this to spare.
        const MOST: u64 = 450 << 20;
        let mut read = 0;
        for kind in ["fast", "fieldnorm", "store", "term", "idx"] {
            for entry in fs::read_dir(&self.place)? {
                let path = entry?.path();
                if path.extension().is_some_and(|e| e == kind) && read + fs::metadata(&path)?.len() <= MOST {
                    let mut from = std::io::BufReader::with_capacity(1 << 20, fs::File::open(&path)?);
                    read += std::io::copy(&mut from, &mut std::io::sink())?;
                }
            }
        }
        Ok(read)
    }

    /// Whether a newer index is ready.
    pub fn is_old(&self, folder: &Path) -> bool {
        fs::read_to_string(folder.join("current")).is_ok_and(|n| folder.join(n.trim()) != self.place)
    }

    pub fn suggest(&self, typed: &str, most: usize) -> Vec<&str> {
        self.suggester.complete(typed, most)
    }

    /// Whether the page with exactly this address is in the index.
    pub fn has_page(&self, address: &str) -> Result<bool> {
        Ok(self.reader.searcher().doc_freq(&Term::from_field_text(self.fields.url, address))? > 0)
    }

    /// Whether a page whose address starts like this is in the index.
    pub fn has_address(&self, start: &str) -> Result<bool> {
        for segment in self.reader.searcher().segment_readers() {
            let addresses = segment.inverted_index(self.fields.url)?;
            let mut found = addresses.terms().range().ge(start).into_stream()?;
            if found.advance() && found.key().starts_with(start.as_bytes()) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn search(&self, query: &Query, wishes: &Wishes) -> Result<Results> {
        if query.is_empty() {
            return Ok(Results::default());
        }
        let words: Vec<String> = query.words.iter().flat_map(|w| tokens::words(w)).collect();
        let (mut found, total) = self.candidates(query, &words, wishes, Look::All)?;
        self.order(&mut found, query, &words);
        // Few pages have every word. One that misses a word may still be a better answer than one that
        // has all of them somewhere.
        let needed = words.iter().filter(|w| !tokens::is_common(w)).count();
        let offices = meaning::offices(&words);
        // Official sites often say very little, so for a public service this always counts.
        if needed >= 3 && (found.len() < CANDIDATES || !offices.is_empty() || meaning::wants_service(&words)) {
            let (mut loose, _) = self.candidates(query, &words, wishes, Look::Most)?;
            let known: HashSet<String> = found.iter().map(|c| c.url.to_string()).collect();
            for c in loose.iter_mut().filter(|c| !known.contains(c.url.as_str())) {
                c.factor(self.weights.missing, "not all words are on the page");
            }
            self.order(&mut loose, query, &words);
            let better: HashSet<String> = loose.iter().map(|c| c.url.to_string()).collect();
            found.retain(|c| !better.contains(c.url.as_str()));
            loose.extend(found);
            found = loose;
        }
        // The office that issues a document often says so little that the first look misses it.
        if !offices.is_empty() && query.sites.is_empty() {
            let sites = offices.iter().map(|s| s.to_string()).collect();
            let there = Query { sites, ..query.clone() };
            let (mut own, _) = self.candidates(&there, &words, wishes, Look::Any)?;
            self.order(&mut own, query, &words);
            found.extend(own);
        }
        // `who is ann clove` wants the same as `ann clove`, and pages with such a title are good too.
        let plain = query.sites.is_empty() && query.phrases.is_empty();
        let asked = meaning::asked_about(&query.words).filter(|_| plain);
        let topic = asked.map(|(name, _)| Query { words: name.to_vec(), ..query.clone() });
        if let (Some((typed, person)), Some(topic)) = (asked, &topic) {
            let name: Vec<String> = typed.iter().flat_map(|w| tokens::words(w)).collect();
            let (mut own, _) = self.candidates(topic, &name, wishes, Look::All)?;
            self.order(&mut own, topic, &name);
            if person {
                own.extend(self.only_person(topic, &name, &typed.concat(), wishes, &own)?);
            }
            found.extend(own);
        }
        // `irctc login` is about a site. Its front page may be a form without the word `login`.
        if let Some(name) = meaning::site_to_visit(&words)
            && query.sites.is_empty()
        {
            let there = Query { words: name.to_vec(), ..query.clone() };
            let (mut own, _) = self.candidates(&there, name, wishes, Look::All)?;
            self.order(&mut own, &there, name);
            let joined = tokens::name(&name.join(" "));
            own.retain(|c| c.has(SERVICE) || c.facts.home && (c.has(OFFICIAL) || is_name_of(&c.url, &joined)));
            own.iter_mut()
                .for_each(|c| c.factor(self.weights.visit, "the search asks for this site, to do something there"));
            found.extend(own);
        }
        // The better score counts for a page that was found twice.
        found.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.url.cmp(&b.url)));
        let mut seen = HashSet::new();
        found.retain(|c| seen.insert(c.url.to_string()));
        let total = total.max(found.len());
        let found = if query.sites.is_empty() { mix(found, self.weights.same_site) } else { found };

        let about = if wishes.page == 0 { self.about(&found, topic.as_ref().unwrap_or(query)) } else { None };

        let wanted: HashSet<String> =
            query.visible_words().iter().flat_map(|w| tokens::words(w)).filter(|w| !tokens::is_common(w)).collect();
        let start = wishes.page * PER_PAGE;
        let more = found.len() > start + PER_PAGE;
        let hits = found
            .into_iter()
            .skip(start)
            .take(PER_PAGE)
            .map(|c| {
                // A result without its text is better than no results.
                let text = self.texts.read(c.text_at).unwrap_or_else(|e| {
                    tracing::error!("cannot read the text of a page: {e:#}");
                    String::new()
                });
                let icon = self.icons.get(c.url.host_str().unwrap_or(""));
                Hit { icon, ..c.show(&text, &wanted) }
            })
            .collect();
        let spelling = self.spelling(query, total);
        Ok(Results { hits, total, more, spelling, about })
    }

    /// The front page of somebody who goes by this name, if the search is `who is ann`. Many people are called
    /// Ann, so this is only for a name that no article has and only one person on their own site.
    fn only_person(
        &self,
        topic: &Query,
        name: &[String],
        typed: &str,
        wishes: &Wishes,
        found: &[Candidate],
    ) -> Result<Option<Candidate>> {
        let key = crate::build::person_key(typed);
        let known = |c: &Candidate| {
            let title = crate::suggest::title_name(&c.title);
            let short = title.split_once(" (").map_or(title, |t| t.0);
            c.facts.mentions >= KNOWN && crate::build::person_key(short) == key
        };
        if found.iter().any(known) {
            return Ok(None);
        }
        let searcher = self.reader.searcher();
        let term = TermQuery::new(Term::from_field_text(self.fields.names, &key), IndexRecordOption::Basic);
        let all = searcher.search(&term, &DocSetCollector)?;
        let [at] = all.into_iter().collect::<Vec<_>>()[..] else { return Ok(None) };
        let doc: TantivyDocument = searcher.doc(at)?;
        let address = doc.get_first(self.fields.url).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let Some(host) = Url::parse(&address).ok().and_then(|u| Some(u.host_str()?.to_string())) else {
            return Ok(None);
        };
        let there = Query { sites: vec![host], ..topic.clone() };
        let (mut own, _) = self.candidates(&there, name, wishes, Look::All)?;
        self.order(&mut own, &there, name);
        Ok(own.into_iter().find(|c| c.url.as_str() == address).map(|mut c| {
            c.factor(self.weights.only_person, PERSON);
            c
        }))
    }

    /// Only if an article near the top has exactly this name. A guess would be worse than nothing.
    fn about(&self, found: &[Candidate], query: &Query) -> Option<About> {
        let name = tokens::name(&query.words.join(" "));
        if found.first().is_some_and(|c| c.has(PERSON)) {
            return self.person(found, &name);
        }
        let article = found.iter().take(5).find(|c| {
            let title = tokens::name(crate::suggest::title_name(&c.title));
            c.facts.mentions >= KNOWN && (title == name || c.facts.also.contains(&name))
        });
        let Some(c) = article else { return self.person(found, &name) };
        let text = self.texts.read(c.text_at).ok()?;
        Some(About {
            name: crate::suggest::title_name(&c.title).to_string(),
            kind: c.description.clone(),
            text: snippet::shorten(text.lines().next()?, 420),
            url: c.url.to_string(),
            official: c.facts.official.clone(),
            own: false,
            links: Vec::new(),
            photo: self.photos.get(c.url.as_str()),
        })
    }

    /// The address has to have the name too: anybody can write any name on a page.
    fn person(&self, found: &[Candidate], name: &str) -> Option<About> {
        let mut near = found.iter().take(3).filter(|c| c.facts.home && (c.has(PERSON) || is_name_of(&c.url, name)));
        let (c, person) = near.find_map(|c| Some((c, c.facts.person.as_ref()?)))?;
        (c.has(PERSON) || tokens::name(&person.name) == name).then(|| About {
            name: person.name.clone(),
            kind: person.work.clone(),
            text: snippet::shorten(if person.text.is_empty() { &c.description } else { &person.text }, 420),
            url: c.url.to_string(),
            official: None,
            own: true,
            links: person.links.clone(),
            photo: self.photos.get(c.url.as_str()),
        })
    }

    fn spelling(&self, query: &Query, total: usize) -> Option<String> {
        // Someone who uses filters or quotes means what they wrote.
        let plain =
            query.phrases.is_empty() && query.sites.is_empty() && query.without.is_empty() && query.in_title.is_empty();
        if !plain || total > 2000 {
            return None;
        }
        self.speller.correct_all(&query.words.join(" "))
    }

    fn word(&self, field: Field, word: &str) -> Box<dyn Lookup> {
        Box::new(TermQuery::new(Term::from_field_text(field, word), IndexRecordOption::WithFreqs))
    }

    /// A page has the word if any part of it does. The best part counts, and the others a little.
    fn anywhere(&self, word: &str) -> Box<dyn Lookup> {
        let (f, w) = (&self.fields, &self.weights);
        let parts = [
            (f.title, w.title),
            (f.anchors, w.anchors),
            (f.headings, w.headings),
            (f.url_words, w.address),
            (f.description, w.body),
            (f.body, w.body),
        ];
        let mut all: Vec<Box<dyn Lookup>> = Vec::new();
        for (field, boost) in parts {
            all.push(Box::new(BoostQuery::new(self.word(field, word), boost)));
        }
        // Only in the short places. In the text they would find too much, and cost too much.
        let searcher = self.reader.searcher();
        for form in meaning::forms(word) {
            for (field, boost) in &parts[..4] {
                let term = Term::from_field_text(*field, &form);
                if searcher.doc_freq(&term).is_ok_and(|n| n > 0) {
                    all.push(Box::new(BoostQuery::new(self.word(*field, &form), boost * w.form)));
                }
            }
        }
        for place in meaning::country(word) {
            all.push(Box::new(ConstScoreQuery::new(self.word(f.sites, place), w.country)));
        }
        Box::new(DisjunctionMaxQuery::with_tie_breaker(all, w.others))
    }

    /// Words next to each other, in one of the fields.
    fn together(&self, words: &[String], fields: &[(Field, f32)], slop: u32) -> Option<Box<dyn Lookup>> {
        if words.is_empty() {
            return None;
        }
        let parts = fields.iter().map(|(field, boost)| -> Box<dyn Lookup> {
            if let [one] = words {
                return Box::new(BoostQuery::new(self.word(*field, one), *boost));
            }
            let terms = words.iter().enumerate().map(|(i, w)| (i, Term::from_field_text(*field, w))).collect();
            Box::new(BoostQuery::new(Box::new(PhraseQuery::new_with_offset_and_slop(terms, slop)), *boost))
        });
        Some(Box::new(DisjunctionMaxQuery::with_tie_breaker(parts.collect(), 0.2)))
    }

    fn lookup(&self, query: &Query, words: &[String], wishes: &Wishes, look: Look) -> BooleanQuery {
        let (f, w) = (&self.fields, &self.weights);
        let text_fields = [(f.title, 3.0), (f.headings, 1.4), (f.anchors, 2.0), (f.description, 1.0), (f.body, 1.0)];
        let mut all: Vec<(Occur, Box<dyn Lookup>)> = Vec::new();

        // If there are only common words, as in "the who", they are what is meant.
        let only_common = words.iter().all(|w| tokens::is_common(w));
        let mut needed: Vec<(Occur, Box<dyn Lookup>)> = Vec::new();
        for word in words {
            if only_common || !tokens::is_common(word) {
                needed.push((
                    if look == Look::Any || look == Look::Most && meaning::country(word).is_empty() {
                        Occur::Should
                    } else {
                        Occur::Must
                    },
                    self.anywhere(word),
                ));
            } else {
                all.push((Occur::Should, Box::new(BoostQuery::new(self.anywhere(word), 0.2))));
            }
        }
        if !needed.is_empty() {
            let n = needed.len();
            let group = if look == Look::Any {
                BooleanQuery::with_minimum_required_clauses(needed, 1)
            } else if look == Look::Most {
                // A country is never left out: the rules of another one would mislead.
                let free = needed.iter().filter(|(occur, _)| *occur == Occur::Should).count();
                BooleanQuery::with_minimum_required_clauses(needed, free.saturating_sub((n / 3).max(1)))
            } else {
                BooleanQuery::new(needed)
            };
            all.push((Occur::Must, Box::new(group)));
        }
        // Words that stand together on the page as they do in the search.
        for pair in words.windows(2).filter(|p| !p.iter().all(|w| tokens::is_common(w))) {
            let near =
                self.together(pair, &[(f.title, w.pair_title), (f.anchors, w.pair_body), (f.body, w.pair_body)], 1);
            all.extend(near.map(|q| (Occur::Should, q)));
        }
        // Without this, the front page of a large site is lost among its own pages, which all
        // have the name of the site in their titles.
        let joined = tokens::name(&query.words.join(" "));
        if !joined.is_empty() {
            let named = ConstScoreQuery::new(self.word(f.names, &joined), w.named);
            all.push((Occur::Should, Box::new(named)));
        }
        for phrase in &query.phrases {
            all.extend(self.together(&tokens::words(phrase), &text_fields, 0).map(|q| (Occur::Must, q)));
        }
        for text in &query.in_title {
            all.extend(self.together(&tokens::words(text), &[(f.title, 3.0)], 0).map(|q| (Occur::Must, q)));
        }
        for text in &query.in_url {
            all.extend(self.together(&tokens::words(text), &[(f.url_words, 1.0)], 0).map(|q| (Occur::Must, q)));
        }
        for text in query.without.iter().chain(&query.without_phrases) {
            all.extend(self.together(&tokens::words(text), &text_fields, 0).map(|q| (Occur::MustNot, q)));
        }
        if !query.sites.is_empty() {
            let sites = query.sites.iter().map(|s| (Occur::Should, self.word(f.sites, s))).collect();
            all.push((Occur::Must, Box::new(BoostQuery::new(Box::new(BooleanQuery::new(sites)), 0.01))));
        }
        for site in &query.without_sites {
            all.push((Occur::MustNot, self.word(f.sites, site)));
        }
        if let Some(lang) = &query.lang {
            all.push((Occur::Must, Box::new(BoostQuery::new(self.word(f.lang, lang), 0.01))));
        }
        if let Some(lang) = &wishes.lang {
            // A page whose language nobody knows may be the one that is meant.
            let fits = Vec::from([lang.as_str(), ""].map(|l| (Occur::Should, self.word(f.lang, l))));
            all.push((Occur::Must, Box::new(BoostQuery::new(Box::new(BooleanQuery::new(fits)), 0.01))));
        }
        if query.after.is_some() || query.before.is_some() {
            let day = |d: i64| Term::from_field_i64(f.published, d);
            let from = query.after.map_or(Bound::Unbounded, |d| Bound::Included(day(d)));
            let to = query.before.map_or(Bound::Unbounded, |d| Bound::Excluded(day(d)));
            all.push((Occur::Must, Box::new(BoostQuery::new(Box::new(RangeQuery::new(from, to)), 0.01))));
        }
        if wishes.safe == Safe::On {
            let adult = TermQuery::new(Term::from_field_bool(f.adult, true), IndexRecordOption::Basic);
            all.push((Occur::MustNot, Box::new(adult)));
        }
        BooleanQuery::new(all)
    }

    fn candidates(
        &self,
        query: &Query,
        words: &[String],
        wishes: &Wishes,
        look: Look,
    ) -> Result<(Vec<Candidate>, usize)> {
        let searcher = self.reader.searcher();
        let lookup = self.lookup(query, words, wishes, look);
        let power = self.weights.standing;
        let top = TopDocs::with_limit(CANDIDATES).tweak_score(move |segment: &SegmentReader| {
            let standing = segment.fast_fields().f64("standing").ok().map(|c| c.first_or_default_col(1.0));
            move |doc: DocId, score: Score| {
                score * standing.as_ref().map_or(1.0, |s| (s.get_val(doc) as Score).powf(power))
            }
        });
        let (top, total) = searcher.search(&lookup, &(top, Count))?;
        let f = &self.fields;
        let best = top.first().map_or(1.0, |t| t.0).max(f32::MIN_POSITIVE);
        let mut out = Vec::with_capacity(top.len());
        for (score, address) in top {
            let doc: TantivyDocument = searcher.doc(address)?;
            let text = |field: Field| doc.get_first(field).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let Ok(url) = Url::parse(&text(f.url)) else { continue };
            let facts: Facts = serde_json::from_str(&text(f.facts)).unwrap_or_default();
            out.push(Candidate {
                url,
                title: text(f.title),
                description: text(f.description),
                text_at: doc.get_first(f.text_at).and_then(|v| v.as_u64()).unwrap_or(u64::MAX),
                lang: text(f.lang),
                published: doc.get_first(f.published).and_then(|v| v.as_i64()),
                reasons: first_reasons(&facts, score / best),
                facts,
                score: score / best,
            });
        }
        Ok((out, total))
    }

    fn order(&self, found: &mut [Candidate], query: &Query, words: &[String]) {
        let w = &self.weights;
        let mut wanted: Vec<String> = words.to_vec();
        wanted.extend(query.phrases.iter().flat_map(|p| tokens::words(p)));
        let meaning: Vec<&String> = wanted.iter().filter(|w| !tokens::is_common(w)).collect();
        let joined = tokens::name(&query.words.iter().chain(&query.phrases).cloned().collect::<Vec<_>>().join(" "));
        // Someone who types the name of a thing often wants its own site more than an article about it.
        let official: HashSet<String> = found
            .iter()
            .filter(|c| c.facts.mentions >= KNOWN && !joined.is_empty())
            .filter(|c| {
                let title = crate::suggest::title_name(&c.title);
                // `Rust (programming language)` is one of the things called Rust.
                let short = title.split_once(" (").map_or(title, |t| t.0);
                tokens::name(short) == joined || tokens::name(title) == joined || c.facts.also.contains(&joined)
            })
            .filter_map(|c| Some(address::same_page_key(&address::clean(c.facts.official.as_ref()?)?)))
            .collect();
        let service_page = meaning::service_page(&joined).and_then(address::clean).map(|u| address::same_page_key(&u));
        // Many sites have the same page in dozens of languages.
        let any_language = query.lang.is_none() && joined.is_ascii();
        let english: HashSet<String> = found
            .iter()
            .filter(|c| any_language && c.lang == "en")
            .map(|c| address::site(c.url.host_str().unwrap_or("")).to_string())
            .collect();
        let asks_how = meaning::wants_instructions(words);
        let service = meaning::wants_service(words);
        let offices = meaning::offices(words);
        let searcher = self.reader.searcher();
        let pages = searcher.num_docs() as f32 + 1.0;
        // A country counts by the site too, so its name need not be in the title.
        let weighed: Vec<(String, Vec<String>, f32)> = wanted
            .iter()
            .filter(|w| !tokens::is_common(w) && meaning::country(w).is_empty())
            .map(|word| {
                let term = Term::from_field_text(self.fields.body, word);
                let there = searcher.doc_freq(&term).unwrap_or(0) as f32 + 1.0;
                (word.clone(), meaning::forms(word), (pages / there).ln().max(0.1))
            })
            .collect();
        let topic: Vec<_> = weighed.iter().filter(|w| !meaning::is_action(&w.0)).cloned().collect();
        for c in found.iter_mut() {
            let key = address::same_page_key(&c.url);
            // `uber.com` sends everybody on to a page such as `/in/en/`.
            let front = || c.url.join("/").is_ok_and(|f| official.contains(&address::same_page_key(&f)));
            if service_page.as_ref() == Some(&key) {
                c.factor(w.service_page, SERVICE);
                c.fine_with_little_text();
            } else if official.contains(&key) || c.facts.home && front() {
                c.factor(w.official, OFFICIAL);
                c.fine_with_little_text();
            }
            let title = tokens::words(crate::suggest::title_name(&c.title));
            let title_words = tokens::words(&c.title);
            let instructions = asks_how && meaning::gives_instructions(&title_words);
            let whole_title: HashSet<String> = title_words.into_iter().collect();
            let mut short_places = whole_title.clone();
            short_places.extend(meaning::address_words(c.url.path()));
            let host = c.url.host_str().unwrap_or("");
            let issues = offices.iter().any(|o| host == *o || host.strip_suffix(o).is_some_and(|h| h.ends_with('.')));
            if (service && meaning::is_government(host)) || issues {
                // `passportindia.gov.in` is about passports.
                let named = |w: &&(String, Vec<String>, f32)| w.0.len() >= 4 && host.contains(&w.0);
                short_places.extend(topic.iter().filter(named).map(|w| w.0.clone()));
            }
            let share = meaning::share(&weighed, &short_places);
            if share > 0.0 && !(c.facts.home && weighed.len() == 1) {
                c.factor(1.0 + w.title_share * share, "words of the search are in its title or address");
            }
            if instructions && share >= 0.5 {
                c.factor(w.how_to, "it says how to do something");
            } else if asks_how
                && (c.facts.mentions > 0 || address::site(c.url.host_str().unwrap_or("")) == "wikipedia.org")
            {
                c.factor(w.how_to_article, "an article about the thing, not about how to do it");
            }
            // Services for citizens often start at a longer address, with a title such as `Member Home`.
            let entrance = c.url.path() == "/" || whole_title.contains("home");
            if issues && (entrance || meaning::share(&topic, &short_places) > 0.0) {
                c.factor(w.office, "the office that issues this");
                c.fine_with_little_text();
            } else if service && meaning::is_foreign(words, c.url.host_str().unwrap_or("")) {
                c.factor(w.foreign, "an office of another country");
            } else if service && meaning::is_elsewhere(words, c.url.host_str().unwrap_or(""), &short_places) {
                c.factor(w.elsewhere, "its title does not name the country");
            } else if service
                && meaning::share(&topic, &short_places) >= 0.5
                && meaning::is_government(c.url.host_str().unwrap_or(""))
            {
                c.factor(w.service, "a public office, for a public service");
                c.fine_with_little_text();
            }
            if !wanted.is_empty() && title == wanted {
                c.factor(w.exact_title, "its title is exactly the search");
            } else if !meaning.is_empty() && meaning.iter().all(|w| whole_title.contains(*w)) {
                c.factor(w.words_in_title, "all words are in its title");
            }
            if let Some((_, sites)) = c.facts.names.iter().find(|(name, _)| *name == joined) {
                let by = 1.0 + w.called * ((*sites as f32).ln_1p() / 21f32.ln()).min(1.0);
                c.factor(by, &format!("{sites} other sites call it by these words"));
            }
            if c.facts.also.contains(&joined) {
                c.factor(w.also, "another name of what this article is about");
            }
            if is_name_of(&c.url, &joined) && !joined.is_empty() {
                // Someone who types the name of a site nearly always wants to go there.
                let trust = 1.0 + w.front_page_trust * c.facts.authority;
                if c.facts.home {
                    c.factor(w.front_page * trust, "the front page of the site with this name");
                } else {
                    c.factor(1.0 + 0.2 * c.facts.authority, "on the site with this name");
                }
            }
            if english.contains(address::site(c.url.host_str().unwrap_or(""))) && is_translation(&c.url, &c.lang) {
                c.factor(w.translation, "a translation, and the site has pages in English that fit");
            }
        }
        found.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.url.cmp(&b.url)));
    }
}

const OFFICIAL: &str = "the official site, as an article with this name says";
const PERSON: &str = "the site of the only person here who goes by this name";
const SERVICE: &str = "the page of the service with this name";

/// Articles with fewer links from others are not used to say what a name means.
pub const KNOWN: u32 = 20;

/// Reasons that were already part of the first choice.
fn first_reasons(facts: &Facts, text: f32) -> Vec<(String, f32)> {
    let mut out = vec![("how well its words fit, with its standing".to_string(), text)];
    if facts.votes > 0 {
        let noun = if facts.votes == 1 { "site links" } else { "sites link" };
        out.push((format!("{} other {noun} to this page", facts.votes), 1.0 + 0.5 * facts.vote_share()));
    }
    if facts.mentions > 0 {
        out.push((
            format!("{} other articles link to this article", facts.mentions),
            1.0 + 0.5 * facts.mention_share(),
        ));
    }
    if facts.authority >= 0.05 {
        out.push(("other sites link to this site".into(), 1.0 + 0.6 * facts.authority));
    }
    if facts.quality < 1.0 {
        out.push((facts.faults.join(", "), facts.quality));
    }
    out
}

/// `github` is the name of `github.com` and `docs.github.com`; `new york times` of
/// `newyorktimes.com`.
fn is_name_of(url: &Url, joined: &str) -> bool {
    let host = url.host_str().unwrap_or("");
    let site = address::site(host);
    crate::build::site_names(host).iter().any(|n| n == joined) || site.replace('.', "") == joined
}

/// `/de/donate`, `/zh_CN/` or `de.example.org`, on a page that is not in English. Which language it is
/// does not matter: Malay is easily taken for Indonesian.
fn is_translation(url: &Url, lang: &str) -> bool {
    let is_code = |part: &str| {
        let code = part.split(['-', '_']).next().unwrap_or("");
        code.len() == 2 && code.bytes().all(|b| b.is_ascii_alphabetic()) && matches!(part.len(), 2 | 5 | 7)
    };
    let host = url.host_str().unwrap_or("");
    !matches!(lang, "" | "en")
        && (url.path().split('/').any(is_code) || host.split_once('.').is_some_and(|(first, _)| is_code(first)))
}

#[test]
fn addresses_of_translations() {
    let is = |url: &str, lang: &str| is_translation(&Url::parse(url).unwrap(), lang);
    assert!(is("https://a.org/de/", "de") && is("https://a.org/ms/donate", "id") && is("https://a.org/zh_CN/x", "zh"));
    assert!(is("https://de.a.org/", "de") && is("https://a.org/intl/zh-Hans/", "zh"));
    assert!(!is("https://a.org/de/", "en") && !is("https://a.org/ca/", "") && !is("https://a.org/ueber-uns", "de"));
}

/// Puts different sites near the top and leaves out near copies. The third page of one site has
/// to be clearly better than the first page of another.
fn mix(found: Vec<Candidate>, same_site: f32) -> Vec<Candidate> {
    let mut left: Vec<Option<Candidate>> = found.into_iter().map(Some).collect();
    let mut taken: HashMap<String, i32> = HashMap::new();
    let mut prints: Vec<u64> = Vec::new();
    let mut out: Vec<Candidate> = Vec::new();
    loop {
        let mut best: Option<(usize, f32)> = None;
        for (i, c) in left.iter().enumerate() {
            let Some(c) = c else { continue };
            // The list is sorted, so nothing further down can win any more.
            if best.is_some_and(|(_, s)| c.score <= s) {
                break;
            }
            let count = taken.get(address::site(c.url.host_str().unwrap_or(""))).copied().unwrap_or(0);
            let score = c.score * same_site.powi(count);
            if best.is_none_or(|(_, s)| score > s) {
                best = Some((i, score));
            }
        }
        let Some(c) = best.and_then(|(i, _)| left[i].take()) else { return out };
        if prints.iter().any(|p| twins::are_twins(*p, c.facts.print)) {
            continue;
        }
        prints.push(c.facts.print);
        *taken.entry(address::site(c.url.host_str().unwrap_or("")).to_string()).or_default() += 1;
        out.push(c);
    }
}

impl Candidate {
    fn factor(&mut self, by: f32, why: &str) {
        self.score *= by;
        self.reasons.push((why.to_string(), by));
    }

    fn has(&self, reason: &str) -> bool {
        self.reasons.iter().any(|(why, _)| why == reason)
    }

    /// The start page of an office or a service is often a form with hardly any text.
    fn fine_with_little_text(&mut self) {
        if self.facts.votes > 0 && self.facts.faults.len() == 1 && self.facts.faults[0] == crate::quality::LITTLE_TEXT {
            self.factor(1.0 / self.facts.quality, "little text is fine for an official page that others link to");
        }
    }

    fn show(self, text: &str, wanted: &HashSet<String>) -> Hit {
        let title = if self.title.trim().is_empty() { address::breadcrumb(&self.url) } else { self.title };
        Hit {
            crumbs: address::breadcrumb(&self.url),
            site: self.facts.site,
            icon: None,
            url: self.url.into(),
            title: snippet::mark(&title, wanted),
            snippet: if self.facts.closed {
                snippet::mark(&self.description, wanted)
            } else {
                snippet::snippet(text, &self.description, wanted)
            },
            published: self.published,
            lang: self.lang,
            trackers: self.facts.trackers,
            closed: self.facts.closed,
            score: self.score,
            reasons: self.reasons,
        }
    }
}

fn read_counts(path: &Path) -> Result<Vec<(String, u32)>> {
    let text = fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    Ok(text
        .lines()
        .filter_map(|l| l.rsplit_once('\t'))
        .filter_map(|(t, n)| Some((t.to_string(), n.parse().ok()?)))
        .collect())
}
