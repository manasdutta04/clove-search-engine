//! The settings of a visitor. They live in the address and nowhere else.

use clove_core::shortcut::encode;
use serde::Deserialize;

/// Languages that can be put first.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("ar", "العربية"),
    ("bn", "বাংলা"),
    ("cs", "Čeština"),
    ("da", "Dansk"),
    ("de", "Deutsch"),
    ("el", "Ελληνικά"),
    ("en", "English"),
    ("es", "Español"),
    ("fi", "Suomi"),
    ("fr", "Français"),
    ("he", "עברית"),
    ("hi", "हिन्दी"),
    ("hu", "Magyar"),
    ("id", "Bahasa Indonesia"),
    ("it", "Italiano"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("nl", "Nederlands"),
    ("no", "Norsk"),
    ("pl", "Polski"),
    ("pt", "Português"),
    ("ro", "Română"),
    ("ru", "Русский"),
    ("sv", "Svenska"),
    ("ta", "தமிழ்"),
    ("th", "ไทย"),
    ("tr", "Türkçe"),
    ("uk", "Українська"),
    ("vi", "Tiếng Việt"),
    ("zh", "中文"),
];

/// Everything that can be in the address or in a form. Unknown values are ignored, never an error.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Asked {
    pub q: String,
    p: String,
    lang: String,
    safe: String,
    time: String,
    theme: String,
    hide: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Time {
    #[default]
    Any,
    Week,
    Month,
    Year,
}

impl Time {
    pub const ALL: [(Time, &str, &str); 4] = [
        (Time::Any, "", "Any time"),
        (Time::Week, "week", "Past week"),
        (Time::Month, "month", "Past month"),
        (Time::Year, "year", "Past year"),
    ];

    pub fn days(self) -> Option<i64> {
        match self {
            Time::Any => None,
            Time::Week => Some(7),
            Time::Month => Some(31),
            Time::Year => Some(366),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub lang: Option<&'static str>,
    pub unsafe_search: bool,
    /// `light` or `dark`, or what the system uses.
    pub theme: Option<&'static str>,
    /// Send searches in the body of the request, so that they are not in the address.
    pub hide: bool,
    pub time: Time,
}

impl Asked {
    /// The page of the results, where the first is 0.
    pub fn page(&self) -> usize {
        self.p.parse::<usize>().unwrap_or(1).clamp(1, 30) - 1
    }

    pub fn settings(&self) -> Settings {
        Settings {
            lang: LANGUAGES.iter().map(|(code, _)| *code).find(|c| *c == self.lang),
            unsafe_search: self.safe == "off",
            theme: ["light", "dark"].into_iter().find(|t| *t == self.theme),
            hide: self.hide == "on",
            time: Time::ALL.iter().find(|(_, name, _)| *name == self.time).map_or(Time::Any, |t| t.0),
        }
    }
}

impl Settings {
    /// What differs from the usual, as names and values.
    pub fn pairs(&self) -> Vec<(&'static str, &'static str)> {
        let mut out = Vec::new();
        out.extend(self.lang.map(|l| ("lang", l)));
        out.extend(self.unsafe_search.then_some(("safe", "off")));
        out.extend(self.theme.map(|t| ("theme", t)));
        out.extend(self.hide.then_some(("hide", "on")));
        out.extend(
            Time::ALL
                .iter()
                .filter(|(t, name, _)| *t == self.time && !name.is_empty())
                .map(|(_, name, _)| ("time", *name)),
        );
        out
    }

    /// An address on this site that keeps the settings.
    pub fn link(&self, path: &str, more: &[(&str, &str)]) -> String {
        let all: Vec<String> =
            more.iter().copied().chain(self.pairs()).map(|(name, value)| format!("{name}={}", encode(value))).collect();
        if all.is_empty() { path.to_string() } else { format!("{path}?{}", all.join("&")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_link() {
        let asked = Asked {
            q: "a&b".into(),
            lang: "de".into(),
            safe: "off".into(),
            theme: "dark".into(),
            hide: "on".into(),
            time: "year".into(),
            p: "3".into(),
        };
        let s = asked.settings();
        assert_eq!(
            s.link("/search", &[("q", &asked.q)]),
            "/search?q=a%26b&lang=de&safe=off&theme=dark&hide=on&time=year"
        );
        assert_eq!(asked.page(), 2);
        assert_eq!(Settings::default().link("/", &[]), "/");
    }

    #[test]
    fn nonsense_is_ignored() {
        let asked = Asked {
            lang: "\"><script>".into(),
            theme: "x".into(),
            time: "x".into(),
            p: "-4".into(),
            ..Asked::default()
        };
        assert_eq!(asked.settings(), Settings::default());
        assert_eq!(asked.page(), 0);
        assert_eq!(Asked { p: "0".into(), ..Asked::default() }.page(), 0);
        assert_eq!(Asked { p: "99999".into(), ..Asked::default() }.page(), 29);
    }
}
