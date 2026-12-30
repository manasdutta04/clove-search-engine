//! What time it is in a place, for searches such as `time in london`.

use chrono::{DateTime, Offset, Utc};
use chrono_tz::{TZ_VARIANTS, Tz};

/// Places that do not have the name of their time zone. Countries with several zones are left out.
const PLACES: &[(&str, &[&str])] = &[
    (
        "Asia/Kolkata",
        &[
            "india",
            "delhi",
            "new delhi",
            "mumbai",
            "bombay",
            "bangalore",
            "bengaluru",
            "chennai",
            "hyderabad",
            "pune",
            "ahmedabad",
            "jaipur",
            "lucknow",
            "goa",
            "kerala",
        ],
    ),
    ("Europe/London", &["uk", "united kingdom", "england", "britain", "scotland", "manchester"]),
    ("Europe/Dublin", &["ireland"]),
    ("Europe/Paris", &["france"]),
    ("Europe/Berlin", &["germany", "munich", "frankfurt", "hamburg"]),
    ("Europe/Rome", &["italy", "milan"]),
    ("Europe/Madrid", &["barcelona"]),
    ("Europe/Amsterdam", &["netherlands"]),
    ("Europe/Zurich", &["switzerland", "geneva"]),
    ("Europe/Stockholm", &["sweden"]),
    ("Europe/Oslo", &["norway"]),
    ("Europe/Copenhagen", &["denmark"]),
    ("Europe/Kyiv", &["ukraine", "kiev"]),
    ("America/New_York", &["washington dc", "boston", "miami", "atlanta", "philadelphia"]),
    ("America/Chicago", &["houston", "dallas", "austin", "texas"]),
    ("America/Los_Angeles", &["california", "san francisco", "seattle", "las vegas", "san diego"]),
    ("America/Toronto", &["ottawa", "montreal"]),
    ("Asia/Tokyo", &["osaka", "kyoto"]),
    ("Asia/Seoul", &["south korea", "korea"]),
    ("Asia/Shanghai", &["china", "beijing"]),
    ("Asia/Dubai", &["uae", "abu dhabi"]),
    ("Asia/Riyadh", &["saudi arabia", "mecca", "jeddah"]),
    ("Asia/Karachi", &["pakistan", "lahore", "islamabad"]),
    ("Asia/Dhaka", &["bangladesh"]),
    ("Asia/Kathmandu", &["nepal"]),
    ("Asia/Colombo", &["sri lanka"]),
    ("Asia/Bangkok", &["thailand"]),
    ("Asia/Kuala_Lumpur", &["malaysia"]),
    ("Asia/Manila", &["philippines"]),
    ("Pacific/Auckland", &["new zealand", "wellington"]),
    ("Africa/Johannesburg", &["south africa", "cape town"]),
];

fn known(place: &str) -> Option<Tz> {
    PLACES.iter().find(|(_, names)| names.contains(&place))?.0.parse().ok()
}

/// `london` for `Europe/London`.
fn zone(place: &str) -> Option<Tz> {
    // `US/Central` and the like are not places. Two islands are better known as days of the year.
    let odd = ["US/", "Canada/", "Brazil/", "Mexico/", "Chile/", "Etc/GMT", "America/North_Dakota/"];
    if matches!(place, "easter" | "christmas") {
        return None;
    }
    let fits = |z: &&Tz| {
        let name = z.name();
        let last = name.rsplit('/').next().unwrap_or(name);
        last.replace('_', " ").eq_ignore_ascii_case(place) && !odd.iter().any(|o| name.starts_with(o))
    };
    known(place).or_else(|| TZ_VARIANTS.iter().find(fits).copied())
}

/// The place in the search, and its time zone.
fn place(search: &str) -> Option<(String, Tz)> {
    let lower = search.trim().trim_end_matches(['?', ' ']).to_lowercase();
    let text = lower.strip_suffix(" right now").or_else(|| lower.strip_suffix(" now")).unwrap_or(&lower);
    let starts = [
        "time in ",
        "current time in ",
        "local time in ",
        "time now in ",
        "what time is it in ",
        "what is the time in ",
        "what's the time in ",
    ];
    if let Some(place) = starts.iter().find_map(|s| text.strip_prefix(s)) {
        return Some((place.trim().to_string(), zone(place.trim())?));
    }
    // `india time`. Only for names in the list: `mountain time` is not about a place.
    let place = text.strip_suffix(" time")?;
    Some((place.to_string(), known(place)?))
}

/// `united kingdom` as `United Kingdom`, `uk` as `UK`.
fn title(place: &str) -> String {
    if place.len() <= 3 && !matches!(place, "goa") || place == "washington dc" {
        return place.to_uppercase().replace("WASHINGTON", "Washington");
    }
    let word = |w: &str| w.chars().take(1).flat_map(char::to_uppercase).chain(w.chars().skip(1)).collect::<String>();
    place.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

/// The question and its answer. `now` is in seconds since 1970.
pub fn time(search: &str, now: i64) -> Option<(String, String)> {
    let (place, zone) = place(search)?;
    let there = DateTime::<Utc>::from_timestamp(now, 0)?.with_timezone(&zone);
    let minutes = there.offset().fix().local_minus_utc() / 60;
    let (sign, minutes) = (if minutes < 0 { '−' } else { '+' }, minutes.abs());
    let half = if minutes % 60 == 0 { String::new() } else { format!(":{:02}", minutes % 60) };
    let question = format!("Time in {} (UTC{sign}{}{half})", title(&place), minutes / 60);
    Some((question, there.format("%-I:%M %P, %A, %-d %B").to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places() {
        // 30 December 2026, 13:35 UTC, and half a year later.
        let (winter, summer) = (1_798_637_700, 1_798_637_700 + 180 * 86_400);
        let t = |s: &str, now| time(s, now).unwrap_or_default();
        let is = |q: &str, a: &str| (q.to_string(), a.to_string());
        assert_eq!(t("time in India", winter), is("Time in India (UTC+5:30)", "7:05 pm, Wednesday, 30 December"));
        assert_eq!(t("london time", winter).1, "");
        assert_eq!(t("time in london", winter).0, "Time in London (UTC+0)");
        assert_eq!(t("What time is it in London?", summer).0, "Time in London (UTC+1)");
        assert_eq!(t("current time in new york now", winter).1, "8:35 am, Wednesday, 30 December");
        assert_eq!(t("uk time", winter).0, "Time in UK (UTC+0)");
        assert_eq!(t("time in tokyo", winter + 7200).1, "12:35 am, Thursday, 31 December");
    }

    #[test]
    fn other_searches() {
        for s in
            ["time in", "christmas time", "time in christmas", "new york times", "mountain time", "first time in goal"]
        {
            assert_eq!(time(s, 0), None, "{s}");
        }
    }

    #[test]
    fn every_zone_exists() {
        for (zone, names) in PLACES {
            assert!(zone.parse::<Tz>().is_ok() && !names.is_empty(), "{zone}");
        }
    }
}
