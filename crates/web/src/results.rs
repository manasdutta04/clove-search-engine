//! The page with results.

use crate::{
    view,
    wishes::{Asked, Settings, Time},
};
use base64::{Engine, prelude::BASE64_STANDARD};
use clove_core::{
    answer::{self, Answer},
    day,
    shortcut::encode,
};
use clove_index::{
    photos::Photo,
    search::{About, Hit, PER_PAGE, Results},
    snippet::Marked,
};
use maud::{Html, html};

fn marked(text: &Marked) -> Html {
    html! { @for (piece, on) in text { @if *on { b { (piece) } } @else { (piece) } } }
}

pub fn page(asked: &Asked, s: &Settings, found: &Results) -> Html {
    let q = asked.q.trim();
    let answer = if asked.page() == 0 { answer::answer(q) } else { None };
    view::page(
        &format!("{q} - Clove Search"),
        "results",
        s,
        html! {
            header.top {
                a.name href=(s.link("/", &[])) aria-label="Clove Search, front page" { (view::mark()) }
                (view::field(q, s, false))
                (view::gear(s))
            }
            (filters(q, s))
            main {
                h1.unseen { "Results for " (q) }
                @if let Some(a) = &found.about { (about_box(a)) }
                div.found {
                    @if let Some(a) = &answer { (answer_box(a)) }
                    @if let Some(better) = &found.spelling {
                        p.note { "Did you mean " (again(better, s)) "?" }
                    }
                    @if found.hits.is_empty() {
                        (nothing(q, s, asked.page() > 0, answer.is_some()))
                    } @else {
                        p.count { (count(found, asked.page())) }
                        ol.hits start=(asked.page() * PER_PAGE + 1) { @for hit in &found.hits { li { (result(hit)) } } }
                        (pager(q, s, asked.page(), found.more))
                        section.elsewhere {
                            h2 { "Not what you were looking for?" }
                            p { "Ask another search engine. It will see your search." }
                            (others(q))
                        }
                    }
                }
            }
            (view::footer(s))
        },
    )
}

/// A link that starts another search. With hidden searches it has to be a form.
fn again(q: &str, s: &Settings) -> Html {
    step(q, s, &[], html! { (q) })
}

fn step(q: &str, s: &Settings, more: &[(&str, &str)], label: Html) -> Html {
    if !s.hide {
        let mut all = vec![("q", q)];
        all.extend(more);
        return html! { a href=(s.link("/search", &all)) { (label) } };
    }
    html! {
        form.link action="/search" method="post" {
            input type="hidden" name="q" value=(q);
            @for (name, value) in more.iter().copied().chain(s.pairs()) { input type="hidden" name=(name) value=(value); }
            button type="submit" { (label) }
        }
    }
}

/// The filters are lists of links and not `select` fields: those are drawn by the system, which
/// does not always follow the colours of the page.
fn filters(q: &str, s: &Settings) -> Html {
    let time = Time::ALL.iter().find(|t| t.0 == s.time).map_or("Any time", |t| t.2);
    let language = if s.lang.is_some() { "English only" } else { "All languages" };
    html! {
        nav.filters aria-label="Filters" {
            (view::menu(time, "Time", s.time != Time::Any, html! {
                @for (value, _, label) in Time::ALL {
                    (choice(q, &Settings { time: value, ..s.clone() }, label, value == s.time))
                }
            }))
            (view::menu(language, "Language", s.lang.is_some(), html! {
                (choice(q, &Settings { lang: None, ..s.clone() }, "All languages", s.lang.is_none()))
                (choice(q, &Settings { lang: Some("en"), ..s.clone() }, "English only", s.lang.is_some()))
            }))
            (view::menu(if s.unsafe_search { "Safe search off" } else { "Safe search" }, "Safe search", s.unsafe_search, html! {
                (choice(q, &Settings { unsafe_search: false, ..s.clone() }, "On", !s.unsafe_search))
                (choice(q, &Settings { unsafe_search: true, ..s.clone() }, "Off", s.unsafe_search))
            }))
        }
    }
}

fn choice(q: &str, s: &Settings, label: &str, on: bool) -> Html {
    html! { li.on[on] { (step(q, s, &[], html! { span { (label) } @if on { (view::tick()) span.unseen { " (chosen)" } } })) } }
}

fn count(found: &Results, page: usize) -> String {
    let pages = clove_core::calc::show(found.total as f64);
    let noun = if found.total == 1 { "page" } else { "pages" };
    if page == 0 { format!("{pages} {noun} found") } else { format!("Part {} of {pages} {noun}", page + 1) }
}

fn answer_box(a: &Answer) -> Html {
    html! {
        section.answer aria-label=(a.kind) {
            @if let Some(colour) = &a.colour {
                svg.swatch viewBox="0 0 1 1" aria-hidden="true" { rect width="1" height="1" fill=(colour) {} }
            }
            div { p.question { (a.question) } p.value { (a.answer) } }
        }
    }
}

fn about_box(a: &About) -> Html {
    let site = a.official.as_ref().and_then(|o| url::Url::parse(o).ok());
    let host = site.as_ref().and_then(|u| u.host_str()).map(|h| h.trim_start_matches("www.").to_string());
    let own = url::Url::parse(&a.url).ok().filter(|_| a.own);
    let own = own.as_ref().and_then(|u| u.host_str()).map(|h| h.trim_start_matches("www."));
    html! {
        aside.about aria-label=(format!("About {}", a.name)) {
            @if let Some(p) = &a.photo { (photo(p)) }
            h2 { (a.name) }
            @if !a.kind.is_empty() { p.kind { (a.kind) } }
            p.words { (a.text) }
            p.go {
                a href=(a.url) rel="noreferrer noopener" { (own.unwrap_or("Read more")) }
                @for link in &a.links { a href=(link) rel="noreferrer noopener" { (place(link)) } }
                @if let (Some(site), Some(host)) = (&site, &host) {
                    a href=(site) rel="noreferrer noopener" { span.unseen { "Official site: " } (host) }
                }
            }
            p.source {
                @if let Some(host) = own {
                    "From " (host) ", the person's own site"
                } @else {
                    "From " a href=(a.url) rel="noreferrer noopener" { "Wikipedia" } ", "
                    a href="https://creativecommons.org/licenses/by-sa/4.0/" rel="noreferrer noopener" { "CC BY-SA 4.0" }
                }
                @if let Some(p) = &a.photo { (credit(p)) }
            }
        }
    }
}

/// `GitHub` for a page there, and the address for sites that are less known.
fn place(link: &str) -> String {
    let host = url::Url::parse(link).ok().and_then(|u| Some(u.host_str()?.trim_start_matches("www.").to_string()));
    let host = host.unwrap_or_default();
    let known = match host.as_str() {
        "github.com" => "GitHub",
        "gitlab.com" => "GitLab",
        "linkedin.com" | "in.linkedin.com" => "LinkedIn",
        "x.com" | "twitter.com" => "X",
        "bsky.app" => "Bluesky",
        "instagram.com" => "Instagram",
        "facebook.com" => "Facebook",
        "youtube.com" => "YouTube",
        "medium.com" => "Medium",
        "dev.to" => "DEV",
        "huggingface.co" => "Hugging Face",
        "peerlist.io" => "Peerlist",
        "orcid.org" => "ORCID",
        "scholar.google.com" => "Google Scholar",
        _ => return host,
    };
    known.to_string()
}

/// A part of the page, like the icons. The words next to it say what it shows.
fn photo(p: &Photo) -> Html {
    let address = format!("data:image/jpeg;base64,{}", BASE64_STANDARD.encode(&p.jpeg));
    html! { img.photo src=(address) alt="" width=(p.width) height=(p.height); }
}

/// Who made the picture, and what others may do with it. Free licences ask for this.
fn credit(p: &Photo) -> Html {
    html! {
        br;
        "Picture: "
        a href=(p.page) rel="noreferrer noopener" { @if p.author.is_empty() { "Wikimedia" } @else { (p.author) } }
        ", "
        @if p.licence_url.is_empty() { (p.licence) } @else {
            a href=(p.licence_url) rel="noreferrer noopener" { (p.licence) }
        }
    }
}

/// The icon of a site. It is part of the page: a request for each would leave a list of the sites in
/// the cache of the browser. Loading them from the sites would even tell those who searched.
fn icon(png: &[u8]) -> Html {
    let address = format!("data:image/png;base64,{}", BASE64_STANDARD.encode(png));
    html! { span.tile.real { img src=(address) alt="" width="20" height="20"; } }
}

/// For a site without an icon: a letter in a colour that is always the same.
fn tile(name: &str, host: &str) -> Html {
    let letter = name.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().to_string();
    let colour = host.bytes().fold(0u32, |n, b| n.wrapping_mul(31).wrapping_add(b.into())) % 8;
    html! { span class=(format!("tile t{colour}")) aria-hidden="true" { (letter) } }
}

/// Said openly, because nobody has checked what is on the page.
const CLOSED: &str = "This site does not let Clove Search read its pages.";

fn result(hit: &Hit) -> Html {
    let host = hit.crumbs.split(" › ").next().unwrap_or("");
    let name = hit.site.as_deref().unwrap_or(host);
    // Only http and https addresses are in the index, so this can never be a script.
    html! {
        article lang=[(!hit.lang.is_empty()).then_some(&hit.lang)] {
            a.title href=(hit.url) rel="noreferrer noopener" {
                span.from {
                    @if let Some(png) = &hit.icon { (icon(png)) } @else { (tile(name, host)) }
                    span.where {
                        span.site { (name) }
                        // Without a name of its own, a front page would say the same twice.
                        @if hit.crumbs != name { span.crumbs dir="ltr" { (hit.crumbs) } }
                    }
                }
                h2 { (marked(&hit.title)) }
            }
            p.text { @if let Some(d) = hit.published { span.date { (day::show(d)) } " " } (marked(&hit.snippet)) @if hit.closed { @if !hit.snippet.is_empty() { ". " } (CLOSED) } }
            details.why lang="en" {
                summary title="Why this result" { (view::info()) span { "Why this result" } }
                ul {
                    @for (why, by) in &hit.reasons {
                        li { span.by { "× " (format!("{by:.2}")) } " " (why) }
                    }
                    li { @match hit.trackers {
                        _ if hit.closed => "Listed by its address. What it is called comes from Wikipedia or from the address",
                        0 => "No known trackers found on the page",
                        1 => "1 known ad or tracking script on the page",
                        n => { (n) " known ad or tracking scripts on the page" }
                    } }
                }
            }
        }
    }
}

fn pager(q: &str, s: &Settings, page: usize, more: bool) -> Html {
    let (before, after) = (page.to_string(), (page + 2).to_string());
    html! {
        @if page > 0 || more {
            nav.pager aria-label="More results" {
                @if page > 0 { (step(q, s, &[("p", &before)], html! { "Previous" })) }
                span { "Page " (page + 1) }
                @if more { (step(q, s, &[("p", &after)], html! { "Next" })) }
            }
        }
    }
}

fn nothing(q: &str, s: &Settings, later: bool, answered: bool) -> Html {
    html! {
        section.nothing {
            @if later {
                p { "There are no more results." }
            } @else {
                @if !answered { h2 { "Nothing found" } }
                p { "The index of Clove Search is still small. These words are not on any page in it"
                    @if s.time != Time::Any { ", or not on one from this time" } "." }
                p { "You can ask another search engine. It will see your search:" }
                (others(q))
            }
        }
    }
}

fn others(q: &str) -> Html {
    let e = encode(q);
    html! {
        p.others {
            a href=(format!("https://duckduckgo.com/?q={e}")) rel="noreferrer" { "DuckDuckGo" }
            a href=(format!("https://search.brave.com/search?q={e}")) rel="noreferrer" { "Brave Search" }
            a href=(format!("https://www.mojeek.com/search?q={e}")) rel="noreferrer" { "Mojeek" }
            a href=(format!("https://marginalia-search.com/search?query={e}")) rel="noreferrer" { "Marginalia" }
        }
    }
}
