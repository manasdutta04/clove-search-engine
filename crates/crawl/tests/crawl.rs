//! Crawls a small web on this machine and checks the manners of the crawler.

use clove_core::page::{Link, Page};
use clove_crawl::{
    crawler::{Crawler, Options},
    frontier::Limits,
    store,
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use url::Url;

type Visits = Arc<Mutex<Vec<(String, Instant)>>>;

async fn serve() -> (String, Visits) {
    serve_with("").await
}

/// `front` is the status of the front page, if it should not work.
async fn serve_with(front: &'static str) -> (String, Visits) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let visits = Visits::default();
    let seen = visits.clone();
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let seen = seen.clone();
            tokio::spawn(async move {
                let mut buffer = vec![0; 4096];
                let n = socket.read(&mut buffer).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..n]).into_owned();
                let path = request.split(' ').nth(1).unwrap_or("/").to_string();
                assert!(request.to_lowercase().contains("user-agent: testbot/1.0"));
                seen.lock().unwrap().push((path.clone(), Instant::now()));
                let page = |inside: &str| {
                    format!("<title>Page {path}</title><body><p>Some words about cloves and spice.</p>{inside}")
                };
                let (status, extra, body) = match path.as_str() {
                    "/" if !front.is_empty() => (front, "", String::new()),
                    "/robots.txt" => ("200 OK", "", "User-agent: *\nDisallow: /secret".to_string()),
                    "/" => (
                        "200 OK",
                        "",
                        page(
                            "<a href=/a>a</a><a href=/secret>s</a><a href=/moved>m</a><a href=/hidden>h</a><a href=/copy>c</a><a href=/shelf>s</a><a href=/round>r</a><a rel=nofollow href=/no>n</a>",
                        ),
                    ),
                    "/moved" => ("302 Found", "Location: /b\r\n", String::new()),
                    "/shelf" => ("301 Moved", "Location: /shelf/\r\n", String::new()),
                    "/round" => ("301 Moved", "Location: /round/\r\n", String::new()),
                    "/round/" => ("301 Moved", "Location: /round\r\n", String::new()),
                    "/hidden" => ("200 OK", "X-Robots-Tag: noindex\r\n", page("")),
                    "/copy" => ("200 OK", "", page("<link rel=canonical href=/a>")),
                    "/a" | "/b" | "/shelf/" | "/secret" | "/no" => ("200 OK", "", page("")),
                    _ => ("404 Not Found", "", page("")),
                };
                let answer = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: text/html\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(answer.as_bytes()).await;
            });
        }
    });
    (base, visits)
}

fn options(folder: &std::path::Path) -> Options {
    Options {
        folder: folder.to_path_buf(),
        name: "testbot".into(),
        agent: "testbot/1.0".into(),
        workers: 8,
        pages: 100,
        time: Duration::from_secs(20),
        rest: Duration::from_millis(150),
        limits: Limits::default(),
        refresh: None,
        allow_private: true,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn is_polite_and_complete() {
    let (base, visits) = serve().await;
    let dir = tempfile::tempdir().unwrap();
    let crawler = Crawler::open(options(dir.path())).unwrap();
    crawler.seed([Url::parse(&base).unwrap()]);
    crawler.run().await.unwrap();

    let mut stored: Vec<String> = store::segments(&dir.path().join("pages"))
        .unwrap()
        .iter()
        .flat_map(|s| store::read(s).unwrap())
        .map(|p| p.url.replace(&base, ""))
        .collect();
    stored.sort();
    assert_eq!(stored, ["/", "/a", "/b", "/shelf/"]);

    let visits = visits.lock().unwrap().clone();
    let paths: Vec<&str> = visits.iter().map(|v| v.0.as_str()).collect();
    assert_eq!(paths[0], "/robots.txt");
    assert!(!paths.contains(&"/secret") && !paths.contains(&"/no"));
    assert_eq!(paths.iter().filter(|p| **p == "/robots.txt").count(), 1);
    for pair in visits[1..].windows(2) {
        assert!(pair[1].1 - pair[0].1 >= Duration::from_millis(140), "too fast: {pair:?}");
    }

    // A second run knows what the first one did.
    let again = Crawler::open(options(dir.path())).unwrap();
    again.seed([Url::parse(&base).unwrap()]);
    again.run().await.unwrap();
    assert_eq!(again.counts.stored.load(std::sync::atomic::Ordering::Relaxed), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn goes_on_from_the_pages_if_the_queue_was_lost() {
    let (base, visits) = serve().await;
    let dir = tempfile::tempdir().unwrap();
    {
        let mut before = store::Store::open(&dir.path().join("pages")).unwrap();
        let links = ["/a", "/b"].map(|p| Link { url: format!("{base}{p}"), ..Link::default() }).to_vec();
        before.add(&Page { url: format!("{base}/"), title: "Front".into(), links, ..Page::default() }).unwrap();
        before.add(&Page { url: format!("{base}/a"), title: "A".into(), ..Page::default() }).unwrap();
    }
    let crawler = Crawler::open(options(dir.path())).unwrap();
    crawler.run().await.unwrap();
    let paths: Vec<String> = visits.lock().unwrap().iter().map(|v| v.0.clone()).collect();
    assert_eq!(paths, ["/robots.txt", "/b"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn pages_of_another_crawl_are_not_visited_again() {
    let (base, visits) = serve().await;
    let (dir, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    {
        let mut before = store::Store::open(&other.path().join("pages")).unwrap();
        let links = ["/b", "/shelf/"].map(|p| Link { url: format!("{base}{p}"), ..Link::default() }).to_vec();
        before.add(&Page { url: format!("{base}/a"), title: "A".into(), links, ..Page::default() }).unwrap();
    }
    let limits = Limits { only_seeds: true, ..Limits::default() };
    let crawler = Crawler::open(Options { limits, ..options(dir.path()) }).unwrap();
    crawler.seed([Url::parse(&format!("{base}/copy")).unwrap()]);
    crawler.know(other.path()).unwrap();
    crawler.run().await.unwrap();
    let mut paths: Vec<String> = visits.lock().unwrap().iter().map(|v| v.0.clone()).collect();
    paths.sort();
    assert_eq!(paths, ["/b", "/copy", "/robots.txt", "/shelf/"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn refreshes_old_pages_and_notes_those_that_are_gone() {
    let (base, _) = serve().await;
    let dir = tempfile::tempdir().unwrap();
    let pages = dir.path().join("pages");
    {
        let mut before = store::Store::open(&pages).unwrap();
        for path in ["/a", "/vanished", "/secret", "/hidden"] {
            before
                .add(&Page { url: format!("{base}{path}"), title: "Old".into(), fetched: 1, ..Page::default() })
                .unwrap();
        }
    }
    let crawler = Crawler::open(Options { refresh: Some(Duration::from_secs(60)), ..options(dir.path()) }).unwrap();
    crawler.run().await.unwrap();
    let files = store::segments(&pages).unwrap();
    let mut new: Vec<(String, bool)> =
        store::read(&files[1]).unwrap().map(|p| (p.url.replace(&base, ""), p.gone)).collect();
    new.sort();
    assert_eq!(
        new,
        [("/a".into(), false), ("/hidden".into(), true), ("/secret".into(), true), ("/vanished".into(), true)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn never_visits_private_machines() {
    let (base, visits) = serve().await;
    let dir = tempfile::tempdir().unwrap();
    let crawler = Crawler::open(Options { allow_private: false, ..options(dir.path()) }).unwrap();
    let port = Url::parse(&base).unwrap().port().unwrap();
    crawler.seed([Url::parse(&base).unwrap(), Url::parse(&format!("http://localhost:{port}/")).unwrap()]);
    crawler.run().await.unwrap();
    assert!(visits.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn notes_a_front_page_that_is_refused_but_not_one_that_fails() {
    for (status, noted) in [("403 Forbidden", 1), ("404 Not Found", 0), ("500 Broken", 0)] {
        let (base, _) = serve_with(status).await;
        let dir = tempfile::tempdir().unwrap();
        let time = Duration::from_secs(2);
        let crawler = Crawler::open(Options { time, ..options(dir.path()) }).unwrap();
        crawler.seed([Url::parse(&base).unwrap()]);
        crawler.run().await.unwrap();
        let files = store::segments(&dir.path().join("pages")).unwrap();
        let pages: Vec<Page> = files.iter().flat_map(|f| store::read(f).unwrap()).collect();
        assert_eq!(pages.len(), noted, "{status}");
        assert!(pages.iter().all(|p| p.closed && p.title.is_empty() && p.body.is_empty()));
    }
}
