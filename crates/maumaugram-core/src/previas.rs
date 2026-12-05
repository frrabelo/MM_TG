use parking_lot::Mutex;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Persistent LRU preview/chunk cache matching src/previas.js semantics,
/// now supporting dynamic limit aligned with user cacheSizeGB setting.
pub struct PreviasLru {
    dir: PathBuf,
    limit_bytes: Mutex<u64>,
    state: Mutex<LruState>,
}

struct LruState {
    total_bytes: u64,
    items: HashMap<String, (u64, u128)>, // filename -> (size, last_used_ms)
}

impl PreviasLru {
    pub fn open(dir: PathBuf, limit_bytes: u64) -> anyhow::Result<Self> {
        fs::create_dir_all(&dir)?;
        let mut total = 0u64;
        let mut items = HashMap::new();

        for entry in fs::read_dir(&dir)? {
            let Ok(e) = entry else { continue };
            let path = e.path();
            if !path.is_file() {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".bin") {
                let _ = fs::remove_file(&path);
                continue;
            }
            if let Ok(meta) = e.metadata() {
                let sz = meta.len();
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                total += sz;
                items.insert(name, (sz, mtime));
            }
        }

        Ok(Self {
            dir,
            limit_bytes: Mutex::new(limit_bytes.max(64 * 1024 * 1024)),
            state: Mutex::new(LruState { total_bytes: total, items }),
        })
    }

    pub fn key_filename(part_key: &str, offset: u64) -> String {
        let mut hasher = Sha1::new();
        hasher.update(format!("{part_key}@{offset}").as_bytes());
        format!("{}.bin", hex::encode(hasher.finalize()))
    }

    pub fn set_limit_bytes(&self, limit: u64) {
        *self.limit_bytes.lock() = limit.max(64 * 1024 * 1024);
        self.prune_if_needed();
    }

    pub fn read(&self, part_key: &str, offset: u64) -> Option<Vec<u8>> {
        let fname = Self::key_filename(part_key, offset);
        let exists = {
            let mut st = self.state.lock();
            if let Some(entry) = st.items.get_mut(&fname) {
                entry.1 = now_ms();
                true
            } else {
                false
            }
        };
        if !exists {
            return None;
        }
        let path = self.dir.join(&fname);
        match fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(_) => {
                let mut st = self.state.lock();
                if let Some((sz, _)) = st.items.remove(&fname) {
                    st.total_bytes = st.total_bytes.saturating_sub(sz);
                }
                None
            }
        }
    }

    pub fn write(&self, part_key: &str, offset: u64, data: &[u8]) -> anyhow::Result<()> {
        let fname = Self::key_filename(part_key, offset);
        {
            let st = self.state.lock();
            if st.items.contains_key(&fname) {
                return Ok(());
            }
        }
        let final_path = self.dir.join(&fname);
        let tmp_path = self.dir.join(format!("{fname}.tmp"));
        fs::write(&tmp_path, data)?;
        fs::rename(&tmp_path, &final_path)?;

        let sz = data.len() as u64;
        {
            let mut st = self.state.lock();
            st.items.insert(fname, (sz, now_ms()));
            st.total_bytes += sz;
        }
        self.prune_if_needed();
        Ok(())
    }

    fn prune_if_needed(&self) {
        let limit = *self.limit_bytes.lock();
        let target = (limit as f64 * 0.85) as u64;
        let mut st = self.state.lock();
        if st.total_bytes <= limit {
            return;
        }
        let mut vec: Vec<(String, u64, u128)> = st
            .items
            .iter()
            .map(|(k, (sz, ts))| (k.clone(), *sz, *ts))
            .collect();
        vec.sort_by_key(|x| x.2);

        for (fname, sz, _) in vec {
            if st.total_bytes <= target {
                break;
            }
            let _ = fs::remove_file(Path::new(&self.dir).join(&fname));
            st.items.remove(&fname);
            st.total_bytes = st.total_bytes.saturating_sub(sz);
        }
    }

    pub fn clear(&self) -> usize {
        let mut st = self.state.lock();
        let count = st.items.len();
        for fname in st.items.keys() {
            let _ = fs::remove_file(self.dir.join(fname));
        }
        st.items.clear();
        st.total_bytes = 0;
        count
    }

    pub fn info(&self) -> (usize, u64, u64) {
        let st = self.state.lock();
        let lim = *self.limit_bytes.lock();
        (st.items.len(), st.total_bytes, lim)
    }
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}
