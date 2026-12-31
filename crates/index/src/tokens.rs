//! Splits text into the words that are indexed. Searches go through the same code, so that both
//! sides always agree.

use tantivy::tokenizer::{Token, TokenStream, Tokenizer};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Words that say little on their own. A search does not need them to match.
const COMMON: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "by", "can", "do", "does", "for", "from", "has", "have", "how", "i",
    "in", "is", "it", "its", "make", "my", "of", "on", "or", "should", "that", "the", "this", "to", "was", "were",
    "what", "when", "where", "which", "who", "why", "will", "with", "you", "your", "der", "die", "das", "und", "ist",
    "le", "la", "les", "et", "el", "los", "de", "que",
];

pub fn is_common(word: &str) -> bool {
    COMMON.contains(&word)
}

/// Chinese, Japanese and Thai are written without spaces between words.
fn is_unspaced(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{0e00}'..='\u{0e7f}')
}

/// Lower case, without accents, and in the singular: `Cafés` becomes `cafe`.
pub fn normal(word: &str) -> String {
    let mut out = plain(word);
    singular(&mut out);
    out
}

pub(crate) fn plain(word: &str) -> String {
    let out: String = word.nfkd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).collect();
    out.replace('ß', "ss").replace('ø', "o").replace('æ', "ae").replace('ł', "l")
}

/// Harman's S-stemmer. It is weak on purpose: a stronger one would make "universe" and
/// "university" the same word.
fn singular(word: &mut String) {
    const KEEP: &[&str] =
        &["news", "always", "perhaps", "series", "species", "windows", "kubernetes", "paris", "texas", "james"];
    if word.len() < 4 || !word.is_ascii() || !word.ends_with('s') || KEEP.contains(&word.as_str()) {
        return;
    }
    if word.ends_with("ies") && word.len() > 4 && !word.ends_with("eies") && !word.ends_with("aies") {
        word.truncate(word.len() - 3);
        word.push('y');
    } else if ["sses", "shes", "ches", "xes", "zes"].iter().any(|e| word.ends_with(e)) {
        word.truncate(word.len() - 2);
    } else if !["us", "ss", "is", "os", "js"].iter().any(|e| word.ends_with(e)) {
        word.pop();
    }
}

/// All words of a text, with their places in it.
pub fn split(text: &str) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut push = |from: usize, to: usize, word: String| {
        if !word.is_empty() && word.len() <= 60 {
            let position = out.len();
            out.push(Token { offset_from: from, offset_to: to, position, text: word, position_length: 1 });
        }
    };
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        if is_unspaced(c) {
            // Pairs of characters find words well enough without a dictionary.
            let end = start + c.len_utf8();
            match chars.peek() {
                Some((_, next)) if is_unspaced(*next) => {
                    push(start, end + next.len_utf8(), [c, *next].iter().collect())
                }
                _ if text[..start].chars().next_back().is_some_and(is_unspaced) => {}
                _ => push(start, end, c.to_string()),
            }
            continue;
        }
        if !c.is_alphanumeric() {
            continue;
        }
        let mut end = start + c.len_utf8();
        while let Some((at, c)) = chars.peek().copied() {
            let inside = (c.is_alphanumeric() && !is_unspaced(c)) || is_combining_mark(c);
            // An apostrophe between letters: don't, Alzheimer's
            let apostrophe = matches!(c, '\'' | '’') && text[at + c.len_utf8()..].starts_with(char::is_alphabetic);
            if !inside && !apostrophe {
                break;
            }
            end = at + c.len_utf8();
            chars.next();
        }
        let mut word = &text[start..end];
        // C++, C# and F# are names of their own.
        for tail in ["++", "#"] {
            if word.chars().count() <= 2
                && text[end..].starts_with(tail)
                && !text[end + tail.len()..].starts_with(char::is_alphanumeric)
            {
                end += tail.len();
                word = &text[start..end];
                break;
            }
        }
        let word = word.strip_suffix("'s").or(word.strip_suffix("’s")).unwrap_or(word);
        push(start, end, normal(&word.replace(['\'', '’'], "")));
    }
    out
}

/// A name as one word. Only its end may be put in the singular: `Atlas Obscura` has to be the same
/// as the `atlasobscura` of an address, where nobody can see that `atlas` is a word.
pub fn name(text: &str) -> String {
    let words = split(text).into_iter().map(|t| plain(&text[t.offset_from..t.offset_to]).replace(['\'', '’'], ""));
    let mut out: String = words.collect();
    singular(&mut out);
    out
}

/// Only the words.
pub fn words(text: &str) -> Vec<String> {
    split(text).into_iter().map(|t| t.text).collect()
}

#[derive(Clone, Default)]
pub struct Words;

pub struct Stream {
    tokens: std::vec::IntoIter<Token>,
    now: Token,
}

impl Tokenizer for Words {
    type TokenStream<'a> = Stream;
    fn token_stream<'a>(&'a mut self, text: &'a str) -> Stream {
        Stream { tokens: split(text).into_iter(), now: Token::default() }
    }
}

impl TokenStream for Stream {
    fn advance(&mut self) -> bool {
        match self.tokens.next() {
            Some(t) => {
                self.now = t;
                true
            }
            None => false,
        }
    }
    fn token(&self) -> &Token {
        &self.now
    }
    fn token_mut(&mut self) -> &mut Token {
        &mut self.now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_the_same_with_and_without_spaces() {
        for (spaced, joined) in [
            ("Atlas Obscura", "atlasobscura"),
            ("Simply Recipes", "simplyrecipes"),
            ("McDonald's", "mcdonalds"),
            ("Pokémon", "pokemon"),
        ] {
            assert_eq!(name(spaced), name(joined));
        }
        assert_ne!(name("C++"), name("C"));
    }

    #[test]
    fn words_of_a_text() {
        assert_eq!(words("The Cafés of Zürich, 2024!"), ["the", "cafe", "of", "zurich", "2024"]);
        assert_eq!(words("C++ and C# or f# a+b"), ["c++", "and", "c#", "or", "f#", "a", "b"]);
        assert_eq!(words("don't Alzheimer's rock'n'roll"), ["dont", "alzheimer", "rocknroll"]);
        assert_eq!(words("cafe\u{301}"), ["cafe"]);
    }

    #[test]
    fn plurals() {
        for (many, one) in
            [("trees", "tree"), ("berries", "berry"), ("boxes", "box"), ("churches", "church"), ("recipes", "recipe")]
        {
            assert_eq!(normal(many), one);
        }
        for same in ["news", "glass", "virus", "analysis", "css", "nodejs", "gas", "macos"] {
            assert_eq!(normal(same), same);
        }
    }

    #[test]
    fn text_without_spaces() {
        assert_eq!(words("東京都 x"), ["東京", "京都", "x"]);
        assert_eq!(words("水"), ["水"]);
    }

    #[test]
    fn places_match_the_text() {
        let text = "Ein süßer Käse’s test";
        for t in split(text) {
            assert!(text.get(t.offset_from..t.offset_to).is_some());
        }
    }
}
