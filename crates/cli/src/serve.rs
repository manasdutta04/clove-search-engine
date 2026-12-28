use anyhow::{Result, bail};
use clove_web::server::{self, Options};
use std::{net::SocketAddr, path::PathBuf};

#[derive(clap::Args)]
pub struct Args {
    /// Folder of the index
    #[arg(long, default_value = "data/index")]
    folder: PathBuf,
    /// Where to listen. The default can only be reached from this computer.
    #[arg(long, env = "LISTEN", default_value = "127.0.0.1:7700")]
    listen: SocketAddr,
    /// The public address, such as https://search.example.org
    #[arg(long, env = "PUBLIC_ADDRESS")]
    public: Option<String>,
    /// Set this only behind a proxy of your own that writes X-Forwarded-For
    #[arg(long, env = "BEHIND_PROXY")]
    behind_proxy: bool,
}

pub fn run(args: Args) -> Result<()> {
    if args.public.as_ref().is_some_and(|p| !p.starts_with("https://") && !p.starts_with("http://")) {
        bail!("the public address must start with https://");
    }
    let options =
        Options { folder: args.folder, listen: args.listen, public: args.public, behind_proxy: args.behind_proxy };
    tokio::runtime::Runtime::new()?.block_on(server::serve(options))
}
