//! Per-user, replace-on-success snapshots. A snapshot accelerates startup only.
//! A verified live scan follows every restore to cover changes during downtime.
use super::*;
use sha2::{Digest, Sha256};
use std::io::{BufWriter, Read, Seek, Write as IoWrite};
use std::num::NonZeroU32;
use tempfile::NamedTempFile;
// Previous Unix snapshots folded identities and silently omitted valid
// filenames. Never publish those incomplete results, even during a refresh.
// Keep the original Windows format and filename for existing installations.
#[cfg(unix)]
const FORMAT: &str = "QuickFind2-unix";
#[cfg(not(unix))]
const FORMAT: &str = "QuickFind1";
const MAX_CACHE: u64 = 384 * 1024 * 1024;
#[derive(Clone)]
pub struct Storage(PathBuf);
impl Storage {
    pub fn user() -> R<Self> {
        Ok(Self(
            dirs::data_local_dir().ok_or("storage")?.join("QuickFind"),
        ))
    }
    pub fn inside(dir: PathBuf) -> Self {
        Self(dir)
    }
    fn target(&self) -> PathBuf {
        self.0.join("index-v1.qfi")
    }
    pub fn clear(&self) -> R<()> {
        match fs::remove_file(self.target()) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("storage"),
        }
    }
    pub fn prepare(&self, lib: &Library, stale: impl Fn() -> bool) -> R<NamedTempFile> {
        fs::create_dir_all(&self.0).map_err(|_| "storage")?;
        let mut temp = NamedTempFile::new_in(&self.0).map_err(|_| "storage")?;
        let mut digest = Sha256::new();
        {
            let mut out = BufWriter::with_capacity(128 * 1024, temp.as_file_mut());
            out.write_all(&[0; 32]).map_err(|_| "storage")?;
            let mut line = |v: &[u8]| -> R<()> {
                digest.update(v);
                digest.update(b"\n");
                out.write_all(v)
                    .and_then(|_| out.write_all(b"\n"))
                    .map_err(|_| "storage")
            };
            line(FORMAT.as_bytes())?;
            line(&serde_json::to_vec(&lib.roots).map_err(|_| "storage")?)?;
            line(&serde_json::to_vec(&lib.stats).map_err(|_| "storage")?)?;
            // Reconciliation retires IDs without renumbering live rows. A
            // recreated directory can therefore share its path with a dead ID.
            // Compact only the serialized copy. Fresh scans pay no mapping cost.
            let parents = &lib.parents;
            let mut remap = (parents.by_path.len() != parents.paths.len())
                .then(|| vec![None; parents.paths.len()]);
            let mut next = 0u32;
            for (id, p) in parents.paths.iter().enumerate() {
                if stale() {
                    return Err("stale");
                }
                if let Some(map) = &mut remap {
                    if parents.by_path.get(p).copied() != Some(id as u32) {
                        continue;
                    }
                    // One-based for a compact optional mapping (4 bytes/ID).
                    next += 1;
                    map[id] = NonZeroU32::new(next);
                }
                line(p.to_str().ok_or("storage")?.as_bytes())?;
            }
            let mut row = String::new();
            for index in [&lib.files, &lib.folders] {
                line(b"")?;
                for key in index.current_rows() {
                    if stale() {
                        return Err("stale");
                    }
                    if let Some(map) = &remap {
                        let (id, leaf) = key.split_once('/').ok_or("storage")?;
                        let old = usize::from_str_radix(id, 16).map_err(|_| "storage")?;
                        let current = map.get(old).copied().flatten().ok_or("storage")?.get() - 1;
                        row.clear();
                        write!(row, "{current:05x}/{leaf}").unwrap();
                        line(row.as_bytes())?;
                    } else {
                        line(key.as_bytes())?;
                    }
                }
            }
            out.flush().map_err(|_| "storage")?;
        }
        let f = temp.as_file_mut();
        if f.stream_position().map_err(|_| "storage")? > MAX_CACHE {
            return Err("storage");
        }
        f.rewind()
            .and_then(|_| f.write_all(&digest.finalize()))
            .and_then(|_| f.sync_all())
            .map_err(|_| "storage")?;
        Ok(temp)
    }
    pub fn publish(&self, temp: NamedTempFile) -> R<()> {
        temp.persist(self.target()).map_err(|_| "storage")?;
        Ok(())
    }
    pub fn restore(&self, stop: impl Fn() -> bool) -> R<Option<Library>> {
        let f = match fs::File::open(self.target()) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("storage"),
        };
        let mut data = Vec::new();
        f.take(MAX_CACHE + 1)
            .read_to_end(&mut data)
            .map_err(|_| "storage")?;
        if data.len() < 32
            || data.len() as u64 > MAX_CACHE
            || Sha256::digest(&data[32..])[..] != data[..32]
        {
            return Err("storage");
        }
        let mut lines = std::str::from_utf8(&data[32..])
            .map_err(|_| "storage")?
            .lines();
        match lines.next() {
            Some(FORMAT) => {}
            #[cfg(unix)]
            Some("QuickFind1") => return Err("rebuild"),
            _ => return Err("storage"),
        }
        let roots: Vec<Root> =
            serde_json::from_str(lines.next().ok_or("storage")?).map_err(|_| "storage")?;
        validate(&roots)?;
        let stats: Stats =
            serde_json::from_str(lines.next().ok_or("storage")?).map_err(|_| "storage")?;
        let mut parents = Parents::default();
        for line in lines.by_ref().take_while(|l| !l.is_empty()) {
            if stop() {
                return Err("stale");
            }
            let path = Path::new(line);
            if !roots
                .iter()
                .any(|r| path.strip_prefix(&r.path).is_ok_and(valid_relative))
                || parents.by_path.contains_key(path)
            {
                return Err("storage");
            }
            parents.intern(path)?;
        }
        let mut names = Names::default();
        for folder in [false, true] {
            for line in lines.by_ref().take_while(|l| !l.is_empty()) {
                if stop() {
                    return Err("stale");
                }
                let (parent, leaf) = parents.decode(line)?;
                let id = *parents.by_path.get(parent).ok_or("storage")?;
                if !names.push(id, leaf, folder) {
                    return Err("storage");
                }
            }
        }
        if lines.next().is_some()
            || names.stats.files != stats.files
            || names.stats.folders != stats.folders
        {
            return Err("storage");
        }
        names.stats = stats;
        drop(data);
        Library::compile(roots, parents, names, &stop).map(Some)
    }
}
