//! The pictures of articles, in one file next to the index.

use anyhow::{Result, ensure};
use clove_core::address;
pub use clove_crawl::photos::Photo;
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::{Mutex, PoisonError},
};

const NAME: &str = "photos.bin";
const MARK: &[u8; 8] = b"photos1\n";
const MAX: usize = 256 << 10;

fn key(url: &str) -> Option<String> {
    Some(address::clean(url)?.to_string()).filter(|k| k.len() <= u16::MAX.into())
}

/// Puts all pictures that were collected into the folder of an index. Returns how many there are.
pub fn write(all: impl Iterator<Item = (String, Photo)>, place: &Path) -> Result<usize> {
    // They can be more than fit into memory, so they go to the disk first and their places after them.
    let part = place.join("photos.part");
    let mut out = BufWriter::new(File::create(&part)?);
    out.write_all(MARK)?;
    let mut places: HashMap<String, (u64, u32)> = HashMap::new();
    let mut at = MARK.len() as u64;
    for (url, photo) in all {
        let Some(key) = key(&url) else { continue };
        let about = serde_json::to_vec(&photo)?;
        let length = 4 + about.len() + photo.jpeg.len();
        if photo.jpeg.is_empty() || length > MAX {
            continue;
        }
        out.write_all(&(about.len() as u32).to_le_bytes())?;
        out.write_all(&about)?;
        out.write_all(&photo.jpeg)?;
        places.insert(key, (at, length as u32));
        at += length as u64;
    }
    let mut sorted: Vec<_> = places.iter().collect();
    sorted.sort();
    for (key, (at, length)) in sorted {
        out.write_all(&(key.len() as u16).to_le_bytes())?;
        out.write_all(key.as_bytes())?;
        out.write_all(&at.to_le_bytes())?;
        out.write_all(&length.to_le_bytes())?;
    }
    out.write_all(&at.to_le_bytes())?;
    out.write_all(&(places.len() as u32).to_le_bytes())?;
    out.flush()?;
    out.get_ref().sync_all()?;
    drop(out);
    fs::rename(part, place.join(NAME))?;
    Ok(places.len())
}

#[derive(Default)]
pub struct Photos {
    places: HashMap<Box<str>, (u64, u32)>,
    file: Option<Mutex<File>>,
}

impl Photos {
    /// An index without pictures is fine.
    pub fn open(place: &Path) -> Result<Photos> {
        let path = place.join(NAME);
        if !path.exists() {
            return Ok(Photos::default());
        }
        let mut from = BufReader::new(File::open(path)?);
        let (mut two, mut four, mut eight) = ([0; 2], [0; 4], [0; 8]);
        from.read_exact(&mut eight)?;
        ensure!(&eight == MARK, "the file with the pictures is damaged");
        from.seek(SeekFrom::End(-12))?;
        from.read_exact(&mut eight)?;
        from.read_exact(&mut four)?;
        from.seek(SeekFrom::Start(u64::from_le_bytes(eight)))?;
        let mut places = HashMap::new();
        for _ in 0..u32::from_le_bytes(four) {
            from.read_exact(&mut two)?;
            let mut key = vec![0; u16::from_le_bytes(two).into()];
            from.read_exact(&mut key)?;
            from.read_exact(&mut eight)?;
            from.read_exact(&mut four)?;
            places.insert(String::from_utf8(key)?.into(), (u64::from_le_bytes(eight), u32::from_le_bytes(four)));
        }
        Ok(Photos { places, file: Some(Mutex::new(from.into_inner())) })
    }

    /// The picture of an article.
    pub fn get(&self, url: &str) -> Option<Photo> {
        let (at, length) = *self.places.get(url)?;
        let length = Some(length as usize).filter(|l| *l <= MAX)?;
        let mut all = vec![0; length];
        {
            let mut file = self.file.as_ref()?.lock().unwrap_or_else(PoisonError::into_inner);
            file.seek(SeekFrom::Start(at)).ok()?;
            file.read_exact(&mut all).ok()?;
        }
        let (size, rest) = all.split_first_chunk::<4>()?;
        let (about, jpeg) = rest.split_at_checked(u32::from_le_bytes(*size) as usize)?;
        Some(Photo { jpeg: jpeg.to_vec(), ..serde_json::from_slice(about).ok()? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_back_every_picture() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Photos::open(dir.path()).unwrap().get("https://a.org/x").is_none());
        let photo =
            |author: &str, jpeg| Photo { author: author.into(), licence: "CC0".into(), jpeg, ..Photo::default() };
        let all = [
            ("https://a.org/caf%C3%A9", photo("Ann", vec![1, 2, 3])),
            ("https://a.org/b", photo("Bo", vec![9; 5000])),
            ("https://a.org/none", photo("Cy", vec![])),
        ];
        assert_eq!(write(all.iter().map(|(u, p)| (u.to_string(), p.clone())), dir.path()).unwrap(), 2);
        let photos = Photos::open(dir.path()).unwrap();
        assert_eq!(photos.get("https://a.org/caf%C3%A9").as_ref(), Some(&all[0].1));
        assert_eq!(photos.get("https://a.org/b").as_ref(), Some(&all[1].1));
        assert_eq!(photos.get("https://a.org/none"), None);
        fs::write(dir.path().join(NAME), b"something else, long enough").unwrap();
        assert!(Photos::open(dir.path()).is_err());
    }
}
