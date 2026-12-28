//! The page with results.

use crate::{
    view,
    wishes::{Asked, LANGUAGES, Settings, Time},
};
use clove_core::{
    answer::{self, Answer},
    day,
    shortcut::encode,
};
use clove_index::{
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
            }
            (filters(q, s))
            main {
                h1.unseen { "Results for " (q) }
                @if let Some(a) = &answer { (answer_box(a)) }
                @if let Some(better) = &found.spelling {
                    p.note { "Did you mean " (again(better, s)) "?" }
                }
                @if let Some(a) = &found.about { (about_box(a)) }
                @if found.hits.is_empty() {
                    (nothing(q, s, asked.page() > 0, answer.is_some()))
                } @else {
                    p.count { (count(found, asked.page())) }
                    ol.hits start=(asked.page() * PER_PAGE + 1) { @for hit in &found.hits { li { (result(hit)) } } }
                    (pager(q, s, asked.page(), found.more))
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

fn filters(q: &str, s: &Settings) -> Html {
    html! {
        form.filters action="/search" method=(if s.hide { "post" } else { "get" }) aria-label="Filters" {
            input type="hidden" name="q" value=(q);
            @for (name, value) in s.pairs().into_iter().filter(|(n, _)| !["lang", "safe", "time"].contains(n)) {
                input type="hidden" name=(name) value=(value);
            }
            select name="time" aria-label="Time" {
                @for (time, value, label) in Time::ALL { option value=(value) selected[time == s.time] { (label) } }
            }
            select name="lang" aria-label="Language" {
                option value="" { "Any language" }
                @for (code, name) in LANGUAGES { option value=(code) selected[s.lang == Some(code)] { (name) } }
            }
            select name="safe" aria-label="Safe search" {
                option value="" { "Safe search on" }
                option value="off" selected[s.unsafe_search] { "Safe search off" }
            }
            button type="submit" { "Apply" }
        }
    }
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
    html! {
        aside.about aria-label=(format!("About {}", a.name)) {
            h2 { (a.name) }
            @if !a.kind.is_empty() { p.kind { (a.kind) } }
            p { (a.text) }
            @if let (Some(site), Some(host)) = (&site, &host) {
                p { "Official site: " a href=(site) rel="noreferrer noopener" { (host) } }
            }
            p.source {
                "From " a href=(a.url) rel="noreferrer noopener" { "Wikipedia" } ", "
                a href="https://creativecommons.org/licenses/by-sa/4.0/" rel="noreferrer noopener" { "CC BY-SA 4.0" }
            }
        }
    }
}

fn result(hit: &Hit) -> Html {
    // Only http and https addresses are in the index, so this can never be a script.
    html! {
        article lang=[(!hit.lang.is_empty()).then_some(&hit.lang)] {
            a.title href=(hit.url) rel="noreferrer noopener" {
                @if let Some(site) = &hit.site { span.site { (site) } }
                span.crumbs dir="ltr" { (hit.crumbs) }
                h2 { (marked(&hit.title)) }
            }
            p.text { @if let Some(d) = hit.published { span.date { (day::show(d)) } " " } (marked(&hit.snippet)) }
            details lang="en" {
                summary { "Why this result" }
                ul {
                    @for (why, by) in &hit.reasons {
                        li { span.by { "× " (format!("{by:.2}")) } " " (why) }
                    }
                    li { @match hit.trackers {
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
                @if more { (step(q, s, &[("p", &after)], html! { "Next" })) }
            }
        }
    }
}

fn nothing(q: &str, s: &Settings, later: bool, answered: bool) -> Html {
    let e = encode(q);
    html! {
        section.nothing {
            @if later {
                p { "There are no more results." }
            } @else {
                @if !answered { h2 { "Nothing found" } }
                p { "The index of Clove Search is still small. These words are not on any page in it"
                    @if s.time != Time::Any { ", or not on one from this time" } "." }
                p { "You can ask another search engine. It will see your search:" }
                p.others {
                    a href=(format!("https://duckduckgo.com/?q={e}")) rel="noreferrer" { "DuckDuckGo" }
                    a href=(format!("https://search.brave.com/search?q={e}")) rel="noreferrer" { "Brave Search" }
                    a href=(format!("https://www.mojeek.com/search?q={e}")) rel="noreferrer" { "Mojeek" }
                    a href=(format!("https://marginalia-search.com/search?query={e}")) rel="noreferrer" { "Marginalia" }
                }
            }
        }
    }
}
