//! The web server.

use crate::{
    events,
    limit::Limit,
    pages, results,
    wishes::{Asked, Settings},
};
use anyhow::Result;
use axum::{
    Form, Json, Router,
    body::Body,
    extract::{ConnectInfo, Query as InAddress, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use clove_core::{answer, day, query::Query, shortcut};
use clove_index::search::{Results, Safe, Searcher, Wishes};
use maud::Html;
use serde_json::json;
use std::{
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::{Arc, PoisonError, RwLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Semaphore;
use tower_http::compression::CompressionLayer;

#[derive(Debug, Clone)]
pub struct Options {
    /// Folder of the index.
    pub folder: PathBuf,
    pub listen: SocketAddr,
    /// The public address, such as `https://search.example.org`. Without it, the address that the
    /// browser asked for is used.
    pub public: Option<String>,
    /// The server is behind a proxy that writes the address of the visitor in `X-Forwarded-For`.
    pub behind_proxy: bool,
}

struct App {
    options: Options,
    searcher: RwLock<Arc<Searcher>>,
    searches: Limit,
    suggestions: Limit,
    /// Searches that may run at the same time.
    room: Arc<Semaphore>,
}

type Shared = State<Arc<App>>;

pub async fn serve(options: Options) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(options.listen).await?;
    tracing::info!("listening on http://{}", listener.local_addr()?);
    let app = router(options)?;
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

/// The whole site. Opens the index and watches for a newer one.
pub fn router(options: Options) -> Result<Router> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let app = Arc::new(App {
        searcher: RwLock::new(Arc::new(Searcher::open(&options.folder)?)),
        searches: Limit::new(30, 60),
        suggestions: Limit::new(120, 600),
        room: Arc::new(Semaphore::new(threads)),
        options,
    });
    let watched = Arc::downgrade(&app);
    // Visitors need not wait for this.
    let first = app.searcher();
    tokio::spawn(async move {
        let _ = tokio::task::spawn_blocking(move || warm(&first)).await;
        loop {
            tokio::time::sleep(Duration::from_secs(20)).await;
            let Some(app) = watched.upgrade() else { return };
            let _ = tokio::task::spawn_blocking(move || app.look_for_newer()).await;
        }
    });
    Ok(Router::new()
        .route("/", get(home))
        .route("/search", get(search).post(search_hidden))
        .route("/suggest", get(suggest))
        .route("/api/search", get(api))
        .route("/about", get(about))
        .route("/privacy", get(|a: Asking| async move { pages::privacy(&a.0.settings()) }))
        .route("/shortcuts", get(|a: Asking| async move { pages::shortcuts(&a.0.settings()) }))
        .route("/play", get(|a: Asking| async move { pages::play(&a.0.settings()) }))
        .route("/settings", get(settings))
        .route("/add", get(add))
        .route("/opensearch.xml", get(opensearch))
        .route("/health", get(|| async { "ok" }))
        .route(
            "/robots.txt",
            get(|| async { "User-agent: *\nDisallow: /search\nDisallow: /suggest\nDisallow: /api/\n" }),
        )
        .route("/style.css", get(|| async { asset("text/css; charset=utf-8", include_bytes!("../assets/style.css")) }))
        .route(
            "/search.js",
            get(|| async { asset("text/javascript; charset=utf-8", include_bytes!("../assets/search.js")) }),
        )
        .route(
            "/game.js",
            get(|| async { asset("text/javascript; charset=utf-8", include_bytes!("../assets/game.js")) }),
        )
        .route("/logo.svg", get(|| async { asset("image/svg+xml", include_bytes!("../assets/logo.svg")) }))
        .route("/favicon.ico", get(|| async { asset("image/x-icon", include_bytes!("../assets/favicon.ico")) }))
        .fallback(|| async {
            let page = pages::problem(&Settings::default(), "Page not found", "There is no page at this address.");
            (StatusCode::NOT_FOUND, page)
        })
        .layer(CompressionLayer::new())
        .layer(middleware::from_fn(headers))
        .with_state(app))
}

type Asking = InAddress<Asked>;

fn asset(kind: &'static str, bytes: &'static [u8]) -> Response {
    ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "public, max-age=3600")], bytes).into_response()
}

/// Headers that hold every page to the privacy rules, even if a page had a mistake in it.
async fn headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let h = response.headers_mut();
    let fixed: [(HeaderName, &'static str); 7] = [
        // Shortcuts lead a form to another site, so forms may go to https addresses.
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'self'; script-src 'self'; img-src 'self' data:; connect-src 'self'; form-action 'self' https:; base-uri 'none'; frame-ancestors 'none'",
        ),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (HeaderName::from_static("cross-origin-opener-policy"), "same-origin"),
        (HeaderName::from_static("permissions-policy"), "browsing-topics=(), geolocation=(), camera=(), microphone=()"),
        (HeaderName::from_static("x-dns-prefetch-control"), "off"),
        (HeaderName::from_static("x-frame-options"), "DENY"),
    ];
    for (name, value) in fixed {
        h.insert(name, HeaderValue::from_static(value));
    }
    // Results must not stay in a cache on disk.
    h.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-store"));
    response
}

/// The address of the visitor, only to limit floods.
struct Visitor(Option<SocketAddr>, HeaderMap);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Visitor {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut axum::http::request::Parts, _: &S) -> Result<Self, Self::Rejection> {
        let direct = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
        Ok(Visitor(direct, parts.headers.clone()))
    }
}

/// A search also works without this. It is only slower.
fn warm(searcher: &Searcher) {
    let started = std::time::Instant::now();
    match searcher.warm() {
        Ok(bytes) => tracing::info!("{} MB of the index are in memory, in {:.1?}", bytes >> 20, started.elapsed()),
        Err(e) => tracing::warn!("cannot read the index ahead: {e:#}"),
    }
}

impl App {
    fn searcher(&self) -> Arc<Searcher> {
        self.searcher.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn look_for_newer(&self) {
        if !self.searcher().is_old(&self.options.folder) {
            return;
        }
        match Searcher::open(&self.options.folder) {
            Ok(new) => {
                warm(&new);
                tracing::info!("using a newer index with {} pages", new.stats.pages);
                *self.searcher.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(new);
            }
            Err(e) => tracing::error!("cannot open the newer index: {e:#}"),
        }
    }

    fn ip(&self, visitor: &Visitor) -> IpAddr {
        let direct = visitor.0.map_or(IpAddr::from([0, 0, 0, 0]), |a| a.ip());
        if !self.options.behind_proxy {
            return direct;
        }
        // The last entry is from our own proxy. Those before it can be made up.
        let named = visitor.1.get("x-forwarded-for").and_then(|v| v.to_str().ok());
        named.and_then(|v| v.rsplit(',').next()?.trim().parse().ok()).unwrap_or(direct)
    }

    fn base(&self, headers: &HeaderMap) -> String {
        if let Some(public) = &self.options.public {
            return public.trim_end_matches('/').to_string();
        }
        let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
        let fine = !host.is_empty()
            && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']'));
        format!("http://{}", if fine { host } else { "localhost" })
    }

    /// Never logs the search, also not when it fails.
    async fn find(&self, asked: &Asked) -> Result<(Arc<Searcher>, Results), Problem> {
        let settings = asked.settings();
        let mut query = Query::parse(&asked.q);
        if let Some(days) = settings.time.days() {
            let today = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64 / 86_400);
            query.after = Some(query.after.unwrap_or(i64::MIN).max(today - days));
        }
        let wishes = Wishes {
            page: asked.page(),
            safe: if settings.unsafe_search { Safe::Off } else { Safe::On },
            lang: settings.lang.map(String::from),
        };
        let wait = tokio::time::timeout(Duration::from_secs(5), self.room.clone().acquire_owned());
        let Ok(Ok(place)) = wait.await else { return Err(Problem::Busy) };
        let searcher = self.searcher();
        let used = searcher.clone();
        let work = tokio::task::spawn_blocking(move || {
            let _place = place;
            used.search(&query, &wishes)
        });
        match work.await {
            Ok(Ok(found)) => Ok((searcher, found)),
            Ok(Err(_)) => {
                tracing::error!("the index could not answer a search");
                Err(Problem::Broken)
            }
            Err(_) => {
                tracing::error!("a search stopped the thread it ran on");
                Err(Problem::Broken)
            }
        }
    }
}

enum Problem {
    Busy,
    Broken,
    Flood,
}

impl Problem {
    fn text(&self) -> (StatusCode, &'static str, &'static str) {
        match self {
            Problem::Busy => (
                StatusCode::SERVICE_UNAVAILABLE,
                "Too busy",
                "Too many people are searching right now. Please try again in a moment.",
            ),
            Problem::Broken => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Something went wrong",
                "The search did not work. Please try again.",
            ),
            Problem::Flood => (
                StatusCode::TOO_MANY_REQUESTS,
                "Too many searches",
                "There were very many searches from your connection. Please wait a minute.",
            ),
        }
    }

    fn page(&self, s: &Settings) -> Response {
        let (status, title, text) = self.text();
        (status, pages::problem(s, title, text)).into_response()
    }
}

/// `/?day=2027-10-29` shows the front page of another day.
#[derive(serde::Deserialize)]
struct Day {
    day: Option<String>,
}

async fn home(InAddress(asked): Asking, InAddress(day): InAddress<Day>) -> Html {
    pages::home(&asked.settings(), events::asked(day.day.as_deref()))
}

async fn about(State(app): Shared, InAddress(asked): Asking) -> Html {
    pages::about(&asked.settings(), &app.searcher().stats)
}

async fn settings(State(app): Shared, headers: HeaderMap, InAddress(asked): Asking) -> Html {
    pages::settings(&asked.settings(), &app.base(&headers))
}

async fn add(State(app): Shared, headers: HeaderMap, InAddress(asked): Asking) -> Html {
    pages::add(&asked.settings(), &app.base(&headers))
}

async fn search(State(app): Shared, visitor: Visitor, InAddress(asked): Asking) -> Response {
    show(app, visitor, asked).await
}

async fn search_hidden(State(app): Shared, visitor: Visitor, Form(asked): Form<Asked>) -> Response {
    show(app, visitor, asked).await
}

async fn show(app: Arc<App>, visitor: Visitor, asked: Asked) -> Response {
    let s = asked.settings();
    if asked.q.trim().is_empty() {
        return Redirect::to(&s.link("/", &[])).into_response();
    }
    if let Some(target) = shortcut::target(&asked.q) {
        // 303, so that a hidden search does not send its form to the other site.
        return Redirect::to(&target).into_response();
    }
    if !app.searches.allows(app.ip(&visitor)) {
        return Problem::Flood.page(&s);
    }
    match app.find(&asked).await {
        Ok((_, found)) => results::page(&asked, &s, &found).into_response(),
        Err(problem) => problem.page(&s),
    }
}

/// Suggestions in the form that browsers expect.
async fn suggest(State(app): Shared, visitor: Visitor, InAddress(asked): Asking) -> Response {
    if !app.suggestions.allows(app.ip(&visitor)) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    let searcher = app.searcher();
    let found = searcher.suggest(&asked.q, 8);
    ([(header::CONTENT_TYPE, "application/x-suggestions+json; charset=utf-8")], json!([asked.q, found]).to_string())
        .into_response()
}

async fn api(State(app): Shared, visitor: Visitor, InAddress(asked): Asking) -> Response {
    let open = [(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")];
    let failed = |p: Problem| {
        let (status, title, _) = p.text();
        (status, open.clone(), Json(json!({ "error": title }))).into_response()
    };
    if !app.searches.allows(app.ip(&visitor)) {
        return failed(Problem::Flood);
    }
    let found = match app.find(&asked).await {
        Ok((_, found)) => found,
        Err(p) => return failed(p),
    };
    let plain = |m: &clove_index::snippet::Marked| m.iter().map(|(t, _)| t.as_str()).collect::<String>();
    let hits: Vec<_> = found
        .hits
        .iter()
        .map(|h| {
            json!({
                "url": h.url,
                "title": plain(&h.title),
                "text": plain(&h.snippet),
                "language": h.lang,
                "published": h.published.map(|d| { let (y, m, d) = day::civil(d); format!("{y:04}-{m:02}-{d:02}") }),
                "trackers": h.trackers,
                "unread": h.closed,
                "reasons": h.reasons.iter().map(|(why, by)| json!({ "why": why, "factor": by })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let answer =
        answer::answer(&asked.q).map(|a| json!({ "kind": a.kind, "question": a.question, "answer": a.answer }));
    (
        open,
        Json(json!({
            "total": found.total, "page": asked.page() + 1, "more": found.more,
            "spelling": found.spelling, "answer": answer, "results": hits,
        })),
    )
        .into_response()
}

/// Tells browsers how to search here, so that they can offer to add us.
async fn opensearch(State(app): Shared, headers: HeaderMap, InAddress(asked): Asking) -> Response {
    let base = app.base(&headers);
    let search =
        asked.settings().link("/search", &[("q", "SEARCH")]).replace("SEARCH", "{searchTerms}").replace('&', "&amp;");
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<OpenSearchDescription xmlns="http://a9.com/-/spec/opensearch/1.1/" xmlns:moz="http://www.mozilla.org/2006/browser/search/">
  <ShortName>Clove Search</ShortName>
  <Description>Private web search from an index of its own</Description>
  <InputEncoding>UTF-8</InputEncoding>
  <Image width="16" height="16" type="image/x-icon">{base}/favicon.ico</Image>
  <Url type="text/html" method="get" template="{base}{search}"/>
  <Url type="application/x-suggestions+json" method="get" template="{base}/suggest?q={{searchTerms}}"/>
  <Url type="application/opensearchdescription+xml" rel="self" template="{base}/opensearch.xml"/>
  <moz:SearchForm>{base}/</moz:SearchForm>
</OpenSearchDescription>
"#
    );
    ([(header::CONTENT_TYPE, "application/opensearchdescription+xml; charset=utf-8")], Body::from(xml)).into_response()
}
