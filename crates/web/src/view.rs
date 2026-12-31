//! The parts that all pages share.

use crate::wishes::Settings;
use maud::{DOCTYPE, Html, html};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::LazyLock,
};

/// Changes with the styles and scripts, so that a browser never uses old ones with a new page.
static VERSION: LazyLock<String> = LazyLock::new(|| {
    let mut h = DefaultHasher::new();
    [include_str!("../assets/style.css"), include_str!("../assets/search.js"), include_str!("../assets/game.js")]
        .hash(&mut h);
    format!("{:08x}", h.finish() as u32)
});

/// The same file as the icon of the Clove browser.
pub fn mark() -> Html {
    html! { img.bud src="/logo.svg" alt="" width="32" height="32"; }
}

fn glass() -> Html {
    Html::from_already_escaped(r#"<svg viewBox="0 0 20 20" aria-hidden="true"><circle cx="9" cy="9" r="5" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M13 13l3.5 3.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>"#.into())
}

fn line(d: &str) -> Html {
    html! {
        svg.icon viewBox="0 0 20 20" aria-hidden="true" {
            path d=(d) fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" {}
        }
    }
}

pub fn arrow() -> Html {
    line("M6 8l4 4 4-4")
}

pub fn tick() -> Html {
    line("M4.5 10.5l3.5 3.5 7.5-8")
}

pub fn info() -> Html {
    line("M10 9.2v4.3M10 6.6v.1M17.2 10a7.2 7.2 0 1 1-14.4 0a7.2 7.2 0 0 1 14.4 0Z")
}

/// The way to the settings, at the right end of the top.
pub fn gear(s: &Settings) -> Html {
    html! {
        a.gear href=(s.link("/settings", &[])) title="Settings" aria-label="Settings" {
            (line("M3 6h7M14 6h3M3 14h3M10 14h7M12 4a2 2 0 1 0 0 4a2 2 0 1 0 0-4ZM8 12a2 2 0 1 0 0 4a2 2 0 1 0 0-4Z"))
        }
    }
}

/// A list that opens when it is used. It works without scripts.
pub fn menu(now: &str, what: &str, changed: bool, inside: Html) -> Html {
    html! {
        // Those with the same name close each other.
        details.menu.changed[changed] name="filter" {
            summary { span.unseen { (what) ": " } (now) (arrow()) }
            ul { (inside) }
        }
    }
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
                link rel="stylesheet" href=(format!("/style.css?v={}", *VERSION));
                link rel="icon" href="/favicon.ico" sizes="any";
                link rel="icon" href="/logo.svg" type="image/svg+xml";
                link rel="search" type="application/opensearchdescription+xml" title="Clove Search" href=(s.link("/opensearch.xml", &[]));
                script src=(format!("/search.js?v={}", *VERSION)) defer {}
                @if class == "play" { script src=(format!("/game.js?v={}", *VERSION)) defer {} }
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
                @for (path, name) in [("/about", "About"), ("/privacy", "Privacy"), ("/add", "Add to your browser"), ("/shortcuts", "Shortcuts"), ("/play", "Game"), ("/settings", "Settings")] {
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
            header.top { a.name href=(s.link("/", &[])) aria-label="Clove Search, front page" { (mark()) } (field("", s, false)) (gear(s)) }
            main { h1 { (title) } (inside) }
            (footer(s))
        },
    )
}
