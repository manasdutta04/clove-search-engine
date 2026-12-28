use anyhow::Result;
use clap::{Parser, Subcommand};

mod crawl;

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
    }
}
