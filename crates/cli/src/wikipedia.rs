use anyhow::Result;
use clove_crawl::wikipedia::{self, Options};
use std::{path::PathBuf, time::Instant};

#[derive(clap::Args)]
pub struct Args {
    /// The language, as in the address of the Wikipedia
    #[arg(long, default_value = "en")]
    lang: String,
    /// How many articles to keep, the best known first
    #[arg(long, default_value_t = 300_000)]
    keep: usize,
    /// Folder for the articles. Give it to `index` as one more `--crawl`
    #[arg(long, default_value = "data/wikipedia")]
    folder: PathBuf,
    /// Another address or a file. It has to be a multistream file
    #[arg(long)]
    from: Option<String>,
    /// The name of the crawler
    #[arg(long, env = "CRAWLER_NAME", default_value = "web-index-bot")]
    name: String,
}

pub fn run(args: Args) -> Result<()> {
    let started = Instant::now();
    let wiki = format!("{}wiki", args.lang.replace('-', "_"));
    let from = args.from.unwrap_or_else(|| {
        format!("https://dumps.wikimedia.org/{wiki}/latest/{wiki}-latest-pages-articles-multistream.xml.bz2")
    });
    let options = Options { from, lang: args.lang, folder: args.folder, keep: args.keep, agent: args.name };
    let kept = wikipedia::import(&options)?;
    tracing::info!("{kept} articles kept, in {:.0?}", started.elapsed());
    Ok(())
}
