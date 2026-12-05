use crate::model::DebugEvent;
use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct RotatingJsonlWriter {
    path: PathBuf,
    max_bytes: u64,
    rotations: usize,
    current_size: u64,
    file: Option<File>,
}

impl RotatingJsonlWriter {
    pub fn new(path: PathBuf, max_mb: u64, rotations: usize) -> anyhow::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let current_size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self {
            path,
            max_bytes: max_mb.saturating_mul(1024 * 1024),
            rotations: rotations.max(1),
            current_size,
            file: Some(file),
        })
    }

    pub fn write_event(&mut self, ev: &DebugEvent) {
        let Ok(line) = serde_json::to_string(ev) else {
            return;
        };
        let bytes = line.as_bytes();
        let needed = (bytes.len() + 1) as u64;

        if self.current_size + needed > self.max_bytes {
            self.rotate();
        }

        if let Some(ref mut f) = self.file {
            if f.write_all(bytes).is_ok() && f.write_all(b"\n").is_ok() {
                self.current_size += needed;
            }
        }
    }

    fn rotate(&mut self) {
        self.file.take();
        for i in (1..self.rotations).rev() {
            let src = self.rotated_path(i);
            let dst = self.rotated_path(i + 1);
            if src.exists() {
                let _ = fs::rename(&src, &dst);
            }
        }
        if self.path.exists() {
            let _ = fs::rename(&self.path, self.rotated_path(1));
        }
        self.current_size = 0;
        self.file = OpenOptions::new().create(true).append(true).open(&self.path).ok();
    }

    fn rotated_path(&self, idx: usize) -> PathBuf {
        PathBuf::from(format!("{}.{}", self.path.display(), idx))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

pub struct BoundedRing<T> {
    cap: usize,
    buf: VecDeque<T>,
}

impl<T> BoundedRing<T> {
    pub fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(1),
            buf: VecDeque::with_capacity(cap.min(2048)),
        }
    }

    pub fn push(&mut self, item: T) {
        if self.buf.len() == self.cap {
            self.buf.pop_front();
        }
        self.buf.push_back(item);
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.buf.iter()
    }

    pub fn to_vec_cloned(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.buf.iter().cloned().collect()
    }
}
