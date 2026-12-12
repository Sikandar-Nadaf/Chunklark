use crate::playlist::Plan;
use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

pub struct Cache {
    folder: PathBuf,
    _lock: File,
}
impl Cache {
    pub fn open(root: &Path, source: &str, plan: &Plan) -> Result<Self> {
        let mut hash = Sha256::new();
        hash.update(source);
        for url in &plan.parts {
            hash.update([0]);
            hash.update(url.as_str())
        }
        let folder = root.join(".parts").join(format!("{:x}", hash.finalize()));
        fs::create_dir_all(&folder)?;
        let lock = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(folder.join("lock"))?;
        lock.try_lock().context("Download already active")?;
        Ok(Self {
            folder,
            _lock: lock,
        })
    }
    fn path(&self, i: usize) -> PathBuf {
        self.folder.join(i.to_string())
    }
    pub fn has(&self, i: usize) -> bool {
        self.path(i).is_file()
    }
    pub fn store(&self, i: usize, data: &[u8]) -> Result<()> {
        let tmp = self.path(i).with_extension("tmp");
        fs::write(&tmp, data)?;
        fs::rename(tmp, self.path(i))?;
        Ok(())
    }
    pub fn finish(
        &self,
        root: &Path,
        stem: &str,
        ext: &str,
        total: usize,
        skipped: &std::collections::HashSet<usize>,
        convert: impl FnOnce(&Path, &Path) -> Result<()>,
    ) -> Result<PathBuf> {
        let raw = self.folder.join("assembled");
        let temp = self.folder.join(format!("converted.{ext}"));
        let mut file = File::create(&raw)?;
        for i in 0..total {
            if skipped.contains(&i) {
                continue;
            }
            io::copy(&mut File::open(self.path(i))?, &mut file)?;
        }
        drop(file);
        let result = convert(&raw, &temp);
        let _ = fs::remove_file(raw);
        result?;
        let path = publish(&temp, root, stem, ext)?;
        if skipped.is_empty() {
            for i in 0..total {
                let _ = fs::remove_file(self.path(i));
            }
        }
        Ok(path)
    }
}

// Linking publishes complete files atomically without overwriting existing ones.
pub fn publish(temp: &Path, root: &Path, stem: &str, ext: &str) -> Result<PathBuf> {
    publish_file(temp, root, &format!("{stem}.{ext}"))
}

pub fn valid_name(name: &str) -> bool {
    let device = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !name.is_empty()
        && name.encode_utf16().count() <= 240
        && !name.ends_with(['.', ' '])
        && !name.chars().any(|c| {
            c.is_control()
                || "<>:\"/\\|?*".contains(c)
                || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        && !matches!(
            device.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !(device
            .strip_prefix("COM")
            .or_else(|| device.strip_prefix("LPT"))
            .is_some_and(|suffix| {
                matches!(
                    suffix,
                    "0" | "1"
                        | "2"
                        | "3"
                        | "4"
                        | "5"
                        | "6"
                        | "7"
                        | "8"
                        | "9"
                        | "\u{b9}"
                        | "\u{b2}"
                        | "\u{b3}"
                )
            }))
}

pub fn publish_file(temp: &Path, root: &Path, name: &str) -> Result<PathBuf> {
    anyhow::ensure!(valid_name(name), "Invalid filename");
    let stem = Path::new(name)
        .file_stem()
        .context("Invalid filename")?
        .to_string_lossy();
    let suffix = &name[stem.len()..];
    for n in 0..100000 {
        let file = if n == 0 {
            name.to_owned()
        } else {
            format!("{stem} ({n}){suffix}")
        };
        let path = root.join(file);
        match fs::hard_link(temp, &path) {
            Ok(()) => {
                let _ = fs::remove_file(temp);
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    anyhow::bail!("No free filename")
}
