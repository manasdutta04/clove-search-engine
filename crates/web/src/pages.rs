//! The front page and the pages that explain things.

use crate::{
    events::Event,
    view::{article, field, footer, gear, mark, page},
    wishes::Settings,
};
use clove_core::{calc, day, shortcut};
use clove_index::build::Stats;
use maud::{Html, html};

/// `today` is a day since 1970, for the drawings on some of them.
pub fn home(s: &Settings, today: i64) -> Html {
    page(
        "Clove Search",
        "home",
        s,
        html! {
            header.corner {
                a href=(s.link("/add", &[])) { "Add to your browser" }
                (gear(s))
            }
            main {
                @if let Some(event) = Event::on(today) { (event.show(&s.link("/play", &[]))) } @else {
                    h1 { (mark()) span { "Clove" } span.unseen { " Search" } }
                }
                (field("", s, true))
                p.promise { "Private search from an index of its own. No AI, no account, no tracking." }
            }
            (footer(s))
        },
    )
}

/// The game has the whole window.
pub fn play(s: &Settings) -> Html {
    page(
        "Clove Spin - Clove Search",
        "play",
        s,
        html! {
            header {
                a.name href=(s.link("/", &[])) aria-label="Clove Search, front page" { (mark()) }
                p.score { span { "Caught " b #points { "0" } } span { "Best " b #best { "0" } } }
                (gear(s))
            }
            main {
                canvas #game tabindex="0" role="img" aria-label="A clove with four petals, and drops that come towards it" {}
                div #menu {
                    div {
                        h1 { "Clove Spin" }
                        p #said role="status" { "Turn the clove. Catch each drop with the petal of its colour." }
                    }
                    div {
                        button #start type="button" hidden { "Play" }
                        p.touch { "Tap the left or right half to turn" }
                        p.keys { "Arrow keys or space to turn" }
                        noscript { p { "The game needs scripts. Everything else here works without them." } }
                    }
                }
            }
        },
    )
}

pub fn about(s: &Settings, stats: &Stats) -> Html {
    let number = |n: usize| calc::show(n as f64);
    article(
        "About",
        s,
        html! {
            p { "Clove Search is a search engine with its own crawler, its own index and its own ranking. It does not
                 pass your search on to Google or Bing." }
            h2 { "The index" }
            dl {
                dt { "Pages" } dd { (number(stats.pages)) }
                dt { "Known sites" } dd { (number(stats.sites)) }
                dt { "Links between sites" } dd { (number(stats.links)) }
                dt { "Built" } dd { (day::show(stats.built.div_euclid(86_400))) }
            }
            p { "That is small. Large search engines know billions of pages, so many searches will find little here." }
            h2 { "How results are put in order" }
            ul {
                li { "How well the words of your search fit the title, the text, and what other sites call the page." }
                li { "How many different sites link to the page and to its site." }
                li { "Signs of a poor page: very little text, repeated words, many ad and tracking scripts." }
                li { "The same search gives the same results to everybody. Nobody can pay for a place." }
            }
            p { "Open " b { "Why this result" } " under any result to see what counted, and by how much." }
            h2 { "The crawler" }
            p { "It follows robots.txt, visits a site with one request at a time and rests between them. To keep a page out
                 of the index, use a robots.txt rule or a " code { "noindex" } " tag." }
            p { "Some servers refuse the crawler without such a rule. If we know of such a site, its front page can still
                 be found by its name. The result then says that we could not read it." }
        },
    )
}

pub fn privacy(s: &Settings) -> Html {
    article(
        "Privacy",
        s,
        html! {
            p.lead { "We do not know who you are or what you search for, because we do not write it down." }
            h2 { "What we do not do" }
            ul {
                li { "We keep no log of searches." }
                li { "We set no cookies and store nothing in your browser." }
                li { "We make no identifier for you or your browser." }
                li { "Our pages load nothing from other companies." }
                li { "Suggestions come from titles of web pages, not from what other people typed." }
            }
            h2 { "What happens to your IP address" }
            p { "Your connection needs it, so our server sees it while it answers. To stop floods of requests we count
             requests in memory under a scrambled form of the address. The key for that is random, and once an hour
             it is replaced and all counts are deleted. Nothing of it is written to disk." }
            h2 { "What others can still see" }
            ul {
                li { "The page you open sees your visit, but not what you searched for." }
                li { "Your browser keeps the results page in its history, with your search in the address. Turn on "
                     a href=(s.link("/settings", &[])) { "Keep searches out of the address" } " to avoid that." }
                li { "Shortcuts such as " code { "!w" } " send your search to the other site, because that is their purpose." }
                li { "While you type, letters are sent to us for suggestions. We do not keep them. You can turn suggestions
                      off in your browser." }
            }
            h2 { "How to check this" }
            p { "The whole program is public. That shows what the software does. It cannot prove what a certain server
                 runs, so you can also run your own." }
        },
    )
}

pub fn shortcuts(s: &Settings) -> Html {
    article(
        "Shortcuts",
        s,
        html! {
            p { "Start or end a search with one of these to go straight to another site: " code { "!w clove" } " opens
                 Wikipedia. The other site then sees your search." }
            table {
                thead { tr { th scope="col" { "Shortcut" } th scope="col" { "Opens" } } }
                tbody { @for item in shortcut::ALL { tr { td { code { "!" (item.key) } } td { (item.name) } } } }
            }
            h2 { "Search more exactly" }
            table {
                thead { tr { th scope="col" { "Write" } th scope="col" { "To find" } } }
                tbody {
                    @for (write, find) in [
                        ("\"clove tree\"", "Pages with exactly these words together"),
                        ("clove -cigarette", "Pages without a word"),
                        ("clove site:wikipedia.org", "Pages of one site"),
                        ("clove -site:example.org", "Pages of all other sites"),
                        ("intitle:clove", "Pages with a word in the title"),
                        ("inurl:spice", "Pages with a word in the address"),
                        ("clove lang:de", "Pages in one language"),
                        ("clove after:2024-06", "Pages dated from that day on"),
                        ("clove before:2020", "Pages dated earlier"),
                        ("12 * (3 + 4)", "A result, worked out here"),
                        ("10 km in miles", "The same amount in another unit"),
                        ("5 lakh in million", "The same with large numbers"),
                        ("time in london", "What time it is there"),
                    ] { tr { td { code { (write) } } td { (find) } } }
                }
            }
        },
    )
}

fn setting(name: &str, what: &str, control: Html) -> Html {
    html! { div.setting { div { h3 { (name) } p { (what) } } (control) } }
}

/// Choices next to each other. Each is a link to this page with that setting.
fn segments(all: &[(&str, Settings, bool)]) -> Html {
    html! {
        div.segments {
            @for (label, to, on) in all {
                a href=(to.link("/settings", &[])) aria-current=[on.then_some("true")] { (label) }
            }
        }
    }
}

pub fn settings(s: &Settings, base: &str) -> Html {
    let address = format!("{base}{}", s.link("/search", &[("q", "SEARCH")]).replace("SEARCH", "%s"));
    let changed = !s.pairs().is_empty();
    article(
        "Settings",
        s,
        html! {
            p.lead { "A choice works right away. Nothing is stored: your settings are part of the address." }
            div.settings {
                (setting("Language", "Most pages in the index are in English.", segments(&[
                    ("All", Settings { lang: None, ..s.clone() }, s.lang.is_none()),
                    ("English only", Settings { lang: Some("en"), ..s.clone() }, s.lang.is_some()),
                ])))
                (setting("Safe search", "Leaves out pages for adults.", segments(&[
                    ("On", Settings { unsafe_search: false, ..s.clone() }, !s.unsafe_search),
                    ("Off", Settings { unsafe_search: true, ..s.clone() }, s.unsafe_search),
                ])))
                (setting("Look", "The colours of all pages.", segments(&[
                    ("System", Settings { theme: None, ..s.clone() }, s.theme.is_none()),
                    ("Light", Settings { theme: Some("light"), ..s.clone() }, s.theme == Some("light")),
                    ("Dark", Settings { theme: Some("dark"), ..s.clone() }, s.theme == Some("dark")),
                ])))
                (setting("Keep searches out of the address", "They will not be in the history of your browser.", segments(&[
                    ("On", Settings { hide: true, ..s.clone() }, s.hide),
                    ("Off", Settings { hide: false, ..s.clone() }, !s.hide),
                ])))
            }
            p { a.button href=(s.link("/", &[])) { "Search with these settings" } }
            h2 { "Keep these settings" }
            p { @if changed { "Bookmark " a href=(s.link("/", &[])) { "your front page" } ", or use this search address in your browser:" }
                @else { "This is the search address for your browser:" } }
            p { code.address { (address) } }
            @if s.hide {
                p { "Searches from the address bar of your browser are always in the address. Only searches from our own
                     pages can be kept out of it." }
            }
            p { a href=(s.link("/add", &[])) { "How to add it to your browser" } }
        },
    )
}

pub fn add(s: &Settings, base: &str) -> Html {
    let address = format!("{base}{}", s.link("/search", &[("q", "SEARCH")]).replace("SEARCH", "%s"));
    let suggest = format!("{base}/suggest?q=%s");
    article(
        "Add to your browser",
        s,
        html! {
            p { "Clove Search works in every browser that lets you add a search engine. You will need this address:" }
            p { code.address { (address) } }
            h2 { "Clove, Chrome, Brave, Edge, Vivaldi and Opera" }
            ol {
                li { "Search for something here once. Your browser then knows Clove Search." }
            li { "Open the settings, then " b { "Search engine" } ", then " b { "Manage search engines and site search" } "." }
            li { "Find " b { "Clove Search" } " under " b { "Inactive shortcuts" } " and choose " b { "Activate" } "." }
            li { "Open the menu beside it and choose " b { "Make default" } "." }
        }
        p { "If it is not in the list, choose " b { "Add" } " and paste the address from above." }
        h2 { "Firefox" }
            ol {
                li { "Click in the address bar while this page is open." }
                li { "Choose " b { "Add Clove Search" } " in the list below the address bar, or right-click the address bar." }
                li { "Open Settings, then " b { "Search" } ", and choose it as the default." }
            }
            h2 { "Safari" }
            p { "Safari only offers a fixed list of search engines. Use Clove Search as your home page there: "
                code { (base) (s.link("/", &[])) } }
            h2 { "Suggestions" }
            p { "If your browser asks for a suggestion address, use " code.address { (suggest) } }
        },
    )
}

pub fn problem(s: &Settings, title: &str, text: &str) -> Html {
    article(title, s, html! { p { (text) } p { a href=(s.link("/", &[])) { "Go to the front page" } } })
}
