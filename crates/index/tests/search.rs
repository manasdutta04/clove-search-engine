//! Builds a small index and searches it.

use clove_core::{
    day,
    page::{Link, Page, Person, Signals},
    query::Query,
};
use clove_crawl::store::Store;
use clove_index::{
    build,
    search::{Hit, Results, Safe, Searcher, Wishes},
};
use std::sync::LazyLock;

fn page(url: &str, title: &str, body: &str, links: &[(&str, &str)]) -> Page {
    // Every page gets words of its own, so that they do not count as copies.
    let own: String = (0..60).map(|n| format!("w{}x{n} ", url.bytes().map(u32::from).sum::<u32>())).collect();
    Page {
        url: url.into(),
        title: title.into(),
        body: format!("{body}\n{own}"),
        lang: "en".into(),
        fetched: 1,
        links: links.iter().map(|(u, t)| Link { url: u.to_string(), text: t.to_string(), nofollow: false }).collect(),
        ..Page::default()
    }
}

struct Built {
    _dir: tempfile::TempDir,
    searcher: Searcher,
}

static INDEX: LazyLock<Built> = LazyLock::new(|| {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    let mut pages = vec![
        page("https://github.com/", "Build software together", "Millions of developers.", &[]),
        page("https://github.com/features", "Features of GitHub", "GitHub github github github.", &[]),
        page(
            "https://blog.example.net/about-github",
            "About GitHub, why GitHub is github",
            "github github github github",
            &[("https://github.com/", "code host")],
        ),
        page(
            "https://spice.org/clove",
            "Clove - Spice Encyclopedia",
            "The clove tree grows in Indonesia. Cloves are flower buds.",
            &[],
        ),
        page(
            "https://garden.org/trees",
            "Trees of the garden",
            "Oak, clove and many a tree. The tree on the left is an oak.",
            &[("https://spice.org/clove", "clove")],
        ),
        page("https://news.org/old", "Spice trade report", "A report about the spice trade and nutmeg.", &[]),
        page(
            "https://news.org/new",
            "Spice trade report update",
            "A new report about the spice trade and nutmeg prices.",
            &[],
        ),
        page("https://adult.example.com/", "Nutmeg pictures", "nutmeg nutmeg", &[]),
        page("https://de.example.org/nelke", "Die Nelke", "Die Nelke ist eine Blume im Garten und nutmeg.", &[]),
        page("https://cpp.org/", "C++ reference", "A reference for C++ templates.", &[]),
        page("https://c.org/", "C reference", "A reference for the C language.", &[]),
    ];
    pages[5].published = day::parse_day("2020-01-01");
    pages[6].published = day::parse_day("2024-06-01");
    pages[7].signals = Signals { adult: true, ..Signals::default() };
    pages[8].lang = "de".into();
    for n in 0..12 {
        pages.push(page(
            &format!("https://many.com/{n}"),
            &format!("Saffron part {n}"),
            "All about saffron. saffron saffron",
            &[("https://github.com/", "GitHub")],
        ));
        pages.push(page(
            &format!("https://fan{n}.com/"),
            "A fan page",
            "I like code and python tutorial pages.",
            &[("https://github.com/", "GitHub"), ("https://spice.org/clove", "Clove")],
        ));
    }
    pages.push(page("https://few.org/saffron", "Growing saffron", "How to grow saffron at home.", &[]));
    // The same text on two sites. The better known one stays.
    let long: String = (0..200).map(|n| format!("cardamom{n} text ")).collect();
    for url in ["https://spice.org/cardamom", "https://copycat.biz/cardamom"] {
        let mut p = page(url, "Cardamom guide", "", &[]);
        p.body = long.clone();
        pages.push(p);
    }
    // An older copy of a page, stored last.
    let mut old = page("http://www.spice.org/clove/", "Old title nobody wants", "outdated", &[]);
    old.fetched = 0;
    pages.push(old);
    // A page that was deleted later.
    pages.push(page("https://news.org/gone", "Vanished story", "vanishedword", &[]));
    pages.push(Page { url: "https://news.org/gone".into(), fetched: 9, gone: true, ..Page::default() });
    pages.iter().for_each(|p| store.add(p).unwrap());
    store.close().unwrap();
    build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let searcher = Searcher::open(&dir.path().join("index")).unwrap();
    Built { _dir: dir, searcher }
});

#[test]
fn sister_sites_do_not_vote_for_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    for end in ["it", "fr", "de", "es"] {
        let url = format!("https://glossy.{end}/");
        store
            .add(&page(&url, "Glossy", "Fashion", &[("https://glossy.in/", "India"), ("https://shop.org/", "Shop")]))
            .unwrap();
    }
    store.add(&page("https://glossy.in/", "Glossy", "Fashion", &[])).unwrap();
    store.add(&page("https://shop.org/", "Things", "Things", &[])).unwrap();
    store.close().unwrap();
    build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let searcher = Searcher::open(&dir.path().join("index")).unwrap();
    let find = |search: &str| searcher.search(&Query::parse(search), &Wishes::default()).unwrap().hits;
    assert!(find("india").is_empty());
    // To others they are one voice.
    let shop = &find("shop")[0];
    assert!(shop.reasons.iter().any(|(why, _)| why == "1 other site links to this page"), "{:?}", shop.reasons);
}

#[test]
fn an_encyclopedia_tells_what_a_name_is() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    let article = |url: &str, title: &str, body: &str, mentions, names: &[&str]| Page {
        names: names.iter().map(|n| n.to_string()).collect(),
        mentions,
        description: "Country in South Asia".into(),
        ..page(url, title, body, &[("https://www.india.gov.in/", "India")])
    };
    store
        .add(&article(
            "https://en.wikipedia.org/wiki/India",
            "India - Wikipedia",
            "India is a country in South Asia.\nIt is large.",
            90_000,
            &["Bharat", "Republic of India"],
        ))
        .unwrap();
    store.add(&article("https://en.wikipedia.org/wiki/Indiana", "Tiny - Wikipedia", "Hardly known.", 3, &[])).unwrap();
    store.add(&page("https://fashion.org/india", "India fashion", "India india india", &[])).unwrap();
    store.close().unwrap();
    build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let searcher = Searcher::open(&dir.path().join("index")).unwrap();
    let find =
        |search: &str, page| searcher.search(&Query::parse(search), &Wishes { page, ..Wishes::default() }).unwrap();
    for name in ["india", "Bharat", "republic of india"] {
        let found = find(name, 0);
        assert_eq!(found.hits[0].url, "https://en.wikipedia.org/wiki/India", "{name}");
        let about = found.about.expect(name);
        assert_eq!((about.name.as_str(), about.kind.as_str()), ("India", "Country in South Asia"));
        assert_eq!(about.text, "India is a country in South Asia.");
        assert_eq!(about.official.as_deref(), Some("https://www.india.gov.in/"));
    }
    // Not for more than the name, not for hardly known things, and not on later pages.
    assert!(find("india fashion", 0).about.is_none());
    assert!(find("tiny", 0).about.is_none());
    assert!(find("india", 1).about.is_none());
}

#[test]
fn a_site_has_the_name_that_it_gives_itself() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    for n in 0..4 {
        store.add(&page(&format!("https://a.org/{n}"), &format!("Alpha {n} | The A-Team"), "x", &[])).unwrap();
        store.add(&page(&format!("https://b.org/{n}"), &format!("Beta {n} - part {n}"), "x", &[])).unwrap();
    }
    store.close().unwrap();
    build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let searcher = Searcher::open(&dir.path().join("index")).unwrap();
    let first = |search: &str| searcher.search(&Query::parse(search), &Wishes::default()).unwrap().hits.remove(0).site;
    assert_eq!(first("alpha").as_deref(), Some("The A-Team"));
    assert_eq!(first("beta"), None);
}

#[test]
fn an_imported_article_wins_over_a_visit() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    let url = "https://en.wikipedia.org/wiki/World_War_II";
    let article = page(url, "World War II - Wikipedia", "A global conflict.", &[]);
    store.add(&Page { mentions: 9000, names: vec!["World War 2".into()], fetched: 1, ..article }).unwrap();
    store.add(&Page { fetched: 2, ..page(url, "World War II - Wikipedia", "Jump to content.", &[]) }).unwrap();
    store.close().unwrap();
    build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let searcher = Searcher::open(&dir.path().join("index")).unwrap();
    let found = searcher.search(&Query::parse("world war 2"), &Wishes::default()).unwrap();
    assert_eq!((found.total, found.hits[0].url.as_str()), (1, url));
}

#[test]
fn the_official_site_comes_before_the_article_about_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    let about = Page {
        mentions: 5000,
        ..page(
            "https://en.wikipedia.org/wiki/Paper_Archive_(library)",
            "Paper Archive (library) - Wikipedia",
            "Paper Archive is a library. The Paper Archive has paper.",
            &[("https://paper.example/", "Paper Archive")],
        )
    };
    store.add(&about).unwrap();
    store.add(&page("https://www.paper.example/", "Paper Archive: free books", "Read books.", &[])).unwrap();
    store.add(&page("https://other.example/", "Paper Archive review", "About the paper archive.", &[])).unwrap();
    store.close().unwrap();
    build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let searcher = Searcher::open(&dir.path().join("index")).unwrap();
    let find = |search: &str| searcher.search(&Query::parse(search), &Wishes::default()).unwrap().hits;
    assert!(searcher.warm().unwrap() > 0);
    let hits = find("paper archive");
    assert_eq!(hits[0].url, "https://www.paper.example/");
    assert!(hits[0].reasons.iter().any(|r| r.0.starts_with("the official site")));
    // Only for the name itself.
    assert!(find("paper archive review").iter().all(|h| h.reasons.iter().all(|r| !r.0.starts_with("the official"))));
}

#[test]
fn several_crawls_make_one_index_and_old_copies_do_not_count() {
    let dir = tempfile::tempdir().unwrap();
    let place = |name: &str| dir.path().join(name);
    let long: String = (0..200).map(|n| format!("fennel{n} text ")).collect();
    let write = |name: &str, pages: Vec<Page>| {
        let mut store = Store::open(&place(name)).unwrap();
        pages.iter().for_each(|p| store.add(p).unwrap());
        store.close().unwrap();
    };
    let link = [("https://target.org/", "Vetiver")];
    let at = |fetched: i64, p: Page| Page { fetched, ..p };
    write(
        "one",
        vec![
            at(1, page("https://a.org/", "Old", "It links to a page.", &link)),
            at(1, page("https://target.org/", "Target", "A target page.", &[])),
            // Better known than its copy, but not there any more.
            at(1, page("https://b.org/", "Fennel", &long, &[])),
        ],
    );
    write(
        "two",
        vec![
            at(2, page("https://a.org/", "New", "It links to nothing now.", &[])),
            Page { gone: true, ..at(2, page("https://b.org/", "", "", &[])) },
            at(2, page("https://copy-of-b.org/fennel", "Fennel", &long, &[])),
        ],
    );
    build::build(&[place("one"), place("two")], &place("index")).unwrap();
    let searcher = Searcher::open(&place("index")).unwrap();
    let urls = |search: &str| -> Vec<String> {
        let found = searcher.search(&Query::parse(search), &Wishes::default()).unwrap();
        found.hits.into_iter().map(|h| h.url).collect()
    };
    assert_eq!(urls("target page"), ["https://target.org/"]);
    assert!(urls("vetiver").is_empty(), "the link is not there any more");
    assert_eq!(urls("fennel"), ["https://copy-of-b.org/fennel"]);
}

fn find(search: &str, wishes: &Wishes) -> Results {
    INDEX.searcher.search(&Query::parse(search), wishes).unwrap()
}

fn urls(search: &str) -> Vec<String> {
    find(search, &Wishes::default()).hits.into_iter().map(|h| h.url).collect()
}

#[test]
fn the_name_of_a_site_leads_to_its_front_page() {
    assert_eq!(urls("github")[0], "https://github.com/");
}

#[test]
fn an_exact_title_with_votes_wins() {
    assert_eq!(urls("clove")[0], "https://spice.org/clove");
    assert_eq!(urls("cloves tree")[0], "https://spice.org/clove");
}

#[test]
fn only_the_newest_copy_of_a_page_is_there() {
    assert!(urls("outdated").is_empty());
    assert!(urls("vanishedword").is_empty());
}

#[test]
fn the_same_text_is_shown_once() {
    assert_eq!(urls("cardamom guide"), ["https://spice.org/cardamom"]);
}

#[test]
fn filters_work() {
    assert_eq!(urls("spice trade after:2023"), ["https://news.org/new"]);
    assert_eq!(urls("spice trade before:2023"), ["https://news.org/old"]);
    assert_eq!(urls("github site:example.net"), ["https://blog.example.net/about-github"]);
    assert!(!urls("github -site:github.com").iter().any(|u| u.contains("//github.com")));
    assert_eq!(urls("\"spice trade report update\""), ["https://news.org/new"]);
    assert_eq!(urls("spice trade -update"), ["https://news.org/old"]);
    assert_eq!(urls("nutmeg lang:de"), ["https://de.example.org/nelke"]);
    assert_eq!(urls("intitle:cardamom"), ["https://spice.org/cardamom"]);
    assert_eq!(urls("site:cpp.org"), ["https://cpp.org/"]);
}

#[test]
fn names_with_signs_are_names() {
    assert_eq!(urls("c++ reference"), ["https://cpp.org/"]);
    assert_eq!(urls("c reference")[0], "https://c.org/");
}

#[test]
fn safe_search() {
    let shown =
        |safe| find("nutmeg", &Wishes { safe, ..Wishes::default() }).hits.iter().any(|h| h.url.contains("adult"));
    assert!(!shown(Safe::On) && shown(Safe::Off));
}

#[test]
fn one_site_does_not_fill_the_page() {
    let found = urls("saffron");
    assert!(found.iter().take(3).any(|u| u.contains("few.org")), "{found:?}");
}

#[test]
fn pages_follow_each_other_without_repeats() {
    let first = find("saffron", &Wishes::default());
    let second = find("saffron", &Wishes { page: 1, ..Wishes::default() });
    assert!(first.more && !second.more);
    assert_eq!((first.total, first.hits.len(), second.hits.len()), (13, 10, 3));
    assert!(second.hits.iter().all(|h| first.hits.iter().all(|g| g.url != h.url)));
    assert!(find("saffron", &Wishes { page: 9999, ..Wishes::default() }).hits.is_empty());
}

#[test]
fn a_page_may_miss_one_word_of_many() {
    assert_eq!(urls("clove tree grows indonesia zanzibar")[0], "https://spice.org/clove");
    assert!(urls("clove zanzibar").is_empty());
}

#[test]
fn only_the_chosen_language() {
    let langs = |lang: Option<&str>| {
        let found = find("nutmeg", &Wishes { lang: lang.map(String::from), ..Wishes::default() });
        found.hits.into_iter().map(|h| h.lang).collect::<std::collections::HashSet<_>>()
    };
    assert_eq!(langs(Some("de")), ["de".to_string()].into());
    assert_eq!(langs(Some("en")), ["en".to_string()].into());
    assert_eq!(langs(None).len(), 2);
}

#[test]
fn translations_come_after_the_page_in_english() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    let tr = |url: &str, title: &str, lang: &str| Page { lang: lang.into(), ..page(url, title, "Signal app", &[]) };
    store.add(&tr("https://signal.example/de/", "Signal", "de")).unwrap();
    store.add(&tr("https://signal.example/help", "Help for people who use Signal", "en")).unwrap();
    store.add(&tr("https://signalwerk.example/de/", "Signal werk", "de")).unwrap();
    store.add(&tr("https://unmarked.example/signal", "Signal app", "")).unwrap();
    store.close().unwrap();
    build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let searcher = Searcher::open(&dir.path().join("index")).unwrap();
    let find = |search: &str, lang: Option<&str>| {
        searcher
            .search(&Query::parse(search), &Wishes { lang: lang.map(String::from), ..Wishes::default() })
            .unwrap()
            .hits
    };
    let why = |url: &str, search: &str| {
        let hits = find(search, None);
        let hit = hits.iter().find(|h| h.url == url).unwrap();
        hit.reasons.iter().any(|r| r.0.starts_with("a translation"))
    };
    assert!(why("https://signal.example/de/", "signal"));
    // The site has nothing in English, or that language is what was asked for.
    assert!(!why("https://signalwerk.example/de/", "signal"));
    assert!(!why("https://signal.example/de/", "signal lang:de"));
    // Pages without a known language stay.
    let english: Vec<String> = find("signal", Some("en")).into_iter().map(|h| h.url).collect();
    assert_eq!(english.len(), 2);
    assert!(english.iter().any(|u| u.contains("unmarked")));
}

#[test]
fn spelling_and_suggestions() {
    assert_eq!(find("pyhton tutorial", &Wishes::default()).spelling.as_deref(), Some("python tutorial"));
    assert_eq!(find("\"pyhton\"", &Wishes::default()).spelling, None);
    assert_eq!(INDEX.searcher.suggest("clo", 5)[0], "clove");
    assert!(!INDEX.searcher.suggest("nutmeg", 5).contains(&"nutmeg pictures"));
}

#[test]
fn results_say_why() {
    let hit = &find("github", &Wishes::default()).hits[0];
    assert!(hit.reasons.iter().any(|r| r.0.contains("front page")), "{:?}", hit.reasons);
    assert!(
        hit.reasons.iter().any(|r| r.0.starts_with("14 other sites") || r.0.contains("other sites link to this page"))
    );
}

#[test]
fn strange_searches_are_harmless() {
    for s in [
        "",
        " ",
        "-",
        "\"",
        "-x",
        "\"\"",
        "site:",
        "::::",
        "🦀",
        "a",
        "the",
        "(((",
        "AND OR NOT",
        "title:x",
        "\u{0}",
        "é",
        "日本",
    ] {
        find(s, &Wishes::default());
    }
}

#[test]
fn the_office_comes_first_even_with_little_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    let office = "https://www.passportindia.gov.in/psp";
    let mut form = page(office, "Passport Seva", "", &[]);
    form.body = String::new();
    store.add(&form).unwrap();
    for n in 0..3 {
        store
            .add(&page(
                &format!("https://money{n}.example.net/passport"),
                &format!("Passport guide {n}"),
                "Passport renewal in India: the fees and documents.",
                &[(office, "passport office")],
            ))
            .unwrap();
    }
    store.close().unwrap();
    build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let searcher = Searcher::open(&dir.path().join("index")).unwrap();
    let found = searcher.search(&Query::parse("passport renewal india"), &Wishes::default()).unwrap();
    assert_eq!(found.hits[0].url, office);
}

#[test]
fn the_office_that_issues_a_document_is_found_by_one_word() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    let portal = "https://voters.eci.gov.in/";
    let mut form = page(portal, "Citizen Service Portal", "", &[]);
    form.body = String::new();
    store.add(&form).unwrap();
    for n in 0..3 {
        store
            .add(&page(
                &format!("https://money{n}.example.net/voter-id-card"),
                &format!("Voter ID card: how to apply {n}"),
                "Apply for a voter id card online.",
                &[(portal, "voter portal")],
            ))
            .unwrap();
    }
    store.close().unwrap();
    build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let searcher = Searcher::open(&dir.path().join("index")).unwrap();
    let find = |q: &str| searcher.search(&Query::parse(q), &Wishes::default()).unwrap().hits;
    assert_eq!(find("voter id card apply")[0].url, portal);
    // Another country is another office, and a wish for one site is kept.
    assert_ne!(find("voter id card apply uk").first().map(|h| h.url.as_str()), Some(portal));
    assert!(find("voter id card site:money1.example.net").iter().all(|h| h.url.contains("money1")));
}

#[test]
fn a_site_that_refuses_us_is_found_by_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    let article = |name: &str, site: &str, kind: &str| Page {
        mentions: 300,
        description: kind.into(),
        names: vec!["PSC".into()],
        ..page(
            &format!("https://en.wikipedia.org/wiki/{name}"),
            &format!("{name} - Wikipedia"),
            &format!("{name} is an office."),
            &[(site, "site")],
        )
    };
    let closed = |url: &str| Page { url: url.into(), fetched: 9, closed: true, ..Page::default() };
    store.add(&article("Pepper Commission", "https://psc.example/", "Office for pepper")).unwrap();
    store.add(&article("Open Office", "https://open.example/", "Office")).unwrap();
    store.add(&article("Cinnamon Films", "https://films.example/", "Pornographic film studio")).unwrap();
    store.add(&closed("https://www.psc.example/")).unwrap();
    store.add(&closed("https://films.example/")).unwrap();
    // No article is about this one. It can only be found by its address.
    store.add(&closed("https://www.nutfood.example/")).unwrap();
    // A copy that we could read is better, even an older one.
    store.add(&page("https://open.example/", "Open Office", "Welcome to the open office.", &[])).unwrap();
    store.add(&closed("https://open.example/")).unwrap();
    store.add(&page("https://coaching.example/psc", "PSC exam", "All about the PSC exam.", &[])).unwrap();
    store.close().unwrap();
    build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let searcher = Searcher::open(&dir.path().join("index")).unwrap();
    let find = |search: &str| searcher.search(&Query::parse(search), &Wishes::default()).unwrap().hits;
    for search in ["psc", "pepper commission"] {
        let first = &find(search)[0];
        assert_eq!((first.url.as_str(), first.closed), ("https://www.psc.example/", true), "{search}");
        let shown = |m: &[(String, bool)]| m.iter().map(|p| p.0.as_str()).collect::<String>();
        assert_eq!(
            (shown(&first.title), shown(&first.snippet)),
            ("Pepper Commission".into(), "Office for pepper".into())
        );
    }
    assert_eq!(find("nutfood")[0].url, "https://www.nutfood.example/");
    assert!(find("open office").iter().all(|h| !h.closed));
    assert!(find("food").iter().all(|h| !h.closed));
    assert!(find("cinnamon films").iter().all(|h| !h.closed));
}

#[test]
fn the_page_of_a_service_has_a_factor() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    store.add(&page("https://workspace.google.com/gmail/", "Gmail: Secure email", "Gmail for all.", &[])).unwrap();
    store.add(&page("https://tips.example/gmail", "Gmail", "Gmail, Gmail and more Gmail login.", &[])).unwrap();
    let article = Page {
        mentions: 500,
        ..page(
            "https://en.wikipedia.org/wiki/Taxi",
            "Taxi - Wikipedia",
            "A company.",
            &[("https://taxi.example/", "site")],
        )
    };
    store.add(&article).unwrap();
    store.add(&page("https://www.taxi.example/in/en/", "Get a ride with Taxi", "Taxi rides.", &[])).unwrap();
    store.close().unwrap();
    build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let searcher = Searcher::open(&dir.path().join("index")).unwrap();
    let find = |search: &str| searcher.search(&Query::parse(search), &Wishes::default()).unwrap().hits;
    for search in ["gmail", "gmail login"] {
        let first = &find(search)[0];
        assert_eq!(first.url, "https://workspace.google.com/gmail/", "{search}");
        assert!(first.reasons.iter().any(|r| r.0.contains("the page of the service")), "{search}");
    }
    // The article names `taxi.example/`, which leads to this page.
    let taxi = find("taxi");
    let front = taxi.iter().find(|h| h.url == "https://www.taxi.example/in/en/").unwrap();
    assert!(front.reasons.iter().any(|r| r.0.contains("the official site")));
}

#[test]
fn a_site_is_found_by_its_name_and_what_to_do_there() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    store.add(&page("https://www.rail.example/", "Next generation tickets", "Trains.", &[])).unwrap();
    store
        .add(&page("https://help.example/", "How to use the rail login", "The rail login needs a name.", &[]))
        .unwrap();
    store.add(&page("https://www.pepper.bank.in/", "Personal banking", "Accounts.", &[])).unwrap();
    store
        .add(&page("https://tips.example/x", "Pepper Bank net banking tips", "Pepper bank net banking.", &[]))
        .unwrap();
    store.add(&page("https://taxi.example/in/en/", "Ride with us", "Rides.", &[])).unwrap();
    store.add(&page("https://taxi.example/in/en/safety", "Safety of a taxi", "Taxi.", &[])).unwrap();
    store.close().unwrap();
    build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let searcher = Searcher::open(&dir.path().join("index")).unwrap();
    let first = |search: &str| searcher.search(&Query::parse(search), &Wishes::default()).unwrap().hits[0].url.clone();
    assert_eq!(first("rail login"), "https://www.rail.example/");
    assert_eq!(first("pepper bank net banking"), "https://www.pepper.bank.in/");
    assert_eq!(first("pepper bank"), "https://www.pepper.bank.in/");
    assert_eq!(first("taxi"), "https://taxi.example/in/en/");
    assert_eq!(first("how to use the rail login"), "https://help.example/");
}

#[test]
fn a_site_can_be_read_again_without_a_new_index() {
    let dir = tempfile::tempdir().unwrap();
    let crawl = |name: &str, pages: &[Page]| {
        let mut store = Store::open(&dir.path().join(name)).unwrap();
        pages.iter().for_each(|p| store.add(p).unwrap());
        store.close().unwrap();
        dir.path().join(name)
    };
    let links = [("https://www.ann.example/", "Ann the cook"), ("https://www.ann.example/old", "Old")];
    let first = crawl(
        "first",
        &[
            page("https://www.ann.example/", "Ann", "Ann bakes nutcake.", &[]),
            page("https://www.ann.example/old", "Old recipes", "Recipes with turmeric.", &[]),
            page("https://blog.ann.example/", "Blog of Ann", "Another host with saffron.", &[]),
            page("https://one.example/", "One", "One about turmeric.", &links),
            page("https://two.example/", "Two", "Two about nothing.", &links),
        ],
    );
    let folder = dir.path().join("index");
    build::build(&[first], &folder).unwrap();
    // This one stays open, as on a server.
    let searcher = Searcher::open(&folder).unwrap();
    let find = |search: &str| searcher.search(&Query::parse(search), &Wishes::default()).unwrap().hits;
    let urls = |search: &str| find(search).into_iter().map(|h| h.url).collect::<Vec<_>>();
    let votes = |hits: &[Hit]| hits[0].reasons.iter().any(|r| r.0.starts_with("2 other sites link to this page"));
    assert!(votes(&find("nutcake")));
    assert_eq!(urls("turmeric").len(), 2);

    let second = crawl(
        "second",
        &[
            page("https://www.ann.example/", "Ann", "Ann bakes plumcake.", &[]),
            page("https://www.ann.example/new", "New recipes", "Recipes with cardamom.", &[]),
        ],
    );
    assert_eq!(build::refresh(&second, &folder).unwrap(), 2);
    for _ in 0..100 {
        if !urls("plumcake").is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let now = find("plumcake");
    assert_eq!(now[0].url, "https://www.ann.example/");
    assert!(votes(&now) && now[0].snippet.iter().any(|p| p.0.contains("plumcake")));
    assert!(urls("nutcake").is_empty());
    assert_eq!(urls("cardamom"), ["https://www.ann.example/new"]);
    assert_eq!(urls("turmeric"), ["https://one.example/"]);
    assert_eq!(urls("saffron"), ["https://blog.ann.example/"]);

    // The site is broken: only one page without its front page.
    let broken = crawl("broken", &[page("https://www.ann.example/new", "Error", "Try later.", &[])]);
    assert_eq!(build::refresh(&broken, &folder).unwrap(), 0);
    assert_eq!(
        Searcher::open(&folder).unwrap().search(&Query::parse("plumcake"), &Wishes::default()).unwrap().total,
        1
    );
}

#[test]
fn questions_about_people_and_things() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    let person = |url: &str, name: &str, also: &str| Page {
        person: Some(Person { name: name.into(), also: vec![also.into()], ..Person::default() }),
        ..page(url, &format!("{name} - Cook"), &format!("{name} cooks. I am {also}."), &[])
    };
    let article = |name: &str| Page {
        mentions: 900,
        ..page(
            &format!("https://en.wikipedia.org/wiki/{name}"),
            &format!("{name} - Wikipedia"),
            &format!("{name} is known."),
            &[],
        )
    };
    store.add(&person("https://www.tarasdill.example/", "Taras Dill", "Taras")).unwrap();
    store.add(&person("https://benoak.example/", "Ben Oak", "Ben")).unwrap();
    store.add(&person("https://benelm.example/", "Ben Elm", "Ben")).unwrap();
    store.add(&person("https://nutmegfan.example/", "Nutmeg Fan", "Nutmeg")).unwrap();
    for name in ["Tara", "Nutmeg"] {
        store.add(&article(name)).unwrap();
    }
    store.close().unwrap();
    build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let searcher = Searcher::open(&dir.path().join("index")).unwrap();
    let box_of = |search: &str| {
        let found = searcher.search(&Query::parse(search), &Wishes::default()).unwrap();
        found.about.map(|a| a.name)
    };
    let known = |name: &str| Some(name.to_string());
    for search in ["taras dill", "who is taras dill?", "who is Taras", "tell me about taras dill"] {
        assert_eq!(box_of(search), known("Taras Dill"), "{search}");
    }
    assert_eq!(box_of("who is tara"), known("Tara"));
    // An article is better known, and with two people nobody can say who is meant.
    assert_eq!(box_of("who is nutmeg"), known("Nutmeg"));
    assert_eq!(box_of("what is nutmeg"), known("Nutmeg"));
    assert_eq!(box_of("who is ben"), None);
    assert_eq!(box_of("who is ben oak"), known("Ben Oak"));
}
