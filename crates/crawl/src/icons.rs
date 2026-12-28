//! Collects the icons of sites, so that a page of results can show them without asking the sites.
//!
//! Each icon is unpacked and made again as a small PNG. So nothing that a site sent is ever passed
//! on, and all icons take the same little room.

use crate::{
    charset, extract,
    fetch::{Fetcher, Got},
    robots::{MAX_BYTES, Robots},
};
use anyhow::{Context, Result};
use base64::{Engine, prelude::BASE64_STANDARD as STANDARD};
use clove_core::address;
use image::{ImageFormat, ImageReader, Limits, codecs::png, imageops::FilterType};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Cursor, Write},
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};
use tokio::{sync::Semaphore, task::JoinSet};
use url::{Position, Url};

/// The size of an icon, twice that at which it is shown, for sharp screens.
const SIZE: u32 = 32;
/// Most bytes read of one icon.
const MAX_ICON: usize = 512 * 1024;
/// How many sites are asked at the same time. Each of them gets one request after the other.
const AT_ONCE: usize = 96;
pub const NAME: &str = "icons.tsv";

/// Asks the hosts that are not in the folder yet. Returns how many icons were found.
pub async fn collect(hosts: Vec<String>, folder: &Path, name: &str, agent: &str) -> Result<usize> {
    fs::create_dir_all(folder).with_context(|| format!("cannot make {}", folder.display()))?;
    let path = folder.join(NAME);
    let known: HashSet<String> = read(&path)?.map(|(host, _)| host).collect();
    let out = Arc::new(Mutex::new(OpenOptions::new().create(true).append(true).open(&path)?));
    let hosts: Vec<String> = hosts.into_iter().filter(|h| !known.contains(h)).collect();
    tracing::info!("asking {} sites, {} are known", hosts.len(), known.len());
    let fetcher = Arc::new(Fetcher::new(agent, false)?);
    let room = Arc::new(Semaphore::new(AT_ONCE));
    let mut tasks = JoinSet::new();
    let (mut asked, mut found) = (0, 0);
    let all = hosts.len();
    let mut count = |done: Result<Result<bool>, tokio::task::JoinError>| -> Result<()> {
        asked += 1;
        found += usize::from(done.context("a task crashed")??);
        if asked % 1000 == 0 {
            tracing::info!("{asked} of {all} sites asked, {found} icons");
        }
        Ok(())
    };
    for host in hosts {
        let permit = room.clone().acquire_owned().await?;
        while let Some(done) = tasks.try_join_next() {
            count(done)?;
        }
        let (fetcher, out, name) = (fetcher.clone(), out.clone(), name.to_string());
        tasks.spawn(async move {
            let _permit = permit;
            let icon = tokio::time::timeout(Duration::from_secs(45), icon_of(&fetcher, &host, &name)).await;
            let icon = icon.ok().flatten().unwrap_or_default();
            let line = format!("{host}\t{}\n", STANDARD.encode(&icon));
            out.lock().unwrap_or_else(PoisonError::into_inner).write_all(line.as_bytes())?;
            Ok(!icon.is_empty())
        });
    }
    while let Some(done) = tasks.join_next().await {
        count(done)?;
    }
    Ok(found)
}

/// Every host that was asked, with its icon. The icon is empty if there was none.
pub fn read(path: &Path) -> Result<Box<dyn Iterator<Item = (String, Vec<u8>)>>> {
    if !path.exists() {
        return Ok(Box::new(std::iter::empty()));
    }
    let lines = BufReader::new(File::open(path)?).lines().map_while(Result::ok);
    // The last line may be cut off, if the program was stopped.
    Ok(Box::new(lines.filter_map(|line| {
        let (host, icon) = line.split_once('\t')?;
        Some((host.to_string(), STANDARD.decode(icon).ok()?))
    })))
}

async fn icon_of(fetcher: &Fetcher, host: &str, name: &str) -> Option<Vec<u8>> {
    let front = Url::parse(&format!("https://{host}/")).ok()?;
    let robots = rules(fetcher, &front, name).await;
    let usual = front.join("/favicon.ico").ok()?;
    let mut best = None;
    if robots.allows(usual.path()) {
        best = take(fetcher, &usual).await;
    }
    // Large enough, so the front page is not needed.
    if best.as_ref().is_some_and(|(_, size)| *size >= SIZE) || !robots.allows("/") {
        return best.map(|b| b.0);
    }
    for url in named(fetcher, front).await.into_iter().take(3) {
        let own = url.host_str() == Some(host);
        let allowed = if own {
            robots.allows(&url[Position::BeforePath..Position::AfterQuery])
        } else {
            rules(fetcher, &url, name).await.allows(&url[Position::BeforePath..Position::AfterQuery])
        };
        if !allowed {
            continue;
        }
        if let Some(new) = take(fetcher, &url).await
            && best.as_ref().is_none_or(|b| new.1 > b.1)
        {
            best = Some(new);
            break;
        }
    }
    best.map(|b| b.0)
}

async fn rules(fetcher: &Fetcher, url: &Url, name: &str) -> Robots {
    let Ok(place) = url.join("/robots.txt") else { return Robots::closed() };
    match fetcher.file(&place, MAX_BYTES).await {
        Ok((200..=299, text)) => Robots::parse(&text, name),
        Ok((400..=499, _)) => Robots::open(),
        _ => Robots::closed(),
    }
}

/// The icons that the front page names, the most fitting first.
async fn named(fetcher: &Fetcher, mut url: Url) -> Vec<Url> {
    for _ in 0..4 {
        match fetcher.page(&url).await {
            Ok(Got::Moved(to)) => url = to,
            Ok(Got::Page { bytes, content_type, .. }) => {
                return extract::icons(&charset::decode(&bytes, &content_type), &url);
            }
            _ => break,
        }
    }
    Vec::new()
}

async fn take(fetcher: &Fetcher, url: &Url) -> Option<(Vec<u8>, u32)> {
    let bytes = fetcher.bytes(url, MAX_ICON).await.ok()?;
    tokio::task::spawn_blocking(move || small(&bytes)).await.ok()?
}

/// The picture as a PNG of the usual size, and how large it was.
pub fn small(bytes: &[u8]) -> Option<(Vec<u8>, u32)> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let format = reader.format()?;
    if ![ImageFormat::Ico, ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::Gif, ImageFormat::WebP].contains(&format) {
        return None;
    }
    // A small file can claim to be a picture of many gigabytes.
    let mut limits = Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 << 20);
    reader.limits(limits);
    let picture = reader.decode().ok()?;
    let size = picture.width().max(picture.height());
    let picture = if size > SIZE { picture.resize(SIZE, SIZE, FilterType::Lanczos3) } else { picture }.to_rgba8();
    // Empty pictures, and those of one pixel, are there to keep browsers quiet.
    if size < 12 || picture.pixels().filter(|p| p.0[3] > 40).count() < 20 {
        return None;
    }
    let mut out = Vec::new();
    let encoder = png::PngEncoder::new_with_quality(&mut out, png::CompressionType::Best, png::FilterType::Adaptive);
    picture.write_with_encoder(encoder).ok()?;
    Some((out, size))
}

/// The name under which the icon of a host is kept. `www.` never has one of its own.
pub fn key(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

/// The hosts of an address: its own, and that of its whole site, which can stand in for it.
pub fn hosts_of(url: &str) -> Vec<String> {
    let Some(url) = address::clean(url) else { return Vec::new() };
    let host = url.host_str().unwrap_or("");
    let mut out = vec![host.to_string()];
    let site = address::site(host);
    if site != key(host) {
        out.push(site.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, Rgba, RgbaImage};

    fn picture(size: u32, alpha: u8, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let picture = RgbaImage::from_pixel(size, size, Rgba([200, 30, 30, alpha]));
        DynamicImage::from(picture).write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn every_icon_becomes_a_small_png() {
        for format in [ImageFormat::Png, ImageFormat::Ico] {
            let (icon, size) = small(&picture(128, 255, format)).unwrap();
            assert_eq!(size, 128);
            assert!(icon.starts_with(b"\x89PNG") && icon.len() < 2000);
            assert_eq!(image::load_from_memory(&icon).unwrap().width(), SIZE);
        }
        assert_eq!(small(&picture(16, 255, ImageFormat::Png)).unwrap().1, 16);
    }

    #[test]
    fn empty_and_dangerous_pictures_are_left_out() {
        assert!(small(&picture(32, 0, ImageFormat::Png)).is_none());
        assert!(small(&picture(1, 255, ImageFormat::Png)).is_none());
        assert!(small(&picture(4000, 255, ImageFormat::Png)).is_none());
        assert!(small(b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>").is_none());
        assert!(small(b"<html>not found</html>").is_none());
        assert!(small(b"").is_none());
    }

    #[test]
    fn the_file_gives_back_what_was_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(NAME);
        assert_eq!(read(&path).unwrap().count(), 0);
        fs::write(&path, format!("a.org\t{}\nb.org\t\nc.org\tabcde", STANDARD.encode([0, 255, 16]))).unwrap();
        let all: Vec<_> = read(&path).unwrap().collect();
        assert_eq!(all, [("a.org".to_string(), vec![0, 255, 16]), ("b.org".to_string(), vec![])]);
    }

    #[test]
    fn a_whole_site_stands_in_for_its_parts() {
        assert_eq!(hosts_of("https://en.wikipedia.org/wiki/A"), ["en.wikipedia.org", "wikipedia.org"]);
        assert_eq!(hosts_of("https://www.example.org/"), ["www.example.org"]);
    }
}
