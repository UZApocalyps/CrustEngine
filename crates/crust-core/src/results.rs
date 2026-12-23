//! Stockage abstrait des résultats de scan : en RAM, puis sur disque au-delà d'un seuil.
//!
//! Les résultats sont des enregistrements de taille fixe, accessibles par page.

use crate::{Error, Result};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct DiskFile {
    file: Mutex<File>,
    path: PathBuf,
}

impl Drop for DiskFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

enum Backing {
    Ram(Vec<u8>),
    Disk(DiskFile),
}

/// Suite d'enregistrements de taille fixe, en RAM ou dans un fichier temporaire
/// (supprimé à la destruction).
pub struct ResultStore {
    record_len: usize,
    count: u64,
    /// Au-delà de ce nombre d'enregistrements, passage sur disque.
    threshold: u64,
    temp_dir: PathBuf,
    backing: Backing,
}

impl ResultStore {
    pub fn new(record_len: usize, threshold: u64, temp_dir: Option<&Path>) -> Self {
        Self {
            record_len: record_len.max(1),
            count: 0,
            threshold,
            temp_dir: temp_dir.map_or_else(std::env::temp_dir, Path::to_path_buf),
            backing: Backing::Ram(Vec::new()),
        }
    }

    pub fn record_len(&self) -> usize {
        self.record_len
    }

    /// Nombre d'enregistrements.
    pub fn count(&self) -> u64 {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    pub fn is_on_disk(&self) -> bool {
        matches!(self.backing, Backing::Disk(_))
    }

    /// Ajoute des enregistrements (`data.len()` multiple de `record_len`).
    pub fn append(&mut self, data: &[u8]) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        debug_assert_eq!(data.len() % self.record_len, 0);
        let added = (data.len() / self.record_len) as u64;
        if matches!(self.backing, Backing::Ram(_)) && self.count + added > self.threshold {
            self.spill()?;
        }
        match &mut self.backing {
            Backing::Ram(v) => v.extend_from_slice(data),
            Backing::Disk(d) => {
                let mut f = d.file.lock().map_err(|_| Error::Unsupported)?;
                f.seek(SeekFrom::End(0))?;
                f.write_all(data)?;
            }
        }
        self.count += added;
        Ok(())
    }

    fn spill(&mut self) -> Result<()> {
        let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = self
            .temp_dir
            .join(format!("crust-scan-{}-{n}.tmp", std::process::id()));
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)?;
        if let Backing::Ram(v) = &self.backing {
            file.write_all(v)?;
        }
        self.backing = Backing::Disk(DiskFile {
            file: Mutex::new(file),
            path,
        });
        Ok(())
    }

    /// Lit jusqu'à `len` enregistrements à partir de `offset` (octets bruts concaténés).
    pub fn page(&self, offset: u64, len: u64) -> Result<Vec<u8>> {
        if offset >= self.count {
            return Ok(Vec::new());
        }
        let n = len.min(self.count - offset) as usize;
        let rl = self.record_len;
        let start = offset as usize * rl;
        match &self.backing {
            Backing::Ram(v) => Ok(v[start..start + n * rl].to_vec()),
            Backing::Disk(d) => {
                let mut f = d.file.lock().map_err(|_| Error::Unsupported)?;
                f.seek(SeekFrom::Start(offset * rl as u64))?;
                let mut buf = vec![0u8; n * rl];
                f.read_exact(&mut buf)?;
                Ok(buf)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recs(from: u8, n: u8) -> Vec<u8> {
        (from..from + n).flat_map(|i| [i, i, i]).collect()
    }

    #[test]
    fn ram_paging() {
        let mut s = ResultStore::new(3, 100, None);
        s.append(&recs(0, 10)).unwrap();
        assert_eq!(s.count(), 10);
        assert!(!s.is_on_disk());
        assert_eq!(s.page(2, 2).unwrap(), vec![2, 2, 2, 3, 3, 3]);
        assert_eq!(s.page(9, 5).unwrap(), vec![9, 9, 9]);
        assert!(s.page(10, 5).unwrap().is_empty());
    }

    #[test]
    fn spills_to_disk_and_cleans_up() {
        let dir = std::env::temp_dir().join(format!("crust-results-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = ResultStore::new(3, 8, Some(&dir));
        s.append(&recs(0, 5)).unwrap();
        assert!(!s.is_on_disk());
        s.append(&recs(5, 5)).unwrap();
        assert!(s.is_on_disk());
        s.append(&recs(10, 5)).unwrap();
        assert_eq!(s.count(), 15);
        assert_eq!(s.page(0, 1).unwrap(), vec![0, 0, 0]);
        assert_eq!(s.page(13, 10).unwrap(), vec![13, 13, 13, 14, 14, 14]);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        drop(s);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir(&dir);
    }
}
