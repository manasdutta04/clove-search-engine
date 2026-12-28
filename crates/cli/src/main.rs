use anyhow::Result;
use clap::{Parser, Subcommand};

mod crawl;
mod index;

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
    /// Build a new index from the pages of a crawl, and switch to it.
    Index(index::Build),
    /// Search from the command line.
    Find(index::Find),
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,html5ever=error,selectors=error".into()),
        )
        .with_target(false)
        .init();
    match Program::parse().command {
        Command::Crawl(args) => crawl::run(args),
        Command::Index(args) => index::build(args),
        Command::Find(args) => index::find(args),
    }
}
