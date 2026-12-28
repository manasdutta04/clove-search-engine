//! Keeps pages in gzipped files with one JSON object on each line.

use anyhow::{Context, Result};
use clove_core::page::Page;
use flate2::{Compression, read::MultiGzDecoder, write::GzEncoder};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
};

const PAGES_PER_SEGMENT: usize = 5000;

pub struct Store {
    folder: PathBuf,
    number: u32,
    current: Option<(PathBuf, GzEncoder<BufWriter<File>>, usize)>,
}

impl Store {
    pub fn open(folder: &Path) -> Result<Store> {
        fs::create_dir_all(folder).with_context(|| format!("cannot make {}", folder.display()))?;
        let number = segments(folder)?.iter().filter_map(|p| number_of(p)).max().map_or(0, |n| n + 1);
        Ok(Store { folder: folder.to_path_buf(), number, current: None })
    }

    pub fn add(&mut self, page: &Page) -> Result<()> {
        if self.current.is_none() {
            let path = self.folder.join(format!("pages-{:06}.jsonl.gz", self.number));
            let file = File::create_new(&path).with_context(|| format!("cannot make {}", path.display()))?;
            self.number += 1;
            self.current = Some((path, GzEncoder::new(BufWriter::new(file), Compression::fast()), 0));
        }
        let (_, out, count) = self.current.as_mut().expect("just opened");
        serde_json::to_writer(&mut *out, page)?;
        out.write_all(b"\n")?;
        *count += 1;
        if *count >= PAGES_PER_SEGMENT {
            self.close()?;
        }
        Ok(())
    }

    /// Finishes the current file, so that everything written so far can be read.
    pub fn close(&mut self) -> Result<()> {
        if let Some((_, out, _)) = self.current.take() {
            out.finish()?.flush()?;
        }
        Ok(())
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

fn number_of(path: &Path) -> Option<u32> {
    path.file_name()?.to_str()?.strip_prefix("pages-")?.strip_suffix(".jsonl.gz")?.parse().ok()
}

/// All page files, oldest first.
pub fn segments(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut out: Vec<PathBuf> = fs::read_dir(folder)
        .with_context(|| format!("cannot read {}", folder.display()))?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| number_of(p).is_some())
        .collect();
    out.sort();
    Ok(out)
}

/// Reads the pages of one file. Stops quietly where a crash cut the file off.
pub fn read(path: &Path) -> Result<impl Iterator<Item = Page>> {
    let file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    Ok(BufReader::new(MultiGzDecoder::new(BufReader::new(file)))
        .lines()
        .map_while(|line| line.ok())
        .filter_map(|line| serde_json::from_str(&line).ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(n: usize) -> Page {
        Page { url: format!("https://a.com/{n}"), body: "word ".repeat(n % 50), ..Page::default() }
    }

    #[test]
    fn writes_reads_and_goes_on() {
        let dir = tempfile::tempdir().unwrap();
        for start in [0, 6000] {
            let mut s = Store::open(dir.path()).unwrap();
            (start..start + 6000).for_each(|n| s.add(&page(n)).unwrap());
        }
        let files = segments(dir.path()).unwrap();
        assert_eq!(files.len(), 4);
        let all: Vec<Page> = files.iter().flat_map(|f| read(f).unwrap()).collect();
        assert_eq!(all.len(), 12_000);
        assert_eq!(all[7000], page(7000));
    }

    #[test]
    fn a_cut_off_file_still_gives_its_first_pages() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(dir.path()).unwrap();
        (0..3000).for_each(|n| s.add(&page(n)).unwrap());
        s.close().unwrap();
        let file = &segments(dir.path()).unwrap()[0];
        let bytes = fs::read(file).unwrap();
        fs::write(file, &bytes[..bytes.len() / 2]).unwrap();
        let left = read(file).unwrap().count();
        assert!(left > 100 && left < 3000, "{left}");
    }
}
