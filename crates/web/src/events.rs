//! Drawings for the front page on a few days of the year. On such a day the drawing takes the place of the name.
//!
//! The day is that of India and the same for everybody, so nothing about a visitor is needed. The drawings are part
//! of the page. They move only with styles, and not for people who asked their system for less movement.

use clove_core::day;
use maud::{Html, html};
use std::f32::consts::TAU;

/// The colours of the mark.
const COLOURS: [&str; 4] = ["#ffb020", "#ff6b4a", "#6a5cff", "#19b38a"];
const FLAG: [&str; 3] = ["#ff9933", "#ffffff", "#138808"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// The year that begins.
    NewYear(i64),
    Republic,
    Holi,
    Eid,
    Independence,
    Diwali,
    Christmas,
}

/// Today in India, as days since 1970.
pub fn today() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    (now + 5 * 3600 + 1800).div_euclid(86_400)
}

/// The first and the last day, for festivals that follow the moon. Calendars often differ by a day, so both count.
/// More years have to be added here, once their dates are known.
const MOVING: &[(Event, [&str; 2])] = &[
    (Event::Eid, ["2027-03-09", "2027-03-10"]),
    (Event::Holi, ["2027-03-22", "2027-03-23"]),
    (Event::Diwali, ["2027-10-28", "2027-10-30"]),
    (Event::Eid, ["2028-02-26", "2028-02-27"]),
    (Event::Holi, ["2028-03-10", "2028-03-11"]),
    (Event::Diwali, ["2028-10-16", "2028-10-18"]),
    (Event::Eid, ["2029-02-14", "2029-02-15"]),
    (Event::Holi, ["2029-02-28", "2029-03-01"]),
    (Event::Diwali, ["2029-11-04", "2029-11-06"]),
];

impl Event {
    pub fn on(today: i64) -> Option<Event> {
        match day::civil(today) {
            (year, 12, 31) => return Some(Event::NewYear(year + 1)),
            (year, 1, 1..=15) => return Some(Event::NewYear(year)),
            (_, 1, 26) => return Some(Event::Republic),
            (_, 8, 15) => return Some(Event::Independence),
            (_, 12, 24..=26) => return Some(Event::Christmas),
            _ => {}
        }
        let within = |d: &[&str; 2]| (day::parse_day(d[0])..=day::parse_day(d[1])).contains(&Some(today));
        MOVING.iter().find(|(_, days)| within(days)).map(|e| e.0)
    }

    fn greeting(self) -> String {
        match self {
            Event::NewYear(year) => format!("Happy New Year {year}"),
            Event::Republic => "Happy Republic Day".into(),
            Event::Holi => "Happy Holi".into(),
            Event::Eid => "Eid Mubarak".into(),
            Event::Independence => "Happy Independence Day".into(),
            Event::Diwali => "Happy Diwali".into(),
            Event::Christmas => "Merry Christmas".into(),
        }
    }

    /// The name of the site as a drawing, with a greeting. It leads to the game.
    pub fn show(self, play: &str) -> Html {
        html! {
            h1.unseen { "Clove Search" }
            a.event href=(play) title="Play the clove game" {
                svg viewBox="0 0 520 200" aria-hidden="true" {
                    @match self {
                        Event::NewYear(year) => (new_year(year)),
                        Event::Republic => { (ribbons()) (name(None)) },
                        Event::Holi => { (powder()) (name(Some(["#ff3d8b", "#ffb020", "#19b38a", "#2f9bff", "#8a4dff"]))) },
                        Event::Eid => { (lanterns()) (name(None)) },
                        Event::Independence => { (kites()) (name(None)) },
                        Event::Diwali => { (lamps()) (name(None)) },
                        Event::Christmas => { (lights()) (name(None)) },
                    }
                }
                span { (self.greeting()) }
            }
        }
    }
}

/// Where the mark and the name are in every drawing.
const MIDDLE: f32 = 104.0;

/// The width is fixed, because each system has another font.
fn word(colours: Option<[&str; 5]>) -> Html {
    html! {
        text x="204" y=(MIDDLE + 27.0) font-size="78" font-weight="650" textLength="200" lengthAdjust="spacingAndGlyphs" fill="currentColor" {
            @match colours {
                Some(colours) => { @for (letter, colour) in "Clove".chars().zip(colours) { tspan fill=(colour) { (letter) } } },
                None => "Clove",
            }
        }
    }
}

fn name(colours: Option<[&str; 5]>) -> Html {
    html! { g transform=(format!("translate(156 {MIDDLE})")) { g.nod { (bud(0.0, 0.0, 74.0)) } } (word(colours)) }
}

fn bud(x: f32, y: f32, size: f32) -> Html {
    html! { image href="/logo.svg" x=(x - size / 2.0) y=(y - size / 2.0) width=(size) height=(size) {} }
}

/// Class names, because the rules of our pages allow no styles inside of them.
fn late(n: usize) -> String {
    format!("late{}", n % 6)
}

fn new_year(year: i64) -> Html {
    let burst = |n: usize, x: f32, y: f32, size: f32| {
        html! {
            g transform=(format!("translate({x} {y}) scale({size})")) {
                g.burst.(late(n)) stroke=(COLOURS[n % 4]) stroke-width="3" stroke-linecap="round" {
                    @for k in 0..12 {
                        @let (sin, cos) = (k as f32 * TAU / 12.0).sin_cos();
                        line x1=(cos * 9.0) y1=(sin * 9.0) x2=(cos * 24.0) y2=(sin * 24.0) {}
                    }
                }
            }
        }
    };
    // The name turns into the year, and the mark rolls to the place of the first zero.
    html! {
        (burst(0, 50.0, 66.0, 1.35)) (burst(1, 122.0, 30.0, 0.85)) (burst(2, 474.0, 60.0, 1.4)) (burst(3, 396.0, 28.0, 0.9))
        (burst(4, 260.0, 26.0, 0.9)) (burst(5, 34.0, 158.0, 0.8)) (burst(6, 488.0, 158.0, 0.8))
        g.word { (word(None)) }
        @for (n, digit) in year.to_string().chars().enumerate() {
            g transform=(format!("translate({} {MIDDLE})", 146 + 76 * n)) {
                @if n == 1 { g.roll { (bud(0.0, 0.0, 78.0)) } } @else {
                    g.digit.(format!("digit{n}")) {
                        g.hop.(late(n)) {
                            text y="35" text-anchor="middle" font-size="98" font-weight="700" fill=(COLOURS[(n + 1) % 4]) { (digit) }
                        }
                    }
                }
            }
        }
    }
}

fn ribbons() -> Html {
    html! {
        @for (n, colour) in FLAG.iter().step_by(2).enumerate() {
            @let y = 24 + 144 * n as i32;
            @let d = format!("M4 {y}C90 {} 160 {} 260 {y}S430 {} 516 {y}", y - 40, y + 40, y + 40);
            g.ribbon.(late(n)) fill="none" {
                path d=(d) stroke=(colour) stroke-width="16" stroke-linecap="round" {}
            }
        }
    }
}

fn kites() -> Html {
    let kite = |n: usize, x: i32, y: i32| {
        html! {
            g transform=(format!("translate({x} {y})")) {
                g.sway.(late(n)) {
                    path d="M0 34C14 60 -16 74 2 110" fill="none" stroke="currentColor" stroke-opacity=".45" stroke-width="1.5" {}
                    path d="M0 -36L30 0L0 34L-30 0Z" fill=(FLAG[n]) stroke="#0003" {}
                    path d="M0 -36V34M-30 0Q0 -16 30 0" fill="none" stroke="#0005" stroke-width="1.5" {}
                }
            }
        }
    };
    html! { (kite(0, 62, 62)) (kite(1, 470, 100)) (kite(2, 426, 38)) }
}

fn powder() -> Html {
    const POWDER: [&str; 6] = ["#ff3d8b", "#ffb020", "#19b38a", "#2f9bff", "#8a4dff", "#ff6b4a"];
    html! {
        @for n in 0..6 {
            @let (x, y) = ([64, 176, 352, 456, 104, 424][n], [70, 146, 60, 128, 148, 40][n]);
            g transform=(format!("translate({x} {y})")) {
                g.puff.(late(n)) fill=(POWDER[n]) {
                    circle r=([38, 30, 32, 40, 18, 20][n]) opacity=".3" {}
                    @for k in 0..11 {
                        @let (sin, cos) = (k as f32 * TAU / 11.0 + n as f32).sin_cos();
                        @let far = 40.0 + (k * 7 % 5) as f32 * 4.0;
                        circle cx=(cos * far) cy=(sin * far) r=(2 + k * 5 % 4) {}
                    }
                }
            }
        }
    }
}

fn lanterns() -> Html {
    html! {
        // The moon holds the mark.
        path d="M150 42a62 62 0 1 0 58 88a56 56 0 1 1 -58 -88Z" fill="#ffb020" {}
        @for n in 0..4 {
            @let (x, long) = ([34, 262, 366, 476][n], [70, 6, 2, 64][n]);
            g transform=(format!("translate({x} 0)")) {
                g.hang.(late(n)) {
                    path d=(format!("M0 0V{long}")) stroke="currentColor" stroke-opacity=".45" stroke-width="1.5" {}
                    g transform=(format!("translate(0 {long})")) {
                        path d="M-9 0H9L17 14V44L9 58H-9L-17 44V14Z" fill=(COLOURS[n]) {}
                        path.glow d="M0 14C10 24 9 38 0 44C-9 38 -10 24 0 14Z" fill="#fff3c4" {}
                    }
                }
            }
        }
    }
}

fn lamps() -> Html {
    html! {
        @for n in 0..7 {
            @let (x, y) = (44 + 72 * n, [138, 177, 185, 188, 185, 177, 138][n]);
            g transform=(format!("translate({x} {y})")) {
                circle r="26" cy="-18" fill="#ffb020" opacity=".18" {}
                path.flame.(late(n)) d="M0 -40C12 -24 9 -10 0 -7C-9 -10 -12 -24 0 -40Z" fill="#ffb020" {}
                path.flame.(late(n + 1)) d="M0 -27C6 -19 5 -11 0 -9C-5 -11 -6 -19 0 -27Z" fill="#fff3c4" {}
                path d="M-25 -8Q0 2 25 -8Q20 16 0 16Q-20 16 -25 -8Z" fill="#b8502f" {}
                circle r="2.4" cy="7" fill=(COLOURS[n % 4]) {}
            }
        }
    }
}

fn lights() -> Html {
    html! {
        path d="M0 22Q86 78 173 34T346 34T520 22" fill="none" stroke="currentColor" stroke-opacity=".5" stroke-width="2" {}
        @for n in 0..9 {
            @let (x, y) = ([30, 86, 140, 190, 246, 304, 364, 428, 486][n], [36, 50, 45, 26, 14, 18, 40, 50, 36][n]);
            g transform=(format!("translate({x} {y})")) {
                path d="M-4 0H4V7H-4Z" fill="currentColor" opacity=".6" {}
                path.twinkle.(late(n)) d="M0 6C10 14 9 27 0 32C-9 27 -10 14 0 6Z" fill=(COLOURS[n % 4]) {}
            }
        }
        @for n in 0..14 {
            circle.snow.(late(n)) cx=(18 + n * 37) cy=(92 + n * 29 % 92) r=(2 + n % 3) fill="currentColor" opacity=".35" {}
        }
    }
}

/// The day to show. `/?day=2027-10-29` lets everybody see the drawing of another day.
pub fn asked(day: Option<&str>) -> i64 {
    day.and_then(day::parse_day).unwrap_or_else(today)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_with_a_drawing() {
        let on = |d: &str| Event::on(day::parse_day(d).unwrap());
        assert_eq!(on("2026-12-31"), Some(Event::NewYear(2027)));
        assert_eq!(on("2027-01-01"), Some(Event::NewYear(2027)));
        assert_eq!(on("2027-01-15"), Some(Event::NewYear(2027)));
        assert_eq!(on("2027-01-16"), None);
        assert_eq!(on("2031-08-15"), Some(Event::Independence));
        assert_eq!(on("2027-10-29"), Some(Event::Diwali));
        assert_eq!(on("2029-03-01"), Some(Event::Holi));
        assert_eq!(on("2027-06-01"), None);
        // A date with a mistake would hide a festival without a word.
        for (event, days) in MOVING {
            let [first, last] = days.map(|d| day::parse_day(d).unwrap());
            assert!((1..=2).contains(&(last - first)), "{days:?}");
            assert_eq!(Event::on(first), Some(*event));
        }
    }
}
