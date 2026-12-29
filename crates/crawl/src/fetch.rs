//! Gets one address from the web, within strict limits.

use crate::guard;
use anyhow::{Result, bail};
use reqwest::{Client, header, redirect::Policy};
use std::{sync::Arc, time::Duration};
use url::Url;

/// Most bytes we read of a page, after unpacking.
pub const MAX_PAGE: usize = 3 * 1024 * 1024;

pub struct Fetcher {
    pages: Client,
    files: Client,
    allow_private: bool,
}

#[derive(Debug)]
pub enum Got {
    Page {
        bytes: Vec<u8>,
        content_type: String,
        robots: String,
    },
    Moved(Url),
    /// The server asks us to slow down, with the seconds it named.
    Busy(Option<u64>),
    /// The page is gone, closed, or not a web page.
    Nothing(u16),
}

impl Fetcher {
    /// `allow_private` is only for tests against a server on this machine.
    pub fn new(agent: &str, allow_private: bool) -> Result<Fetcher> {
        let build = |policy: Policy| {
            let mut b = Client::builder()
                .user_agent(agent)
                .redirect(policy)
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(30))
                .pool_max_idle_per_host(1)
                .pool_idle_timeout(Duration::from_secs(20))
                .referer(false)
                .no_proxy();
            if !allow_private {
                b = b.dns_resolver(Arc::new(guard::PublicOnly));
            }
            b.build()
        };
        // Each step of a redirect is checked, or it could lead to a private machine.
        let checked = Policy::custom(move |attempt| {
            if attempt.previous().len() > 5 || !(allow_private || guard::may_visit(attempt.url())) {
                attempt.stop()
            } else {
                attempt.follow()
            }
        });
        Ok(Fetcher { pages: build(Policy::none())?, files: build(checked)?, allow_private })
    }

    pub fn may_visit(&self, url: &Url) -> bool {
        self.allow_private || guard::may_visit(url)
    }

    pub async fn page(&self, url: &Url) -> Result<Got> {
        if !self.may_visit(url) {
            bail!("not a public address");
        }
        let response = self
            .pages
            .get(url.clone())
            .header(header::ACCEPT, "text/html,application/xhtml+xml;q=0.9")
            .header(header::ACCEPT_LANGUAGE, "en,*;q=0.5")
            .send()
            .await?;
        let status = response.status();
        let text = |name: &str| {
            let all: Vec<&str> = response.headers().get_all(name).iter().filter_map(|v| v.to_str().ok()).collect();
            all.join(",")
        };
        if status.is_redirection() {
            let target = clove_core::address::join(url, &text("location"));
            return Ok(target.map_or(Got::Nothing(status.as_u16()), Got::Moved));
        }
        if matches!(status.as_u16(), 429 | 503) {
            return Ok(Got::Busy(text("retry-after").parse().ok()));
        }
        let content_type = text("content-type").to_lowercase();
        let is_page = content_type.is_empty() || content_type.contains("html");
        if !status.is_success() || !is_page {
            return Ok(Got::Nothing(status.as_u16()));
        }
        let robots = text("x-robots-tag");
        let bytes = read(response, MAX_PAGE).await?;
        Ok(Got::Page { bytes, content_type, robots })
    }

    /// A picture.
    pub async fn bytes(&self, url: &Url, max: usize) -> Result<Vec<u8>> {
        Ok(self.any(url, max).await?.1)
    }

    /// The status, how many seconds the server wants us to wait, and the content.
    pub async fn patient(&self, url: &Url, max: usize) -> Result<(u16, Option<u64>, Vec<u8>)> {
        if !self.may_visit(url) {
            bail!("not a public address");
        }
        let response = self.files.get(url.clone()).send().await?;
        let status = response.status();
        let wait = response.headers().get(header::RETRY_AFTER).and_then(|v| v.to_str().ok()?.parse().ok());
        let bytes = if status.is_success() { read(response, max).await? } else { Vec::new() };
        Ok((status.as_u16(), wait, bytes))
    }

    /// The status, and the content if that was good.
    async fn any(&self, url: &Url, max: usize) -> Result<(u16, Vec<u8>)> {
        if !self.may_visit(url) {
            bail!("not a public address");
        }
        let response = self.files.get(url.clone()).send().await?;
        let status = response.status();
        let bytes = if status.is_success() { read(response, max).await? } else { Vec::new() };
        Ok((status.as_u16(), bytes))
    }

    /// A robots.txt or a sitemap: its status and its text.
    pub async fn file(&self, url: &Url, max: usize) -> Result<(u16, String)> {
        let (status, bytes) = self.any(url, max).await?;
        // Sitemaps often come as files that are packed themselves.
        let bytes = if bytes.starts_with(&[0x1f, 0x8b]) { unpack(&bytes, max) } else { bytes };
        Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
    }
}

/// Reads until `max`, whatever length the server claims.
async fn read(mut response: reqwest::Response, max: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    while let Some(part) = response.chunk().await? {
        let room = max - out.len();
        out.extend_from_slice(&part[..part.len().min(room)]);
        if out.len() >= max {
            break;
        }
    }
    Ok(out)
}

fn unpack(bytes: &[u8], max: usize) -> Vec<u8> {
    use std::io::Read;
    let mut out = Vec::new();
    // An error in the middle still leaves what was read before it.
    let _ = flate2::read::GzDecoder::new(bytes).take(max as u64).read_to_end(&mut out);
    out
}
