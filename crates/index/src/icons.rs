//! The icons of sites, in one file next to the index. Sites with the same icon share it.

use anyhow::{Result, ensure};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::{Mutex, PoisonError},
};

use clove_core::address;
use clove_crawl::icons::key;

const NAME: &str = "icons.bin";
const MARK: &[u8; 8] = b"icons-1\n";
const MAX: u32 = 64 << 10;

/// Puts all icons that were collected into the folder of an index. Returns how many sites have one.
pub fn write(all: impl Iterator<Item = (String, Vec<u8>)>, place: &Path) -> Result<usize> {
    let mut icons: Vec<u8> = Vec::new();
    let mut places: HashMap<Vec<u8>, (u64, u32)> = HashMap::new();
    let mut hosts: Vec<(String, u64, u32)> = Vec::new();
    for (host, icon) in all.filter(|(h, i)| !i.is_empty() && i.len() < MAX as usize && h.len() < 256) {
        let (at, length) = *places.entry(icon).or_insert_with_key(|icon| {
            let at = icons.len() as u64;
            icons.extend(icon);
            (at, icon.len() as u32)
        });
        hosts.push((key(&host).to_string(), at, length));
    }
    let part = place.join("icons.part");
    let mut out = BufWriter::new(File::create(&part)?);
    out.write_all(MARK)?;
    out.write_all(&(hosts.len() as u32).to_le_bytes())?;
    for (host, at, length) in &hosts {
        out.write_all(&[host.len() as u8])?;
        out.write_all(host.as_bytes())?;
        out.write_all(&at.to_le_bytes())?;
        out.write_all(&length.to_le_bytes())?;
    }
    out.write_all(&icons)?;
    out.flush()?;
    out.get_ref().sync_all()?;
    drop(out);
    fs::rename(part, place.join(NAME))?;
    Ok(hosts.len())
}

#[derive(Default)]
pub struct Icons {
    hosts: HashMap<Box<str>, (u64, u32)>,
    file: Option<Mutex<File>>,
}

impl Icons {
    /// An index without icons is fine. Its results have letters instead.
    pub fn open(place: &Path) -> Result<Icons> {
        let path = place.join(NAME);
        if !path.exists() {
            return Ok(Icons::default());
        }
        let mut from = BufReader::new(File::open(path)?);
        let mut mark = [0; 8];
        from.read_exact(&mut mark)?;
        ensure!(&mark == MARK, "the file with the icons is damaged");
        let mut four = [0; 4];
        from.read_exact(&mut four)?;
        let mut hosts = HashMap::new();
        for _ in 0..u32::from_le_bytes(four) {
            let (mut one, mut eight) = ([0; 1], [0; 8]);
            from.read_exact(&mut one)?;
            let mut host = vec![0; one[0].into()];
            from.read_exact(&mut host)?;
            from.read_exact(&mut eight)?;
            from.read_exact(&mut four)?;
            hosts.insert(String::from_utf8(host)?.into(), (u64::from_le_bytes(eight), u32::from_le_bytes(four)));
        }
        let start = from.stream_position()?;
        for place in hosts.values_mut() {
            place.0 += start;
        }
        Ok(Icons { hosts, file: Some(Mutex::new(from.into_inner())) })
    }

    /// The icon of a host as a PNG, or that of the site that it is a part of.
    pub fn get(&self, host: &str) -> Option<Vec<u8>> {
        let (at, length) = *self.hosts.get(key(host)).or_else(|| self.hosts.get(address::site(host)))?;
        if length > MAX {
            return None;
        }
        let mut icon = vec![0; length as usize];
        let mut file = self.file.as_ref()?.lock().unwrap_or_else(PoisonError::into_inner);
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(&mut icon).ok()?;
        Some(icon)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_back_every_icon() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Icons::open(dir.path()).unwrap().get("a.org").is_none());
        let all = [("www.a.org", vec![1, 2, 3]), ("b.org", vec![9; 500]), ("c.org", vec![]), ("d.org", vec![1, 2, 3])];
        write(all.into_iter().map(|(h, i)| (h.to_string(), i)), dir.path()).unwrap();
        let icons = Icons::open(dir.path()).unwrap();
        assert_eq!(icons.get("a.org"), Some(vec![1, 2, 3]));
        assert_eq!(icons.get("www.b.org"), Some(vec![9; 500]));
        assert_eq!(icons.get("news.d.org"), Some(vec![1, 2, 3]));
        assert_eq!(icons.get("c.org"), None);
        // The same icon is there once.
        assert!(fs::metadata(dir.path().join(NAME)).unwrap().len() < 600);
    }
}
