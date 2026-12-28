//! Reads web archives (WARC files), such as those of Common Crawl, so that an index can grow
//! without visiting every site again.

use crate::{charset, extract};
use anyhow::{Context, Result};
use clove_core::{address, day, page::Page};
use flate2::bufread::MultiGzDecoder;
use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
};

/// Larger pages are cut off, as in our own crawl.
const MAX: u64 = crate::fetch::MAX_PAGE as u64;

/// Calls `keep` for every page in the archive that may be in a search engine.
pub fn read(path: &Path, name: &str, mut keep: impl FnMut(Page) -> Result<()>) -> Result<()> {
    let file = BufReader::new(File::open(path).with_context(|| format!("cannot open {}", path.display()))?);
    if path.extension().is_some_and(|e| e == "gz") {
        records(BufReader::new(MultiGzDecoder::new(file)), name, &mut keep)
    } else {
        records(file, name, &mut keep)
    }
}

/// One header line, without its end. `None` at the end of the file.
fn line(input: &mut impl BufRead) -> Result<Option<String>> {
    let mut bytes = Vec::new();
    // No honest header line is this long.
    if input.take(64 * 1024).read_until(b'\n', &mut bytes)? == 0 {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&bytes).trim_end().to_string()))
}

fn records(mut input: impl BufRead, name: &str, keep: &mut impl FnMut(Page) -> Result<()>) -> Result<()> {
    while let Some(first) = line(&mut input)? {
        if !first.starts_with("WARC/") {
            continue;
        }
        let (mut kind, mut target, mut date, mut length) = (String::new(), String::new(), String::new(), 0u64);
        while let Some(l) = line(&mut input)?.filter(|l| !l.is_empty()) {
            let Some((key, value)) = l.split_once(':') else { continue };
            let value = value.trim();
            match key.to_ascii_lowercase().as_str() {
                "warc-type" => kind = value.to_string(),
                "warc-target-uri" => target = value.trim_matches(['<', '>']).to_string(),
                "warc-date" => date = value.to_string(),
                "content-length" => length = value.parse().context("a record without a length")?,
                _ => {}
            }
        }
        let mut record = input.by_ref().take(length);
        if kind == "response" {
            let mut bytes = Vec::new();
            record.by_ref().take(MAX).read_to_end(&mut bytes)?;
            if let Some(page) = response(&bytes, &target, &date, name) {
                keep(page)?;
            }
        }
        std::io::copy(&mut record, &mut std::io::sink())?;
    }
    Ok(())
}

fn response(bytes: &[u8], target: &str, date: &str, name: &str) -> Option<Page> {
    let end = memchr::memmem::find(bytes, b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&bytes[..end]);
    let mut lines = head.lines();
    if lines.next()?.split(' ').nth(1) != Some("200") {
        return None;
    }
    let (mut content_type, mut robots) = (String::new(), String::new());
    for (key, value) in lines.filter_map(|l| l.split_once(':')) {
        match key.to_ascii_lowercase().as_str() {
            "content-type" => content_type = value.trim().to_lowercase(),
            "x-robots-tag" => robots.push_str(&format!("{},", value.trim())),
            _ => {}
        }
    }
    let url = address::clean(target).filter(crate::guard::may_visit)?;
    if !content_type.contains("html") {
        return None;
    }
    let found = extract::extract(&charset::decode(&bytes[end + 4..], &content_type), &url, &robots, name);
    let copy = found.canonical.as_ref().is_some_and(|c| address::same_page_key(c) != address::same_page_key(&url));
    let empty = found.page.title.is_empty() && found.page.body.len() < 50;
    if found.noindex || copy || empty || extract::is_gate(&found.page) {
        return None;
    }
    let mut page = found.page;
    page.fetched = day::from_timestamp(date)? * 86_400;
    Some(page)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn record(kind: &str, url: &str, http: &str) -> String {
        format!(
            "WARC/1.0\r\nWARC-Type: {kind}\r\nWARC-Target-URI: {url}\r\nWARC-Date: 2026-11-02T03:04:05Z\r\nContent-Length: {}\r\n\r\n{http}\r\n\r\n",
            http.len()
        )
    }

    #[test]
    fn takes_only_pages_that_may_be_found() {
        let page = |extra: &str, title: &str| {
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n{extra}\r\n<title>{title}</title><p>Some text about it"
            )
        };
        let records = [
            record("warcinfo", "", "software: x"),
            record("response", "https://a.com/1?utm_source=x", &page("", "One")),
            record("request", "https://a.com/1", "GET / HTTP/1.1"),
            record("response", "https://a.com/2", &page("X-Robots-Tag: noindex\r\n", "Two")),
            record(
                "response",
                "https://a.com/3",
                "HTTP/1.1 404 Not Found\r\nContent-Type: text/html\r\n\r\n<title>x</title>",
            ),
            record("response", "https://a.com/4.pdf", "HTTP/1.1 200 OK\r\nContent-Type: application/pdf\r\n\r\n%PDF"),
            record("response", "http://192.168.0.1/", &page("", "Router")),
            record("response", "https://a.com/5", &page("", "Five")),
        ];
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.warc.gz");
        let mut out = File::create(&path).unwrap();
        // Every record is a gzip file of its own, as in real archives.
        for r in records {
            let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            gz.write_all(r.as_bytes()).unwrap();
            out.write_all(&gz.finish().unwrap()).unwrap();
        }
        drop(out);
        let mut found = Vec::new();
        read(&path, "bot", |p| {
            found.push(p);
            Ok(())
        })
        .unwrap();
        let got: Vec<_> = found.iter().map(|p| (p.url.as_str(), p.title.as_str())).collect();
        assert_eq!(got, [("https://a.com/1", "One"), ("https://a.com/5", "Five")]);
        assert_eq!(found[0].fetched / 86_400, day::parse_day("2026-11-02").unwrap());
    }
}
