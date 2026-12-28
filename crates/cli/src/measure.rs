use anyhow::{Context, Result};
use clove_core::query::Query;
use clove_index::search::{Safe, Searcher, Wishes};
use std::{path::PathBuf, time::Instant};

#[derive(clap::Args)]
pub struct Args {
    /// File with one search on each line, then `=>` and the starts of good addresses
    #[arg(long, default_value = "quality/searches.txt")]
    list: PathBuf,
    #[arg(long, default_value = "data/index")]
    folder: PathBuf,
}

/// The place of the first good page, from 1, if it is among the first ten.
fn place(searcher: &Searcher, search: &str, good: &[&str]) -> Result<Option<usize>> {
    let found = searcher.search(&Query::parse(search), &Wishes { safe: Safe::On, ..Wishes::default() })?;
    Ok(found.hits.iter().position(|h| fits(&h.url, good)).map(|n| n + 1))
}

fn fits(url: &str, good: &[&str]) -> bool {
    let url = url.split_once("://").map_or(url, |u| u.1);
    let url = url.strip_prefix("www.").unwrap_or(url);
    good.iter().any(|g| match g.strip_suffix('$') {
        Some(whole) => url.trim_end_matches('/') == whole.trim_end_matches('/'),
        None => url.starts_with(g),
    })
}

/// Whether the crawl has any of the good pages. If not, the ranking cannot be blamed.
fn known(searcher: &Searcher, good: &[&str]) -> Result<bool> {
    for g in good {
        for before in ["https://", "https://www.", "http://", "http://www."] {
            let start = format!("{before}{}", g.trim_end_matches('$'));
            // The address of a front page ends with a slash, and only that page is meant.
            let start = if g.ends_with('$') && !g.contains('/') { format!("{start}/") } else { start };
            let whole = g.ends_with('$');
            if if whole { searcher.has_page(&start)? } else { searcher.has_address(&start)? } {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub fn run(args: Args) -> Result<()> {
    let searcher = Searcher::open(&args.folder)?;
    let text = std::fs::read_to_string(&args.list).with_context(|| format!("cannot read {}", args.list.display()))?;
    let (mut absent, mut count, mut first, mut top, mut sum) = (Vec::new(), 0, 0, 0, 0.0);
    let started = Instant::now();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (search, good) = line.split_once("=>").with_context(|| format!("no => in: {line}"))?;
        let good: Vec<&str> = good.split_whitespace().collect();
        let place = place(&searcher, search.trim(), &good)?;
        if place.is_none() && !known(&searcher, &good)? {
            absent.push(search.trim());
            continue;
        }
        count += 1;
        first += usize::from(place == Some(1));
        top += usize::from(place.is_some_and(|p| p <= 3));
        sum += place.map_or(0.0, |p| 1.0 / p as f64);
        if place != Some(1) {
            println!("{:>4}  {}", place.map_or("-".into(), |p| p.to_string()), search.trim());
        }
    }
    println!("{} searches left out, because no good page for them was crawled: {}", absent.len(), absent.join(", "));
    let share = |n: usize| 100.0 * n as f64 / count.max(1) as f64;
    println!(
        "{count} searches: {:.0}% first, {:.0}% in the first three, mean reciprocal rank {:.3}, {:.0} ms each",
        share(first),
        share(top),
        sum / count.max(1) as f64,
        started.elapsed().as_millis() as f64 / count.max(1) as f64
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn good_addresses() {
        assert!(fits("https://www.a.com/x/y", &["a.com/x"]));
        assert!(fits("https://a.com/", &["b.com", "a.com$"]));
        assert!(!fits("https://a.com/x", &["a.com$"]) && !fits("https://xa.com/", &["a.com"]));
    }
}
