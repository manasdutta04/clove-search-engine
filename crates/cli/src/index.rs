use anyhow::Result;
use clove_core::query::Query;
use clove_index::{
    build,
    search::{Searcher, Wishes},
    snippet::Marked,
};
use std::{path::PathBuf, time::Instant};

#[derive(clap::Args)]
pub struct Build {
    /// Folder of a crawl. Give it more than once to put several crawls together
    #[arg(long, default_value = "data/crawl")]
    crawl: Vec<PathBuf>,
    /// Folder for the index
    #[arg(long, default_value = "data/index")]
    folder: PathBuf,
    /// Folder with the icons of sites, if there are any
    #[arg(long, default_value = "data/icons")]
    icons: PathBuf,
    /// Folder with the pictures of articles, if there are any
    #[arg(long, default_value = "data/photos")]
    photos: PathBuf,
}

pub fn build(args: Build) -> Result<()> {
    let started = Instant::now();
    let stats = build::build(&args.crawl.iter().map(|c| c.join("pages")).collect::<Vec<_>>(), &args.folder)?;
    crate::icons::add(&args.icons, &args.folder)?;
    crate::photos::add(&args.photos, &args.folder)?;
    tracing::info!(
        "{} pages in the index, {} links between {} sites, in {:.0?}",
        stats.pages,
        stats.links,
        stats.sites,
        started.elapsed()
    );
    Ok(())
}

#[derive(clap::Args)]
pub struct Refresh {
    /// Folder of a new crawl of a few sites, whole and not going on from an older one
    #[arg(long)]
    crawl: PathBuf,
    /// Folder of the index
    #[arg(long, default_value = "data/index")]
    folder: PathBuf,
}

pub fn refresh(args: Refresh) -> Result<()> {
    let count = build::refresh(&args.crawl.join("pages"), &args.folder)?;
    tracing::info!("{count} pages are up to date");
    Ok(())
}

#[derive(clap::Args)]
pub struct Find {
    /// What to look for
    #[arg(required = true)]
    words: Vec<String>,
    /// Folder of the index
    #[arg(long, default_value = "data/index")]
    folder: PathBuf,
    /// Show what helped or hurt each result
    #[arg(long)]
    why: bool,
}

pub fn find(args: Find) -> Result<()> {
    let searcher = Searcher::open(&args.folder)?;
    let started = Instant::now();
    let results = searcher.search(&Query::parse(&args.words.join(" ")), &Wishes::default())?;
    println!("{} pages in {:.1?}", results.total, started.elapsed());
    if let Some(better) = &results.spelling {
        println!("Did you mean: {better}");
    }
    let plain = |m: &Marked| m.iter().map(|(t, _)| t.as_str()).collect::<String>();
    for (n, hit) in results.hits.iter().enumerate() {
        println!("\n{}. {}\n   {}\n   {}", n + 1, plain(&hit.title), hit.url, plain(&hit.snippet));
        if args.why {
            println!("   score {:.3}", hit.score);
            hit.reasons.iter().for_each(|(why, by)| println!("   × {by:.2} {why}"));
        }
    }
    Ok(())
}
