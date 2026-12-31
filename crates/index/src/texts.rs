//! The texts of the pages, in a file next to the index.
//!
//! A search looks at hundreds of pages to put them in order, but it shows the text of ten. If the
//! texts were in the index itself, every search would read megabytes of them from the disk.

use anyhow::{Context, Result, ensure};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use std::{
    fs::File,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::{Mutex, PoisonError},
};

const NAME: &str = "texts.bin";
/// Above this, the file is damaged: the crawler cuts pages off long before.
const MAX: u32 = 64 << 20;

pub struct Writer {
    /// The file, and where its end is.
    file: Mutex<(BufWriter<File>, u64)>,
}

impl Writer {
    pub fn create(folder: &Path) -> Result<Writer> {
        Ok(Writer { file: Mutex::new((BufWriter::new(File::create(folder.join(NAME))?), 0)) })
    }

    /// Goes on after the texts that are there. Programs that have the file open can still read those.
    pub fn append(folder: &Path) -> Result<Writer> {
        let file = File::options().append(true).open(folder.join(NAME))?;
        let end = file.metadata()?.len();
        Ok(Writer { file: Mutex::new((BufWriter::new(file), end)) })
    }

    /// Returns the place of the text, for `Texts::read`.
    pub fn add(&self, text: &str) -> Result<u64> {
        // Slow, so it happens before the lock.
        let mut packed = DeflateEncoder::new(Vec::new(), Compression::default());
        packed.write_all(text.as_bytes())?;
        let packed = packed.finish()?;
        let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        let at = file.1;
        file.0.write_all(&(packed.len() as u32).to_le_bytes())?;
        file.0.write_all(&packed)?;
        file.1 += 4 + packed.len() as u64;
        Ok(at)
    }

    pub fn finish(self) -> Result<()> {
        let (mut file, _) = self.file.into_inner().unwrap_or_else(PoisonError::into_inner);
        file.flush()?;
        Ok(file.get_ref().sync_all()?)
    }
}

pub struct Texts {
    file: Mutex<File>,
}

impl Texts {
    pub fn open(folder: &Path) -> Result<Texts> {
        let file = File::open(folder.join(NAME)).context("the index is from an older version. Build it again")?;
        Ok(Texts { file: Mutex::new(file) })
    }

    pub fn read(&self, at: u64) -> Result<String> {
        let mut packed = Vec::new();
        {
            let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
            file.seek(SeekFrom::Start(at))?;
            let mut length = [0; 4];
            file.read_exact(&mut length)?;
            let length = u32::from_le_bytes(length);
            ensure!(length <= MAX, "the file with the texts is damaged");
            packed.resize(length as usize, 0);
            file.read_exact(&mut packed)?;
        }
        let mut text = String::new();
        DeflateDecoder::new(&packed[..]).take(u64::from(MAX)).read_to_string(&mut text)?;
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_back_every_text() {
        let dir = tempfile::tempdir().unwrap();
        let texts = ["clove ".repeat(9000), String::new(), "Nelke 東京 é".to_string()];
        let writer = Writer::create(dir.path()).unwrap();
        let places: Vec<u64> = texts.iter().map(|t| writer.add(t).unwrap()).collect();
        writer.finish().unwrap();
        let file = Texts::open(dir.path()).unwrap();
        for (at, text) in places.iter().zip(&texts).rev() {
            assert_eq!(file.read(*at).unwrap(), *text);
        }
        assert!(file.read(1 << 40).is_err());
        let more = Writer::append(dir.path()).unwrap();
        let at = more.add("later").unwrap();
        more.finish().unwrap();
        assert_eq!((file.read(at).unwrap(), file.read(places[2]).unwrap()), ("later".to_string(), texts[2].clone()));
    }
}
