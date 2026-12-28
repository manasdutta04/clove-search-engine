use anyhow::Result;
use clove_crawl::{icons, store};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(clap::Args)]
pub struct Args {
    /// Folder of a crawl, whose sites are asked. Can be given more than once
    #[arg(long, default_value = "data/crawl")]
    crawl: Vec<PathBuf>,
    /// Folder for the icons. Sites that are in it already are not asked again
    #[arg(long, default_value = "data/icons")]
    icons: PathBuf,
    /// Folder of the index. The icons are added to the current one, so it need not be built again
    #[arg(long, default_value = "data/index")]
    folder: PathBuf,
    /// Ask at most this many sites, those with the most pages first
    #[arg(long, default_value_t = 100_000)]
    most: usize,
    /// The name of the crawler
    #[arg(long, env = "CRAWLER_NAME", default_value = "web-index-bot")]
    name: String,
    /// A page or an e-mail address where site owners can reach you
    #[arg(long, env = "CRAWLER_CONTACT")]
    contact: Option<String>,
}

pub fn run(args: Args) -> Result<()> {
    let mut hosts: HashMap<String, usize> = HashMap::new();
    for crawl in &args.crawl {
        for file in store::segments(&crawl.join("pages"))? {
            for page in store::read(&file)? {
                for host in icons::hosts_of(&page.url) {
                    *hosts.entry(host).or_default() += 1;
                }
            }
        }
    }
    let mut hosts: Vec<(String, usize)> = hosts.into_iter().collect();
    hosts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    hosts.truncate(args.most);
    let mut agent = format!("{}/{}", args.name, env!("CARGO_PKG_VERSION"));
    if let Some(contact) = &args.contact {
        agent += &format!(" (+{contact})");
    }
    let hosts = hosts.into_iter().map(|h| h.0).collect();
    let found = tokio::runtime::Runtime::new()?.block_on(icons::collect(hosts, &args.icons, &args.name, &agent))?;
    tracing::info!("{found} new icons");
    add(&args.icons, &args.folder)
}

/// Puts the icons into the current index.
pub fn add(from: &Path, folder: &Path) -> Result<()> {
    let from = from.join(icons::NAME);
    if from.exists() {
        let place = folder.join(std::fs::read_to_string(folder.join("current"))?.trim());
        let count = clove_index::icons::write(icons::read(&from)?, &place)?;
        tracing::info!("{count} sites have an icon");
    }
    Ok(())
}
