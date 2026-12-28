use anyhow::{Context, Result};
use clove_core::address;
use clove_crawl::{
    charset, extract,
    fetch::{Fetcher, Got},
    robots::{MAX_BYTES, Robots},
};
use url::Position;

#[derive(clap::Args)]
pub struct Args {
    address: String,
    #[arg(long, env = "CRAWLER_NAME", default_value = "web-index-bot")]
    name: String,
}

/// Shows what the crawler would do with one page, without keeping anything.
pub fn run(args: Args) -> Result<()> {
    let url = address::clean(&args.address).context("not a web address")?;
    let fetcher = Fetcher::new(&format!("{}/{}", args.name, env!("CARGO_PKG_VERSION")), false)?;
    tokio::runtime::Runtime::new()?.block_on(async {
        let robots = match fetcher.file(&url.join("/robots.txt")?, MAX_BYTES).await {
            Ok((status, text)) => {
                println!("robots.txt: status {status}");
                match status {
                    200..=299 => Robots::parse(&text, &args.name),
                    400..=499 => Robots::open(),
                    _ => Robots::closed(),
                }
            }
            Err(e) => {
                println!("robots.txt: {e:#}");
                Robots::closed()
            }
        };
        if !robots.allows(&url[Position::BeforePath..Position::AfterQuery]) {
            println!("The crawler stays away from this page.");
            return Ok(());
        }
        match fetcher.page(&url).await? {
            Got::Moved(to) => println!("moved to {to}"),
            Got::Busy(rest) => println!("the server asks for a rest of {} seconds", rest.unwrap_or(60)),
            Got::Nothing(status) => println!("no page: status {status}"),
            Got::Page { bytes, content_type, robots } => {
                let found = extract::extract(&charset::decode(&bytes, &content_type), &url, &robots, &args.name);
                let p = &found.page;
                println!(
                    "title:       {}\ndescription: {}\nlanguage:    {}\nlinks:       {}",
                    p.title,
                    p.description,
                    p.lang,
                    p.links.len()
                );
                println!(
                    "noindex:     {}\nreal address: {}",
                    found.noindex,
                    found.canonical.as_ref().map_or("not given", |c| c.as_str())
                );
                println!("text:        {}", p.body.chars().take(400).collect::<String>().replace('\n', " / "));
            }
        }
        Ok(())
    })
}
