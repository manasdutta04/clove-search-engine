use anyhow::{Context, Result, ensure};
use clove_core::query::Query;
use clove_index::{
    search::{Safe, Searcher, Wishes},
    weights::Weights,
};
use std::{
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(clap::Args)]
pub struct Args {
    /// File with one search on each line, then `=>` and the starts of good addresses
    #[arg(long, default_value = "quality/searches.txt")]
    list: PathBuf,
    #[arg(long, default_value = "data/index")]
    folder: PathBuf,
    /// Try another weight, as in title=4
    #[arg(long, value_name = "NAME=VALUE")]
    set: Vec<String>,
    /// Try smaller and larger values of every weight
    #[arg(long)]
    sweep: bool,
}

/// The place of the first good page, from 1, if it is among the first ten.
fn place(searcher: &Searcher, search: &str, good: &[String]) -> Result<Option<usize>> {
    let found = searcher.search(&Query::parse(search), &Wishes { safe: Safe::On, ..Wishes::default() })?;
    Ok(found.hits.iter().position(|h| fits(&h.url, good)).map(|n| n + 1))
}

fn fits(url: &str, good: &[impl AsRef<str>]) -> bool {
    let url = url.split_once("://").map_or(url, |u| u.1);
    let url = url.strip_prefix("www.").unwrap_or(url);
    good.iter().any(|g| match g.as_ref().strip_suffix('$') {
        Some(whole) => url.trim_end_matches('/') == whole.trim_end_matches('/'),
        None => url.starts_with(g.as_ref()),
    })
}

/// Whether the crawl has any of the good pages. If not, the ranking cannot be blamed.
fn known(searcher: &Searcher, good: &[String]) -> Result<bool> {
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

struct Task {
    search: String,
    good: Vec<String>,
}

fn read(list: &Path) -> Result<Vec<Task>> {
    let text = std::fs::read_to_string(list).with_context(|| format!("cannot read {}", list.display()))?;
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
    lines
        .map(|line| {
            let (search, good) = line.split_once("=>").with_context(|| format!("no => in: {line}"))?;
            Ok(Task { search: search.trim().into(), good: good.split_whitespace().map(String::from).collect() })
        })
        .collect()
}

/// The places of the first good pages, in the order of the tasks.
fn places(searcher: &Searcher, tasks: &[Task]) -> Result<Vec<Option<usize>>> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get() / 2).max(1);
    let part = tasks.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let parts: Vec<_> = tasks
            .chunks(part)
            .map(|tasks| {
                scope.spawn(move || {
                    tasks.iter().map(|t| place(searcher, &t.search, &t.good)).collect::<Result<Vec<_>>>()
                })
            })
            .collect();
        let mut out = Vec::new();
        for part in parts {
            out.extend(part.join().map_err(|_| anyhow::anyhow!("a search crashed"))??);
        }
        Ok(out)
    })
}

fn mean(places: &[Option<usize>]) -> f64 {
    places.iter().flatten().map(|p| 1.0 / *p as f64).sum::<f64>() / places.len().max(1) as f64
}

pub fn run(args: Args) -> Result<()> {
    let mut searcher = Searcher::open(&args.folder)?;
    for change in &args.set {
        let (name, value) = change.split_once('=').context("write a weight as name=value")?;
        let value = value.parse().with_context(|| format!("not a number: {value}"))?;
        ensure!(searcher.weights.set(name, value), "no weight {name}. There are: {}", Weights::NAMES.join(", "));
    }
    let (mut tasks, mut absent) = (Vec::new(), Vec::new());
    for task in read(&args.list)? {
        if known(&searcher, &task.good)? { tasks.push(task) } else { absent.push(task.search) }
    }
    let started = Instant::now();
    let found = places(&searcher, &tasks)?;
    let time = started.elapsed();
    if args.sweep {
        return sweep(&mut searcher, &tasks, mean(&found));
    }
    for (task, place) in tasks.iter().zip(&found).filter(|(_, p)| **p != Some(1)) {
        println!("{:>4}  {}", place.map_or("-".into(), |p| p.to_string()), task.search);
    }
    println!("{} searches left out, because no good page for them was crawled: {}", absent.len(), absent.join(", "));
    let share =
        |most: usize| 100.0 * found.iter().flatten().filter(|p| **p <= most).count() as f64 / found.len().max(1) as f64;
    println!(
        "{} searches: {:.0}% first, {:.0}% in the first three, mean reciprocal rank {:.3}, {:.1} s in all",
        found.len(),
        share(1),
        share(3),
        mean(&found),
        time.as_secs_f64()
    );
    Ok(())
}

/// Tries other values for each weight alone, and says which of them do better.
fn sweep(searcher: &mut Searcher, tasks: &[Task], now: f64) -> Result<()> {
    println!("now {now:.3}");
    let before = searcher.weights.clone();
    for name in Weights::NAMES {
        let value = before.get(name).context("a weight without a value")?;
        print!("{name:>18} {value:<5}");
        for by in [0.5, 0.75, 1.33, 2.0] {
            searcher.weights.set(name, value * by);
            print!("  {:>6.2}: {:+.3}", value * by, mean(&places(searcher, tasks)?) - now);
        }
        println!();
        searcher.weights = before.clone();
    }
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
