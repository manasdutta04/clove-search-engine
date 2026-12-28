//! Suggests another spelling, from the words on the pages in the index.

use std::collections::{HashMap, HashSet};

pub struct Speller {
    /// Words by their number of characters.
    by_length: HashMap<usize, Vec<(Vec<char>, u32)>>,
    counts: HashMap<String, u32>,
    /// Words of names that many know. They are right, however few pages have them.
    names: HashSet<String>,
}

impl Speller {
    /// `words` are words as people write them, with the number of pages they are on.
    pub fn new(words: impl IntoIterator<Item = (String, u32)>) -> Speller {
        let mut s = Speller { by_length: HashMap::new(), counts: HashMap::new(), names: HashSet::new() };
        for (word, count) in words {
            let chars: Vec<char> = word.chars().collect();
            s.by_length.entry(chars.len()).or_default().push((chars, count));
            s.counts.insert(word, count);
        }
        s
    }

    /// `names` are titles and link texts, with how well known they are.
    pub fn with_names<'a>(mut self, names: impl IntoIterator<Item = (&'a str, u32)>) -> Speller {
        /// An encyclopedia article has more than this, and an ordinary page less.
        const KNOWN: u32 = 10;
        for (name, _) in names.into_iter().filter(|(_, known)| *known >= KNOWN) {
            for word in name.split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() >= 4) {
                if !self.names.contains(word) {
                    self.names.insert(word.to_lowercase());
                }
            }
        }
        self
    }

    /// A better spelling of one word, if there is one that is much more usual.
    pub fn correct(&self, word: &str) -> Option<&str> {
        let word: Vec<char> = word.to_lowercase().chars().collect();
        if word.len() < 4 || word.iter().any(|c| !c.is_alphabetic()) {
            return None;
        }
        let written: String = word.iter().collect();
        if self.names.contains(&written) {
            return None;
        }
        let own = self.counts.get(&written).copied().unwrap_or(0);
        let most = if word.len() < 6 { 1 } else { 2 };
        let mut best: Option<(f32, &Vec<char>)> = None;
        for length in word.len() - most..=word.len() + most {
            for (candidate, count) in self.by_length.get(&length).into_iter().flatten() {
                // Two mistakes need far more evidence than one.
                if *count < 5 || *count < own.saturating_mul(30) {
                    continue;
                }
                let d = distance(&word, candidate, most);
                if d == 0 || d > most {
                    continue;
                }
                // People rarely get the first letter wrong.
                let first = if candidate[0] == word[0] { 1.0 } else { 0.1 };
                let score = (*count as f32).ln_1p() * first / (d * d * d) as f32;
                if best.is_none_or(|(b, _)| score > b) {
                    best = Some((score, candidate));
                }
            }
        }
        let best: String = best?.1.iter().collect();
        self.counts.get_key_value(&best).map(|(k, _)| k.as_str())
    }

    /// The whole search with better spelling, or `None` if nothing changes.
    pub fn correct_all(&self, search: &str) -> Option<String> {
        let mut changed = false;
        let words: Vec<String> = search
            .split_whitespace()
            .map(|w| match self.correct(w) {
                Some(better) => {
                    changed = true;
                    better.to_string()
                }
                None => w.to_string(),
            })
            .collect();
        changed.then(|| words.join(" "))
    }
}

/// How many letters must be added, left out, changed or swapped. Gives up above `most`.
fn distance(a: &[char], b: &[char], most: usize) -> usize {
    let mut before = vec![0; b.len() + 1];
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let change = usize::from(a[i - 1] != b[j - 1]);
            row[j] = (last[j] + 1).min(row[j - 1] + 1).min(last[j - 1] + change);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                row[j] = row[j].min(before[j - 2] + 1);
            }
        }
        if row.iter().all(|d| *d > most) {
            return most + 1;
        }
        before = std::mem::replace(&mut last, row);
    }
    last[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrects_mistakes_and_nothing_else() {
        let s = Speller::new(
            [
                ("python", 900),
                ("tutorial", 500),
                ("definitely", 80),
                ("recipe", 300),
                ("receipt", 40),
                ("rust", 400),
                ("trust", 390),
                ("pytorch", 60),
            ]
            .map(|(w, n)| (w.to_string(), n)),
        );
        assert_eq!(s.correct_all("pyhton tutorail").as_deref(), Some("python tutorial"));
        assert_eq!(s.correct("definately"), Some("definitely"));
        assert_eq!(s.correct("recipie"), Some("recipe"));
        for fine in ["python", "rust", "pytorch", "xyz", "c++", "receipt", "qwertyuiop"] {
            assert_eq!(s.correct(fine), None, "{fine}");
        }
    }

    #[test]
    fn names_are_right_even_if_they_are_rare() {
        let words = [("viral", 900), ("virat", 8), ("kohli", 9)].map(|(w, n)| (w.to_string(), n));
        let s = Speller::new(words.clone());
        assert_eq!(s.correct("virat"), Some("viral"));
        let s = Speller::new(words).with_names([("virat kohli", 12), ("kholi", 3)]);
        assert_eq!(s.correct_all("Virat Kohli"), None);
        assert_eq!(s.correct_all("virat kholi").as_deref(), Some("virat kohli"));
    }
}
