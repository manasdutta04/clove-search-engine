//! Finds pages with nearly the same text.

use std::hash::{DefaultHasher, Hash, Hasher};

/// A SimHash of the text: similar texts have hashes that differ in few bits. Zero for texts that
/// are too short to compare.
pub fn print(words: &[String]) -> u64 {
    if words.len() < 30 {
        return 0;
    }
    let mut votes = [0i32; 64];
    for three in words.windows(3).take(5000) {
        let mut h = DefaultHasher::new();
        three.hash(&mut h);
        let h = h.finish();
        for (bit, vote) in votes.iter_mut().enumerate() {
            *vote += if h >> bit & 1 == 1 { 1 } else { -1 };
        }
    }
    votes.iter().enumerate().fold(0, |out, (bit, v)| out | u64::from(*v > 0) << bit)
}

pub fn are_twins(a: u64, b: u64) -> bool {
    a != 0 && b != 0 && (a ^ b).count_ones() <= 3
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(from: u32, to: u32) -> Vec<String> {
        (from..to).map(|n| format!("w{}", n * 7919 % 1000)).collect()
    }

    #[test]
    fn near_copies_are_twins() {
        let a = text(0, 600);
        let mut b = a.clone();
        b.push("updated".into());
        assert!(are_twins(print(&a), print(&b)));
        assert!(!are_twins(print(&a), print(&text(300, 900))));
        assert_eq!(print(&text(0, 10)), 0);
        assert!(!are_twins(0, 0));
    }
}
