//! What a search asks for, beyond its bare words: other forms of a word, the country that is meant,
//! and whether it wants instructions or a public service. Only plain rules, which anybody can read.

use crate::tokens;
use std::collections::HashSet;

/// Words that belong together but do not look alike enough for the rules below.
const PAIRS: &[(&str, &str)] = &[
    ("application", "apply"),
    ("registration", "register"),
    ("cancellation", "cancel"),
    ("installation", "install"),
    ("payment", "pay"),
    ("complaint", "complain"),
    ("licence", "license"),
    ("tyre", "tire"),
    ("colour", "color"),
    ("aluminium", "aluminum"),
    ("mould", "mold"),
    ("cv", "resume"),
    ("aadhaar", "aadhar"),
    ("pf", "epf"),
];

/// They look like forms of verbs, but are words of their own.
const WHOLE: &[&str] = &[
    "evening",
    "morning",
    "wedding",
    "during",
    "nothing",
    "anything",
    "something",
    "everything",
    "ceiling",
    "hundred",
    "sterling",
    "pudding",
    "red",
    "bed",
    "shed",
    "seed",
    "speed",
    "need",
    "feed",
    "breed",
];

fn has_vowel(word: &str) -> bool {
    word.contains(['a', 'e', 'i', 'o', 'u', 'y'])
}

/// `stopp` for `stop`.
fn doubled(word: &str) -> Option<String> {
    let b = word.as_bytes();
    let vowel = |c: u8| b"aeiou".contains(&c);
    let n = b.len();
    let short = (3..=5).contains(&n) && !vowel(b[n - 1]) && vowel(b[n - 2]) && !vowel(b[n - 3]);
    (short && !b"wxy".contains(&b[n - 1])).then(|| format!("{word}{}", b[n - 1] as char))
}

/// Other forms that mean nearly the same: `grow` and `growing`, `renew` and `renewal`. Many of them
/// are no words at all, but then no page has them either.
pub fn forms(word: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (a, b) in PAIRS {
        if word == *a {
            out.push(b.to_string());
        } else if word == *b {
            out.push(a.to_string());
        }
    }
    if word.len() < 3 || !word.bytes().all(|b| b.is_ascii_lowercase()) || WHOLE.contains(&word) {
        return out;
    }
    let ending = ["ing", "ed", "al"].iter().find_map(|e| {
        let stem = word.strip_suffix(e)?;
        // `renewal` and `removal`, but not `hospital` or `personal`.
        let real = stem.len() >= 3 && has_vowel(stem) && (*e != "al" || stem.ends_with(['w', 'v']));
        real.then_some(stem)
    });
    let mut stems = vec![word.to_string()];
    if let Some(stem) = ending {
        stems = vec![stem.to_string(), format!("{stem}e")];
        let b = stem.as_bytes();
        if b.len() > 3 && b[b.len() - 1] == b[b.len() - 2] {
            stems.push(stem[..stem.len() - 1].to_string());
        }
        out.extend(stems.iter().cloned());
    }
    for stem in stems {
        let bare = stem.strip_suffix('e').unwrap_or(&stem).to_string();
        let bare = doubled(&stem).unwrap_or(bare);
        out.push(format!("{bare}ing"));
        out.push(format!("{bare}ed"));
        if stem.ends_with(['w', 'v']) || stem.ends_with("ve") {
            out.push(format!("{bare}al"));
        }
    }
    let mut seen = HashSet::from([word.to_string()]);
    out.retain(|f| seen.insert(f.clone()));
    out
}

/// Ends of addresses in a country. A page there need not say which country it is about.
pub fn country(word: &str) -> &'static [&'static str] {
    match word {
        "india" | "indian" => &["gov.in", "nic.in", "co.in", "org.in", "ac.in", "indiatimes.com"],
        "uk" | "britain" | "british" | "england" => &["gov.uk", "co.uk", "org.uk", "ac.uk", "nhs.uk"],
        "usa" | "us" | "america" | "american" => {
            &["usa.gov", "irs.gov", "state.gov", "ssa.gov", "dol.gov", "dhs.gov", "uscis.gov", "consumerfinance.gov"]
        }
        "australia" | "australian" => &["gov.au", "com.au", "org.au", "edu.au"],
        "zealand" => &["govt.nz", "co.nz", "org.nz", "ac.nz"],
        "ireland" | "irish" => &["gov.ie", "citizensinformation.ie", "revenue.ie", "hse.ie"],
        "canada" | "canadian" => &["canada.ca", "gc.ca"],
        "singapore" => &["gov.sg", "com.sg", "edu.sg"],
        _ => &[],
    }
}

/// The sites of the public offices that issue the document in the search. Many pages explain such a
/// document, but only these can give it. Only offices belong here, and only for what they issue.
pub fn offices(words: &[String]) -> Vec<&'static str> {
    let any = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
    let india = any(&["india", "indian"]);
    // The same word can mean the document of another country.
    if !india && words.iter().any(|w| !country(w).is_empty()) {
        return Vec::new();
    }
    let aadhaar = any(&["aadhaar", "aadhar", "uidai"]);
    let mut out = Vec::new();
    // Not for pots, or for Peter Pan.
    if any(&["pan"]) && (aadhaar || india || any(&["card", "number", "nsdl", "instant"])) {
        out.extend(["incometax.gov.in", "utiitsl.com", "proteantech.in"]);
    } else if aadhaar {
        out.push("uidai.gov.in");
    }
    if any(&["voter"]) && (india || any(&["card", "epic"])) {
        out.push("eci.gov.in");
    }
    // Not for ZANU PF, or for any other PF that further words name.
    let own = |w: &String| ["pf", "withdrawal", "balance", "account", "passbook", "number"].contains(&w.as_str());
    let only_pf = any(&["pf"])
        && (any(&["withdrawal", "balance", "claim", "account", "passbook"])
            || words.iter().all(|w| own(w) || is_action(w) || tokens::is_common(w) || !country(w).is_empty()));
    if any(&["epf", "epfo", "uan"]) || only_pf {
        // The office moved to the first. Its services for members are still on the second.
        out.extend(["epfo.gov.in", "epfindia.gov.in"]);
    }
    out
}

/// `who is ann clove`, `what is a clove` and `tell me about cloves` ask for what the last words name. Also says
/// whether that is a person. Takes the words as they were typed: `who's` and `Taras` are not plurals.
pub fn asked_about(typed: &[String]) -> Option<(&[String], bool)> {
    const STARTS: &[(&[&str], bool)] = &[
        (&["who", "is"], true),
        (&["who", "was"], true),
        (&["whos"], true),
        (&["who", "are"], false),
        (&["what", "is"], false),
        (&["what", "are"], false),
        (&["what", "was"], false),
        (&["whats"], false),
        (&["tell", "me", "about"], false),
        (&["about"], false),
    ];
    let words: Vec<String> =
        typed.iter().map(|w| tokens::plain(w).replace(|c: char| !c.is_alphanumeric(), "")).collect();
    let starts = |s: &[&str]| s.len() < words.len() && words.iter().zip(s).all(|(a, b)| a == b);
    let (start, person) = STARTS.iter().find(|(s, _)| starts(s))?;
    let mut from = start.len();
    if from + 1 < words.len() && matches!(words[from].as_str(), "a" | "an" | "the") {
        from += 1;
    }
    (words.len() - from <= 5 && !tokens::is_common(&words[from])).then_some((&typed[from..], *person))
}

/// Services whose official address only leads to a form for logging in, or shows an error, and the page to
/// show for them instead. The name is written as in `tokens::name`.
pub fn service_page(name: &str) -> Option<&'static str> {
    Some(match name {
        "gmail" | "googlemail" => "https://workspace.google.com/gmail/",
        "googledrive" => "https://workspace.google.com/products/drive/",
        "sbi" | "statebankofindia" => "https://onlinesbi.sbi.bank.in/",
        _ => return None,
    })
}

/// The name of a site in `irctc login` or `sbi net banking`. The words after it only say what somebody
/// wants to do there, and the front page of the site need not have them.
pub fn site_to_visit(words: &[String]) -> Option<&[String]> {
    const VISITS: &[&[&str]] = &[
        &["login"],
        &["log", "in"],
        &["signin"],
        &["sign", "in"],
        &["netbanking"],
        &["net", "banking"],
        &["internet", "banking"],
        &["official", "site"],
        &["official", "website"],
        &["website"],
    ];
    let mut name = words;
    while let Some(end) =
        VISITS.iter().find(|v| name.len() > v.len() && name.iter().rev().zip(v.iter().rev()).all(|(a, b)| a == b))
    {
        name = &name[..name.len() - end.len()];
    }
    let real = name.len() < words.len() && name.last().is_some_and(|w| !tokens::is_common(w));
    real.then_some(name)
}

/// `how to boil eggs`, `how do I boil eggs`.
pub fn wants_instructions(words: &[String]) -> bool {
    let word = |n: usize| words.get(n).map_or("", String::as_str);
    word(0) == "how" && matches!(word(1), "to" | "do" | "can" | "should") && words.len() > 2
}

/// `How to Boil Eggs`, also after a few other words: `Boiled Eggs: How to Make Them`.
pub fn gives_instructions(title: &[String]) -> bool {
    title.windows(2).any(|w| w[0] == "how" && matches!(w[1].as_str(), "to" | "do"))
}

/// Things that people get from a public office.
pub fn wants_service(words: &[String]) -> bool {
    const SERVICE: &[&str] = &[
        "apply",
        "application",
        "renew",
        "renewal",
        "register",
        "registration",
        "passport",
        "visa",
        "licence",
        "license",
        "pension",
        "tax",
        "benefit",
        "certificate",
        "allowance",
        "itr",
        "aadhaar",
        "voter",
        "citizenship",
        "permit",
    ];
    words.iter().any(|w| SERVICE.contains(&w.as_str()))
}

/// What people want to do with a document, not which one it is.
pub fn is_action(word: &str) -> bool {
    const ACTIONS: &[&str] = &[
        "apply",
        "application",
        "renew",
        "renewal",
        "register",
        "registration",
        "download",
        "online",
        "new",
        "get",
        "check",
        "status",
        "track",
        "tracking",
        "file",
        "filing",
        "form",
        "fee",
        "replace",
        "lost",
        "claim",
        "pay",
        "payment",
        "update",
        "change",
        "login",
        "official",
    ];
    ACTIONS.contains(&word)
}

/// The site of a government.
pub fn is_government(host: &str) -> bool {
    const PARTS: &[&str] = &["gov", "gouv", "gob", "govt", "nic", "gc"];
    let mut last = host.rsplit('.');
    let (end, second) = (last.next().unwrap_or(""), last.next().unwrap_or(""));
    end == "gov" || (end.len() == 2 && PARTS.contains(&second)) || host.ends_with("canada.ca")
}

/// Whether a page is about none of the countries in the search, going by its site, title and address.
pub fn is_elsewhere(words: &[String], host: &str, short_places: &HashSet<String>) -> bool {
    let wanted: Vec<_> = words.iter().map(|w| country(w)).filter(|places| !places.is_empty()).collect();
    let end = |place: &&str| host == *place || host.ends_with(&format!(".{place}"));
    let here = |places: &&[&str]| {
        // `indian` in a title is as good as `india`.
        places.iter().any(&end) || short_places.iter().any(|w| country(w) == *places)
    };
    !wanted.is_empty() && !wanted.iter().any(here)
}

/// Whether an office is one of another country than the search names. Its rules would mislead.
pub fn is_foreign(words: &[String], host: &str) -> bool {
    let places: Vec<&str> = words.iter().flat_map(|w| country(w)).copied().collect();
    let within = |place: &&str| host == *place || host.ends_with(&format!(".{place}"));
    if places.is_empty() || !is_government(host) || places.iter().any(within) {
        return false;
    }
    // Every site under .gov is one of the United States, and there are too many to name them.
    !(host.ends_with(".gov") && places.contains(&"usa.gov"))
}

/// How much of the search a text has, from 0 to 1. Rare words count more than usual ones.
pub fn share(words: &[(String, Vec<String>, f32)], text: &HashSet<String>) -> f32 {
    let all: f32 = words.iter().map(|w| w.2).sum();
    let has = |w: &&(String, Vec<String>, f32)| text.contains(&w.0) || w.1.iter().any(|f| text.contains(f));
    let there: f32 = words.iter().filter(has).map(|w| w.2).sum();
    if all > 0.0 { there / all } else { 0.0 }
}

/// The words of an address, so that `/how-boil-eggs` counts like a title.
pub fn address_words(path: &str) -> impl Iterator<Item = String> + '_ {
    path.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(tokens::normal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_of_words() {
        for (a, b) in [
            ("grow", "growing"),
            ("growing", "grow"),
            ("renew", "renewal"),
            ("renewal", "renew"),
            ("remove", "removal"),
            ("removing", "remove"),
            ("stop", "stopped"),
            ("stopping", "stop"),
            ("bake", "baking"),
            ("fill", "filling"),
            ("filling", "fill"),
            ("application", "apply"),
            ("tyre", "tire"),
        ] {
            assert!(forms(a).iter().any(|f| f == b), "{a} {b}: {:?}", forms(a));
        }
        for whole in ["evening", "hospital", "personal", "c++", "speed", "string"] {
            let stems = ["even", "hospit", "person", "c", "spe", "str"];
            assert!(!forms(whole).iter().any(|f| stems.contains(&f.as_str())), "{whole}");
        }
    }

    #[test]
    fn offices_of_other_countries() {
        let words = tokens::words("passport renewal india");
        assert!(is_foreign(&words, "www.gov.uk") && is_foreign(&words, "travel.state.gov"));
        assert!(!is_foreign(&words, "www.passportindia.gov.in") && !is_foreign(&words, "indianexpress.com"));
        assert!(!is_foreign(&tokens::words("renew us passport"), "www.fentresscountytn.gov"));
        assert!(!is_foreign(&tokens::words("passport renewal"), "www.gov.uk"));
        let title = |t: &str| tokens::words(t).into_iter().collect();
        assert!(is_elsewhere(&words, "en.wikipedia.org", &title("Chinese passport")));
        assert!(!is_elsewhere(&words, "en.wikipedia.org", &title("Indian passport")));
        assert!(!is_elsewhere(&words, "www.passportindia.gov.in", &title("Home")));
    }

    #[test]
    fn offices_of_documents() {
        let first = |s: &str| offices(&tokens::words(s)).first().copied();
        assert_eq!(first("aadhar card download"), Some("uidai.gov.in"));
        assert_eq!(first("link PAN with Aadhaar"), Some("incometax.gov.in"));
        assert_eq!(first("voter id card"), Some("eci.gov.in"));
        for search in ["pf balance", "pf", "pf login", "pf india", "how to claim pf"] {
            assert_eq!(first(search), Some("epfo.gov.in"), "{search}");
        }
        for other in [
            "frying pan",
            "peter pan",
            "voter id",
            "us voter card",
            "uk voter card",
            "zanu pf",
            "100 pf capacitor",
            "id card",
        ] {
            assert_eq!(first(other), None, "{other}");
        }
    }

    #[test]
    fn questions_about_a_name() {
        let about = |s: &str| {
            let typed: Vec<String> = s.split(' ').map(String::from).collect();
            asked_about(&typed).map(|(w, person)| (w.join(" "), person))
        };
        assert_eq!(about("Who is Ann Clove?"), Some(("Ann Clove?".into(), true)));
        assert_eq!(about("who's ann"), Some(("ann".into(), true)));
        assert_eq!(about("what is a clove"), Some(("clove".into(), false)));
        assert_eq!(about("tell me about ann"), Some(("ann".into(), false)));
        for other in ["who is", "ann clove", "what is", "who is who", "the who", "what is in a clove"] {
            assert_eq!(about(other), None, "{other}");
        }
    }

    #[test]
    fn sites_to_visit() {
        let name = |s: &str| site_to_visit(&tokens::words(s)).map(|w| w.join(" "));
        assert_eq!(name("irctc login").as_deref(), Some("irctc"));
        assert_eq!(name("Axis Bank net banking login").as_deref(), Some("axis bank"));
        assert_eq!(name("gmail sign in").as_deref(), Some("gmail"));
        for other in ["login", "net banking", "irctc", "how to login", "banking", "sign in the sky"] {
            assert_eq!(name(other), None, "{other}");
        }
    }

    #[test]
    fn what_is_wanted() {
        let words = |s: &str| tokens::words(s);
        assert!(wants_instructions(&words("how to boil eggs")) && !wants_instructions(&words("how to")));
        assert!(gives_instructions(&words("Boiled Eggs: How to Make Them")));
        assert!(is_action("renewal") && !is_action("passport"));
        assert!(wants_service(&words("passport renewal india")) && !wants_service(&words("india")));
        for host in ["www.gov.uk", "uidai.gov.in", "samastipur.nic.in", "www.irs.gov", "impots.gouv.fr"] {
            assert!(is_government(host), "{host}");
        }
        for host in ["gov.example.com", "nic.com", "mygov.org"] {
            assert!(!is_government(host), "{host}");
        }
    }
}
