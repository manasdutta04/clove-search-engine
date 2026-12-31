use anyhow::Result;
use clove_core::{address, page::Page};
use clove_crawl::{photos, store};
use std::path::{Path, PathBuf};

#[derive(clap::Args)]
pub struct Args {
    /// Folder with the articles of Wikipedia
    #[arg(long, default_value = "data/wikipedia")]
    from: PathBuf,
    /// Folder for the pictures. Articles that are in it already are not asked for again
    #[arg(long, default_value = "data/photos")]
    photos: PathBuf,
    /// Folder of the index. The pictures are added to the current one, so it need not be built again
    #[arg(long, default_value = "data/index")]
    folder: PathBuf,
    /// Ask for at most this many articles, the best known first
    #[arg(long, default_value_t = 50_000)]
    most: usize,
    /// The name of the program that asks
    #[arg(long, env = "CRAWLER_NAME", default_value = "web-index-bot")]
    name: String,
    /// A page or an e-mail address where Wikimedia can reach you. Their rules ask for it
    #[arg(long, env = "CRAWLER_CONTACT")]
    contact: Option<String>,
    /// Add one picture for this site instead, given by its owner. Needs `--file` and `--author`
    #[arg(long, requires_all = ["file", "author"])]
    site: Option<url::Url>,
    #[arg(long)]
    file: Option<PathBuf>,
    #[arg(long)]
    author: Option<String>,
}

pub fn run(args: Args) -> Result<()> {
    if let (Some(site), Some(file), Some(author)) = (&args.site, &args.file, &args.author) {
        photos::add_own(&args.photos, site, author, &std::fs::read(file)?)?;
        return add(&args.photos, &args.folder);
    }
    let mut pages: Vec<(u32, String, String)> = Vec::new();
    for file in store::segments(&args.from.join("pages"))? {
        let fits = |p: &Page| p.mentions >= clove_index::search::KNOWN && photos::suits_everybody(p);
        pages.extend(store::read(&file)?.filter(fits).map(|p| (p.mentions, p.url, p.title)));
    }
    pages.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    pages.truncate(args.most);
    let articles = pages
        .into_iter()
        .filter_map(|(_, url, title)| {
            let url = address::clean(&url).filter(|u| u.host_str().is_some_and(|h| h.ends_with(".wikipedia.org")))?;
            let title = title.strip_suffix(" - Wikipedia").unwrap_or(&title).to_string();
            Some(photos::Article { url, title })
        })
        .collect();
    let mut agent = format!("{}/{}", args.name, env!("CARGO_PKG_VERSION"));
    if let Some(contact) = &args.contact {
        agent += &format!(" (+{contact})");
    }
    let found = tokio::runtime::Runtime::new()?.block_on(photos::collect(articles, &args.photos, &agent))?;
    tracing::info!("{found} new pictures");
    add(&args.photos, &args.folder)
}

/// Puts the pictures into the current index.
pub fn add(from: &Path, folder: &Path) -> Result<()> {
    let from = from.join(photos::NAME);
    if from.exists() {
        let place = folder.join(std::fs::read_to_string(folder.join("current"))?.trim());
        let all = photos::read(&from)?
            .filter_map(|(url, photo)| Some((url, photo?)))
            .filter(|(url, photo)| photos::is_calm(url, photo));
        let count = clove_index::photos::write(all, &place)?;
        tracing::info!("{count} articles have a picture");
    }
    Ok(())
}
