//! Picks the part of a page that best shows why it was found.

use crate::tokens;
use std::collections::HashSet;

/// Text in pieces. The words that were searched for are marked.
pub type Marked = Vec<(String, bool)>;

const LENGTH: usize = 240;

/// `wanted` are normal words, as [`tokens::words`] makes them.
pub fn snippet(body: &str, description: &str, wanted: &HashSet<String>) -> Marked {
    let in_description = distinct(description, wanted);
    let (window, found) = best_window(body, wanted);
    // The description was written to be read, so it wins when it says as much.
    let text = if description.len() >= 50 && in_description >= found { shorten(description, LENGTH) } else { window };
    mark(&text, wanted)
}

fn distinct(text: &str, wanted: &HashSet<String>) -> usize {
    tokens::words(text).into_iter().filter(|w| wanted.contains(w)).collect::<HashSet<_>>().len()
}

fn best_window(body: &str, wanted: &HashSet<String>) -> (String, usize) {
    let words = tokens::split(body);
    let hits: Vec<usize> = (0..words.len()).filter(|i| wanted.contains(&words[*i].text)).collect();
    let mut best = (0, 0usize, 0usize);
    for (n, first) in hits.iter().enumerate() {
        let from = words[*first].offset_from;
        let inside: Vec<usize> =
            hits[n..].iter().copied().take_while(|i| words[*i].offset_to <= from + LENGTH * 3 / 4).collect();
        let different = inside.iter().map(|i| words[*i].text.as_str()).collect::<HashSet<_>>().len();
        // Many different words first, then many in total, then the earliest.
        let score = (different, inside.len().min(6));
        if score > (best.0, best.1) {
            best = (score.0, score.1, from);
        }
    }
    let (found, _, at) = best;
    if found == 0 {
        // Skip short lines at the top, which are often leftovers of a menu.
        let start = body.lines().find(|l| l.len() > 80).map_or(0, |l| l.as_ptr() as usize - body.as_ptr() as usize);
        return (shorten(&body[start..], LENGTH), 0);
    }
    // Begin at the start of the sentence if it is near, or else a little before the word.
    let mut near = at.saturating_sub(90);
    while !body.is_char_boundary(near) {
        near += 1;
    }
    let before = &body[near..at];
    let start = match before.rfind(['\n', '.', '!', '?']) {
        Some(end)
            if !before[end + 1..].is_empty() && before[end + 1..].starts_with(char::is_whitespace)
                || before[end..].starts_with('\n') =>
        {
            near + end + 1
        }
        _ if near == 0 => 0,
        _ => near + before.find(' ').map_or(before.len(), |s| s + 1),
    };
    let clean_start = start == 0 || body[..start].ends_with(['\n', '.', '!', '?']);
    let text = shorten(body[start..].trim_start(), LENGTH);
    (if clean_start { text } else { format!("… {text}") }, found)
}

/// Cuts at the end of a word and puts everything on one line.
pub fn shorten(text: &str, most: usize) -> String {
    let mut out = String::new();
    for word in text.split_whitespace() {
        if out.len() + word.len() + 1 > most {
            out.truncate(out.trim_end_matches([',', ';', ':', '.']).len());
            out.push_str(" …");
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

pub fn mark(text: &str, wanted: &HashSet<String>) -> Marked {
    let mut out: Marked = Vec::new();
    let mut at = 0;
    let mut add = |piece: &str, on: bool| match out.last_mut() {
        _ if piece.is_empty() => {}
        Some((last, was)) if *was == on => last.push_str(piece),
        _ => out.push((piece.to_string(), on)),
    };
    for word in tokens::split(text) {
        if word.offset_from < at || !wanted.contains(&word.text) {
            continue;
        }
        add(&text[at..word.offset_from], false);
        add(&text[word.offset_from..word.offset_to], true);
        at = word.offset_to;
    }
    add(&text[at..], false);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(s: &str) -> HashSet<String> {
        tokens::words(s).into_iter().collect()
    }

    fn plain(m: &Marked) -> String {
        m.iter().map(|(t, on)| if *on { format!("[{t}]") } else { t.clone() }).collect()
    }

    #[test]
    fn shows_the_place_with_most_words() {
        let body = format!(
            "Menu\n{} Clove is a word. {} The clove tree has fragrant flowers. It grows slowly.",
            "filler text. ".repeat(40),
            "more filler. ".repeat(40)
        );
        let s = plain(&snippet(&body, "", &wanted("clove tree flower")));
        assert!(s.starts_with("The [clove] [tree] has fragrant [flowers]. It grows"), "{s}");
    }

    #[test]
    fn a_good_description_wins() {
        let d = "Everything about the clove tree, its flowers and its long history in trade.";
        assert!(plain(&snippet("clove", d, &wanted("clove tree"))).starts_with("Everything about the [clove] [tree]"));
    }

    #[test]
    fn odd_texts_do_not_crash() {
        for body in
            ["", "é", "日本語のテキスト 東京", "a.", "….…", &"é".repeat(500), &format!("{} clove", "ü".repeat(100))]
        {
            snippet(body, "", &wanted("clove 東京"));
            snippet(body, body, &wanted("é"));
        }
        assert!(plain(&snippet(&"word ".repeat(200), "", &wanted("none"))).len() < 260);
    }
}
