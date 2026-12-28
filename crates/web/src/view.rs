//! The parts that all pages share.

use crate::wishes::Settings;
use maud::{DOCTYPE, Html, html};

const BUD: &str = "M27.79 16.00C27.79 17.54 28.66 19.23 29.12 21.43C29.58 23.64 29.29 26.21 27.75 27.75C26.21 29.29 23.64 29.58 21.43 29.12C19.23 28.66 17.54 27.79 16.00 27.79C14.46 27.79 12.77 28.66 10.57 29.12C8.36 29.58 5.79 29.29 4.25 27.75C2.71 26.21 2.42 23.64 2.88 21.43C3.34 19.23 4.21 17.54 4.21 16.00C4.21 14.46 3.34 12.77 2.88 10.57C2.42 8.36 2.71 5.79 4.25 4.25C5.79 2.71 8.36 2.42 10.57 2.88C12.77 3.34 14.46 4.21 16.00 4.21C17.54 4.21 19.23 3.34 21.43 2.88C23.64 2.42 26.21 2.71 27.75 4.25C29.29 5.79 29.58 8.36 29.12 10.57C28.66 12.77 27.79 14.46 27.79 16.00Z M16 11.4a4.6 4.6 0 1 0 0 9.2a4.6 4.6 0 1 0 0-9.2Z";

pub fn mark() -> Html {
    html! { svg.bud viewBox="0 0 32 32" aria-hidden="true" { path fill="currentColor" fill-rule="evenodd" d=(BUD) {} } }
}

fn glass() -> Html {
    Html::from_already_escaped(r#"<svg viewBox="0 0 20 20" aria-hidden="true"><circle cx="9" cy="9" r="5" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M13 13l3.5 3.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>"#.into())
}

/// A whole page. `class` says which kind it is.
pub fn page(title: &str, class: &str, s: &Settings, inside: Html) -> Html {
    html! {
        (DOCTYPE)
        html lang="en" data-theme=[s.theme] {
            head {
                meta charset="utf-8";
                title { (title) }
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content=(s.theme.unwrap_or("light dark"));
                meta name="referrer" content="no-referrer";
                @if class == "home" {
                    meta name="description" content="A private, neutral web search engine with its own index. No AI, no account, no tracking.";
                } @else if class == "results" {
                    meta name="robots" content="noindex";
                }
                link rel="stylesheet" href="/style.css";
                link rel="icon" href="/favicon.ico" sizes="any";
                link rel="icon" href="/logo.svg" type="image/svg+xml";
                link rel="search" type="application/opensearchdescription+xml" title="Clove Search" href=(s.link("/opensearch.xml", &[]));
                script src="/search.js" defer {}
            }
            body class=(class) { (inside) }
        }
    }
}

/// The search field. It is a normal form, so it works without scripts.
pub fn field(q: &str, s: &Settings, focus: bool) -> Html {
    html! {
        form.field role="search" action="/search" method=(if s.hide { "post" } else { "get" }) {
            input #q type="search" name="q" value=(q) placeholder="Search the web" aria-label="Search the web"
                autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" maxlength="400" autofocus[focus];
            @for (name, value) in s.pairs() { input type="hidden" name=(name) value=(value); }
            button type="submit" aria-label="Search" { (glass()) }
        }
    }
}

pub fn footer(s: &Settings) -> Html {
    html! {
        footer {
            nav aria-label="About Clove Search" {
                @for (path, name) in [("/about", "About"), ("/privacy", "Privacy"), ("/add", "Add to your browser"), ("/shortcuts", "Shortcuts"), ("/settings", "Settings")] {
                    a href=(s.link(path, &[])) { (name) }
                }
                a href="https://github.com/manasdutta04/clove-search-engine" rel="noreferrer" { "Source code" }
            }
        }
    }
}

/// A page with text to read.
pub fn article(title: &str, s: &Settings, inside: Html) -> Html {
    page(
        &format!("{title} - Clove Search"),
        "article",
        s,
        html! {
            header.top { a.name href=(s.link("/", &[])) aria-label="Clove Search, front page" { (mark()) } (field("", s, false)) }
            main { h1 { (title) } (inside) }
            (footer(s))
        },
    )
}
