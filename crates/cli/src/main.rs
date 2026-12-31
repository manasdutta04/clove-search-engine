use anyhow::Result;
use clap::{Parser, Subcommand};

mod crawl;
mod icons;
mod import;
mod index;
mod measure;
mod photos;
mod serve;
mod visit;
mod wikipedia;

/// A private, neutral web search engine with its own index.
#[derive(Parser)]
#[command(version)]
struct Program {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Visit pages and keep them. Goes on where the last crawl in the folder ended.
    Crawl(crawl::Args),
    /// Take pages from web archives, such as those of Common Crawl.
    Import(import::Args),
    /// Take the best known articles from the files that Wikipedia publishes.
    Wikipedia(wikipedia::Args),
    /// Collect the icons of the sites in a crawl.
    Icons(icons::Args),
    /// Collect free pictures for the best known articles of Wikipedia.
    Photos(photos::Args),
    /// Show what the crawler sees on one page.
    Visit(visit::Args),
    /// Build a new index from the pages of a crawl, and switch to it.
    Index(index::Build),
    /// Put a new crawl of a few sites into the current index, without building it again.
    Refresh(index::Refresh),
    /// Search from the command line.
    Find(index::Find),
    /// Run the website.
    Serve(serve::Args),
    /// Measure how good the results are, with a list of searches and the pages they should find.
    Measure(measure::Args),
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,html5ever=error,selectors=error".into()),
        )
        .with_target(false)
        .init();
    match Program::parse().command {
        Command::Crawl(args) => crawl::run(args),
        Command::Import(args) => import::run(args),
        Command::Wikipedia(args) => wikipedia::run(args),
        Command::Icons(args) => icons::run(args),
        Command::Photos(args) => photos::run(args),
        Command::Visit(args) => visit::run(args),
        Command::Index(args) => index::build(args),
        Command::Refresh(args) => index::refresh(args),
        Command::Find(args) => index::find(args),
        Command::Serve(args) => serve::run(args),
        Command::Measure(args) => measure::run(args),
    }
}
