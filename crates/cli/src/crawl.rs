use anyhow::{Context, Result, bail};
use clove_core::address;
use clove_crawl::{
    crawler::{Crawler, Options},
    frontier::Limits,
};
use std::{path::PathBuf, time::Duration};

#[derive(clap::Args)]
pub struct Args {
    /// Folder for the pages and the state of the crawl
    #[arg(long, default_value = "data/crawl")]
    folder: PathBuf,
    /// File with one address on each line
    #[arg(long)]
    seeds: Vec<PathBuf>,
    /// The name of the crawler in robots.txt
    #[arg(long, env = "CRAWLER_NAME", default_value = "web-index-bot")]
    name: String,
    /// A page that says who runs the crawler and how to reach them. Set this before a large crawl.
    #[arg(long, env = "CRAWLER_CONTACT")]
    contact: Option<String>,
    /// Visits at the same time, each to a different host
    #[arg(long, default_value_t = 64)]
    workers: usize,
    /// Stop after this many new pages
    #[arg(long, default_value_t = 10_000)]
    pages: u64,
    /// Stop after this many minutes
    #[arg(long, default_value_t = 60)]
    minutes: u64,
    /// Shortest rest of a host between two visits, in seconds
    #[arg(long, default_value_t = 1.5)]
    rest: f32,
    /// Most pages from one host
    #[arg(long, default_value_t = 1000)]
    pages_per_host: u32,
    /// Also visit pages again that are older than this many days
    #[arg(long)]
    refresh_days: Option<u64>,
}

pub fn run(args: Args) -> Result<()> {
    if args.name.is_empty() || !args.name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        bail!("the name of the crawler may only have letters, digits, - and _");
    }
    if args.rest.is_nan() || args.rest < 1.0 {
        bail!("a host needs a rest of at least one second");
    }
    let version = env!("CARGO_PKG_VERSION");
    let agent = match &args.contact {
        Some(contact) => format!("{}/{version} (+{contact})", args.name),
        None => format!("{}/{version}", args.name),
    };
    let mut seeds = Vec::new();
    for file in &args.seeds {
        let text = std::fs::read_to_string(file).with_context(|| format!("cannot read {}", file.display()))?;
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            seeds.push(address::clean(line).with_context(|| format!("not a web address: {line}"))?);
        }
    }
    let options = Options {
        folder: args.folder,
        name: args.name,
        agent,
        workers: args.workers.clamp(1, 1000),
        pages: args.pages,
        time: Duration::from_secs(args.minutes * 60),
        rest: Duration::from_secs_f32(args.rest),
        limits: Limits { pages_per_host: args.pages_per_host, ..Limits::default() },
        refresh: args.refresh_days.map(|d| Duration::from_secs(d * 86_400)),
        allow_private: false,
    };
    tokio::runtime::Runtime::new()?.block_on(async {
        let crawler = Crawler::open(options)?;
        crawler.seed(seeds);
        let shown = crawler.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(15)).await;
                tracing::info!("{}", shown.progress());
            }
        });
        let stopped = crawler.clone();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                tracing::info!("stopping after the visits that are running");
                stopped.stop();
            }
        });
        crawler.run().await?;
        tracing::info!("done: {}", crawler.progress());
        Ok(())
    })
}
