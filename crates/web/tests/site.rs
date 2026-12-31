//! Checks the whole site, above all the promises about privacy.

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    response::Response,
};
use clove_core::page::{Link, Page, Person};
use clove_crawl::store::Store;
use http_body_util::BodyExt;
use std::sync::LazyLock;
use tower::ServiceExt;

static FOLDER: LazyLock<tempfile::TempDir> = LazyLock::new(|| {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("pages")).unwrap();
    let mut add = |url: &str, title: &str, body: &str| {
        store
            .add(&Page {
                url: url.into(),
                title: title.into(),
                body: body.into(),
                lang: "en".into(),
                fetched: 1,
                ..Page::default()
            })
            .unwrap();
    };
    add("https://spice.org/clove", "Clove <script>alert(1)</script>", "The clove tree & its <b>flowers</b>.");
    for n in 0..14 {
        add(&format!("https://site{n}.com/"), &format!("Saffron {n}"), &format!("saffron number{n}"));
    }
    store
        .add(&Page {
            url: "https://en.wikipedia.org/wiki/Nutmeg".into(),
            title: "Nutmeg - Wikipedia".into(),
            description: "Spice <i>from</i> a seed".into(),
            body: "Nutmeg is the seed of a tree.".into(),
            lang: "en".into(),
            fetched: 1,
            mentions: 500,
            links: vec![Link { url: "https://www.nutmeg.example/".into(), text: "Nutmeg".into(), nofollow: false }],
            ..Page::default()
        })
        .unwrap();
    let ann = Person {
        name: "Ann Clove".into(),
        also: vec!["Ann".into()],
        work: "Cook".into(),
        text: "Cooks <b>well</b>.".into(),
        links: vec!["https://github.com/ann".into(), "https://ann.social/me".into()],
    };
    for (url, person) in [("https://www.annclove.example/", &ann), ("https://liar.example/", &ann)] {
        let page =
            Page { url: url.into(), title: "Ann Clove".into(), body: url.into(), lang: "en".into(), ..Page::default() };
        store.add(&Page { fetched: 1, person: Some(person.clone()), ..page }).unwrap();
    }
    let closed = Page { url: "https://www.nutmeg.example/".into(), fetched: 1, closed: true, ..Page::default() };
    store.add(&closed).unwrap();
    store.close().unwrap();
    clove_index::build::build(&[dir.path().join("pages")], &dir.path().join("index")).unwrap();
    let index = dir.path().join("index");
    let place = index.join(std::fs::read_to_string(index.join("current")).unwrap());
    clove_index::icons::write([("www.site1.com".to_string(), vec![1, 2, 3])].into_iter(), &place).unwrap();
    let photo = clove_index::photos::Photo {
        author: "Ann <b>".into(),
        licence: "CC BY 2.0".into(),
        licence_url: "https://creativecommons.org/licenses/by/2.0".into(),
        page: "https://commons.wikimedia.org/wiki/File:Nutmeg.jpg".into(),
        width: 250,
        height: 200,
        jpeg: vec![4, 5, 6],
    };
    let all = [("https://en.wikipedia.org/wiki/Nutmeg".to_string(), photo)];
    clove_index::photos::write(all.into_iter(), &place).unwrap();
    dir
});

fn site() -> Router {
    clove_web::server::router(clove_web::server::Options {
        folder: FOLDER.path().join("index"),
        listen: "127.0.0.1:0".parse().unwrap(),
        public: Some("https://search.example.org/".into()),
        behind_proxy: true,
    })
    .unwrap()
}

async fn get(path: &str) -> Response {
    site().oneshot(Request::get(path).body(Body::empty()).unwrap()).await.unwrap()
}

async fn text(response: Response) -> String {
    String::from_utf8(response.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
}

const PAGES: &[&str] = &[
    "/",
    "/?day=2027-01-01",
    "/?day=2027-10-29",
    "/play",
    "/search?q=clove",
    "/search?q=nothinglikethis",
    "/search?q=nutmeg",
    "/about",
    "/privacy",
    "/shortcuts",
    "/settings",
    "/add",
    "/nowhere",
];

#[tokio::test]
async fn filters_are_links_that_keep_the_other_settings() {
    let page = text(get("/search?q=saffron&time=year&theme=dark").await).await;
    assert!(page.contains(r#"href="/search?q=saffron&amp;lang=en&amp;theme=dark&amp;time=year""#));
    assert!(page.contains(r#"href="/search?q=saffron&amp;theme=dark&amp;time=week""#));
    // The system draws the lists of these, and not always in colours that can be read.
    assert!(!page.contains("<select"));
    // Hidden searches change filters with forms, so that no address has the words.
    let hidden = text(get("/search?q=saffron&hide=on").await).await;
    assert!(!hidden.contains(r#"href="/search"#) && hidden.contains(r#"name="lang" value="en""#));
}

#[tokio::test]
async fn icons_are_a_part_of_the_page() {
    let page = text(get("/search?q=saffron").await).await;
    assert!(page.contains(r#"<img src="data:image/png;base64,AQID""#));
    // One for each site that has an icon. The others have a letter.
    assert_eq!(page.matches("data:image/png").count(), 1);
    assert!(page.contains(">S</span>"));
}

#[tokio::test]
async fn some_days_have_a_drawing() {
    let on = |day: &str| {
        let address = format!("/?day={day}");
        async move { text(get(&address).await).await }
    };
    assert!(on("2026-12-31").await.contains("Happy New Year 2027"));
    for (day, greeting) in [
        ("2027-01-26", "Happy Republic Day"),
        ("2027-03-10", "Eid Mubarak"),
        ("2027-03-22", "Happy Holi"),
        ("2027-08-15", "Happy Independence Day"),
        ("2027-10-29", "Happy Diwali"),
        ("2027-12-25", "Merry Christmas"),
    ] {
        let page = on(day).await;
        assert!(page.contains(greeting) && page.contains("href=\"/play\""), "{day}");
    }
    assert!(!on("2027-06-01").await.contains("class=\"event\""));
    assert!(on("nonsense").await.contains("Clove"));
    assert!(text(get("/play").await).await.contains("/game.js?v="));
    assert!(!on("2027-06-01").await.contains("/game.js"));
}

#[tokio::test]
async fn the_box_about_a_name_gives_its_source() {
    let page = text(get("/search?q=nutmeg").await).await;
    assert!(page.contains("Nutmeg is the seed of a tree."));
    assert!(page.contains("Spice &lt;i&gt;from&lt;/i&gt; a seed"));
    assert!(page.contains(">nutmeg.example</a>") && page.contains("CC BY-SA 4.0"));
    assert!(!text(get("/search?q=saffron").await).await.contains("CC BY-SA"));
}

#[tokio::test]
async fn the_picture_in_the_box_names_its_maker() {
    let page = text(get("/search?q=nutmeg").await).await;
    assert!(page.contains(r#"src="data:image/jpeg;base64,BAUG""#));
    assert!(page.contains(">Ann &lt;b&gt;</a>") && page.contains(">CC BY 2.0</a>"));
    assert!(page.contains("https://commons.wikimedia.org/wiki/File:Nutmeg.jpg"));
}

#[tokio::test]
async fn no_cookies_and_nothing_from_other_servers() {
    for path in PAGES.iter().chain(&[
        "/search?q=nutmeg",
        "/style.css",
        "/search.js",
        "/game.js",
        "/suggest?q=cl",
        "/api/search?q=clove",
        "/opensearch.xml",
    ]) {
        let response = get(path).await;
        let h = response.headers().clone();
        assert!(!h.contains_key(header::SET_COOKIE), "{path}");
        assert_eq!(h[header::REFERRER_POLICY], "no-referrer", "{path}");
        assert!(h[header::CONTENT_SECURITY_POLICY].to_str().unwrap().starts_with("default-src 'none'"), "{path}");
        let body = text(response).await;
        for from_others in [
            "src=\"http",
            "src=\"//",
            "url(http",
            "@import",
            "localStorage",
            "sessionStorage",
            "document.cookie",
            "indexedDB",
        ] {
            assert!(!body.contains(from_others), "{path} has {from_others}");
        }
        if path.starts_with("/api") || path.starts_with("/suggest") {
            // Not a page: browsers are told that it is JSON, and never to guess.
            assert!(
                h[header::CONTENT_TYPE].to_str().unwrap().contains("json")
                    && h[header::X_CONTENT_TYPE_OPTIONS] == "nosniff"
            );
            continue;
        }
        assert!(!body.contains("<script>") && !body.contains(" style=") && !body.contains(" onclick="), "{path}");
    }
}

#[tokio::test]
async fn results_are_not_kept_in_a_cache() {
    assert_eq!(get("/search?q=clove").await.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(get("/suggest?q=clove").await.headers()[header::CACHE_CONTROL], "no-store");
}

#[tokio::test]
async fn text_from_pages_and_people_cannot_become_code() {
    let body = text(get("/search?q=clove").await).await;
    assert!(body.contains("&lt;script&gt;alert(1)") && !body.contains("<script>alert"));
    let body = text(get("/search?q=%22%3E%3Cimg%20src%3Dx%3E").await).await;
    // Our own mark, and no other picture.
    assert_eq!(body.matches("<img").count(), 1);
    assert!(body.contains(r#"<img class="bud" src="/logo.svg""#));
}

#[tokio::test]
async fn shortcuts_leave_and_searches_stay() {
    let r = get("/search?q=!w+clove").await;
    assert_eq!(
        (r.status(), r.headers()[header::LOCATION].to_str().unwrap()),
        (StatusCode::SEE_OTHER, "https://en.wikipedia.org/w/index.php?search=clove")
    );
    assert_eq!(get("/search?q=").await.headers()[header::LOCATION], "/");
    assert_eq!(get("/nowhere").await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn hidden_searches_stay_out_of_all_addresses() {
    let request = Request::post("/search")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from("q=saffron&hide=on"))
        .unwrap();
    let body = text(site().oneshot(request).await.unwrap()).await;
    assert!(body.contains("<b>Saffron</b> 1") && body.contains("Next"));
    assert!(!body.contains("href=\"/search?q="));
}

#[tokio::test]
async fn settings_are_carried_along() {
    let body = text(get("/search?q=saffron&theme=dark&lang=en").await).await;
    assert!(body.contains("data-theme=\"dark\""));
    assert!(body.contains("/search?q=saffron&amp;p=2&amp;lang=en&amp;theme=dark"));
    assert!(
        text(get("/settings?safe=off").await).await.contains("https://search.example.org/search?q=%s&amp;safe=off")
    );
}

#[tokio::test]
async fn browsers_can_add_the_engine() {
    let r = get("/opensearch.xml").await;
    assert!(r.headers()[header::CONTENT_TYPE].to_str().unwrap().starts_with("application/opensearchdescription+xml"));
    assert!(text(r).await.contains(r#"template="https://search.example.org/search?q={searchTerms}""#));
    assert!(text(get("/").await).await.contains("rel=\"search\""));
    let list: serde_json::Value = serde_json::from_str(&text(get("/suggest?q=saffron%201").await).await).unwrap();
    assert_eq!(list[0], "saffron 1");
    assert!(list[1].as_array().unwrap().iter().any(|t| t == "saffron 10"));
}

#[tokio::test]
async fn the_api_answers() {
    let v: serde_json::Value = serde_json::from_str(&text(get("/api/search?q=saffron").await).await).unwrap();
    assert_eq!(
        (v["total"].as_u64(), v["results"].as_array().unwrap().len(), v["more"].as_bool()),
        (Some(14), 10, Some(true))
    );
    let v: serde_json::Value = serde_json::from_str(&text(get("/api/search?q=6*7").await).await).unwrap();
    assert_eq!(v["answer"]["answer"], "42");
}

#[tokio::test]
async fn floods_are_stopped_for_one_visitor_only() {
    let site = site();
    let ask = |ip: &str| {
        let r = Request::get("/search?q=clove")
            .header("x-forwarded-for", format!("9.9.9.9, {ip}"))
            .body(Body::empty())
            .unwrap();
        site.clone().oneshot(r)
    };
    let mut stopped = 0;
    for _ in 0..40 {
        stopped += u32::from(ask("1.1.1.1").await.unwrap().status() == StatusCode::TOO_MANY_REQUESTS);
    }
    assert!((5..=10).contains(&stopped), "{stopped}");
    assert_eq!(ask("2.2.2.2").await.unwrap().status(), StatusCode::OK);
}

#[tokio::test]
async fn people_have_a_box_from_their_own_site() {
    let page = text(get("/search?q=ann+clove").await).await;
    assert_eq!(page.matches("class=\"about\"").count(), 1);
    assert!(page.contains("Cooks &lt;b&gt;well&lt;/b&gt;."));
    assert!(page.contains("From annclove.example, the person's own site"));
    assert!(page.contains(">GitHub</a>") && page.contains(">ann.social</a>"));
    assert!(text(get("/search?q=who+is+ann+clove%3F").await).await.contains("class=\"about\""));
    // Two sites say this name, so nobody can know who is meant.
    assert!(!text(get("/search?q=who+is+ann").await).await.contains("class=\"about\""));
    // The name in the address counts, not only the one on the page.
    for other in ["liar", "ann", "cook"] {
        assert!(!text(get(&format!("/search?q={other}")).await).await.contains("class=\"about\""), "{other}");
    }
}

#[tokio::test]
async fn a_site_that_we_could_not_read_says_so() {
    let page = text(get("/search?q=nutmeg").await).await;
    assert!(page.contains("Spice &lt;i&gt;from&lt;/i&gt; a seed. This site does not let Clove Search read its pages."));
    assert!(page.contains("What it is called comes from Wikipedia"));
    assert_eq!(page.matches("does not let Clove Search read").count(), 1);
    let answer = text(get("/api/search?q=nutmeg").await).await;
    assert_eq!(answer.matches("\"unread\":true").count(), 1);
}
