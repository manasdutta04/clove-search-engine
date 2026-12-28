use anyhow::Result;
use clove_crawl::{store::Store, warc};
use std::path::PathBuf;

#[derive(clap::Args)]
pub struct Args {
    /// WARC files, packed with gzip or not
    #[arg(required = true)]
    files: Vec<PathBuf>,
    /// Folder of the crawl that gets the pages
    #[arg(long, default_value = "data/crawl")]
    folder: PathBuf,
    /// The name of the crawler, for pages that have rules for it
    #[arg(long, env = "CRAWLER_NAME", default_value = "web-index-bot")]
    name: String,
}

pub fn run(args: Args) -> Result<()> {
    let mut store = Store::open(&args.folder.join("pages"))?;
    for file in &args.files {
        let mut count = 0;
        warc::read(file, &args.name, |page| {
            count += 1;
            store.add(&page)
        })?;
        tracing::info!("{count} pages from {}", file.display());
    }
    store.close()
}
