use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FilePart {
    #[serde(rename = "msgId")]
    pub msg_id: i64,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<PartChatRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dono: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PartChatRef {
    #[serde(rename = "type")]
    pub chat_type: String, // self | channel | group
    pub id: i64,
    #[serde(default)]
    pub hash: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfsNode {
    pub path: String,
    #[serde(rename = "type")]
    pub kind: String, // dir | file
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub mtime: i64,
    #[serde(default)]
    pub ctime: i64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<FilePart>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IndexMeta {
    #[serde(default)]
    pub sync: serde_json::Value,
    #[serde(default)]
    pub pastas: serde_json::Value,
    #[serde(default, rename = "pastasMigradas")]
    pub pastas_migradas: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexSnapshot {
    pub app: String,
    pub version: u32,
    pub rev: u64,
    #[serde(rename = "savedAt")]
    pub saved_at: i64,
    pub nodes: Vec<VfsNode>,
    #[serde(default)]
    pub meta: IndexMeta,
}

#[derive(Debug, thiserror::Error)]
pub enum FsError {
    #[error("ENOENT")]
    NotFound,
    #[error("EEXIST")]
    AlreadyExists,
    #[error("EISDIR")]
    IsDir,
    #[error("ENOTDIR")]
    NotDir,
    #[error("EPERM")]
    PermissionDenied,
    #[error("EINVAL")]
    InvalidInput,
}

pub fn norm_path(raw: &str) -> String {
    let s = raw.replace('\\', "/");
    let mut stack: Vec<&str> = Vec::new();
    for seg in s.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            other => stack.push(other),
        }
    }
    if stack.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", stack.join("/"))
    }
}

pub fn key_of(p: &str) -> String {
    norm_path(p).to_lowercase()
}

pub fn parent_of(p: &str) -> String {
    let n = norm_path(p);
    if n == "/" {
        return "/".to_string();
    }
    match n.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(idx) => n[..idx].to_string(),
    }
}

pub fn tag_part(pt: &FilePart) -> String {
    match &pt.chat {
        None => format!("tdc:{}", pt.msg_id),
        Some(c) => {
            let pref = match c.chat_type.as_str() {
                "self" => "self".to_string(),
                "channel" => format!("c{}", c.id),
                "group" => format!("g{}", c.id),
                _ => format!("u{}", c.id),
            };
            format!("{pref}:{}", pt.msg_id)
        }
    }
}

pub struct IndexStore {
    pub rev: u64,
    pub nodes: HashMap<String, VfsNode>,
    pub children: HashMap<String, HashSet<String>>,
    pub meta: IndexMeta,
}

impl IndexStore {
    pub fn empty() -> Self {
        let now = chrono::Utc::now().timestamp_millis();
        let mut nodes = HashMap::new();
        nodes.insert(
            "/".to_string(),
            VfsNode {
                path: "/".to_string(),
                kind: "dir".to_string(),
                size: 0,
                mtime: now,
                ctime: now,
                parts: Vec::new(),
            },
        );
        let mut children = HashMap::new();
        children.insert("/".to_string(), HashSet::new());
        Self {
            rev: 0,
            nodes,
            children,
            meta: IndexMeta::default(),
        }
    }

    pub fn from_snapshot(snap: IndexSnapshot) -> Self {
        let mut store = Self::empty();
        store.rev = snap.rev;
        store.meta = snap.meta;
        let mut sorted = snap.nodes;
        sorted.sort_by_key(|n| n.path.len());
        for nd in sorted {
            let k = key_of(&nd.path);
            if k == "/" {
                store.nodes.insert(k, nd);
                continue;
            }
            let parent = parent_of(&nd.path);
            let _ = store.mkdirp(&parent);
            let pk = key_of(&parent);
            store.children.entry(pk).or_default().insert(k.clone());
            if nd.kind == "dir" {
                store.children.entry(k.clone()).or_default();
            }
            store.nodes.insert(k, nd);
        }
        store
    }

    pub fn to_snapshot(&self) -> IndexSnapshot {
        let mut nodes: Vec<_> = self.nodes.values().cloned().collect();
        nodes.sort_by(|a, b| a.path.cmp(&b.path));
        IndexSnapshot {
            app: "xerife-teledisco".to_string(),
            version: 1,
            rev: self.rev,
            saved_at: chrono::Utc::now().timestamp_millis(),
            nodes,
            meta: self.meta.clone(),
        }
    }

    pub fn get(&self, p: &str) -> Option<&VfsNode> {
        self.nodes.get(&key_of(p))
    }

    pub fn list_dir(&self, p: &str) -> Result<Vec<VfsNode>, FsError> {
        let k = key_of(p);
        let nd = self.nodes.get(&k).ok_or(FsError::NotFound)?;
        if nd.kind != "dir" {
            return Err(FsError::NotDir);
        }
        let mut out = Vec::new();
        if let Some(ch) = self.children.get(&k) {
            for ck in ch {
                if let Some(child) = self.nodes.get(ck) {
                    out.push(child.clone());
                }
            }
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    pub fn mkdirp(&mut self, p: &str) -> Result<(), FsError> {
        let n = norm_path(p);
        if n == "/" {
            return Ok(());
        }
        let mut cur = String::new();
        for seg in n.trim_start_matches('/').split('/') {
            cur.push('/');
            cur.push_str(seg);
            let k = key_of(&cur);
            if let Some(existing) = self.nodes.get(&k) {
                if existing.kind != "dir" {
                    return Err(FsError::NotDir);
                }
                continue;
            }
            let now = chrono::Utc::now().timestamp_millis();
            let pk = key_of(&parent_of(&cur));
            self.nodes.insert(
                k.clone(),
                VfsNode {
                    path: cur.clone(),
                    kind: "dir".to_string(),
                    size: 0,
                    mtime: now,
                    ctime: now,
                    parts: Vec::new(),
                },
            );
            self.children.entry(pk).or_default().insert(k.clone());
            self.children.entry(k).or_default();
            self.rev += 1;
        }
        Ok(())
    }

    pub fn mkdir(&mut self, p: &str) -> Result<(), FsError> {
        let n = norm_path(p);
        let k = key_of(&n);
        if self.nodes.contains_key(&k) {
            return Err(FsError::AlreadyExists);
        }
        let pk = key_of(&parent_of(&n));
        match self.nodes.get(&pk) {
            None => return Err(FsError::NotFound),
            Some(parent) if parent.kind != "dir" => return Err(FsError::NotDir),
            _ => {}
        }
        let now = chrono::Utc::now().timestamp_millis();
        self.nodes.insert(
            k.clone(),
            VfsNode {
                path: n,
                kind: "dir".to_string(),
                size: 0,
                mtime: now,
                ctime: now,
                parts: Vec::new(),
            },
        );
        self.children.entry(pk).or_default().insert(k.clone());
        self.children.entry(k).or_default();
        self.rev += 1;
        Ok(())
    }

    pub fn put_file(&mut self, p: &str, size: u64, parts: Vec<FilePart>) -> Result<Vec<FilePart>, FsError> {
        let n = norm_path(p);
        let k = key_of(&n);
        let pk = key_of(&parent_of(&n));
        match self.nodes.get(&pk) {
            None => return Err(FsError::NotFound),
            Some(parent) if parent.kind != "dir" => return Err(FsError::NotDir),
            _ => {}
        }
        let now = chrono::Utc::now().timestamp_millis();
        let mut old_parts = Vec::new();
        let (path_keep, ctime_keep) = if let Some(existing) = self.nodes.get(&k) {
            if existing.kind == "dir" {
                return Err(FsError::IsDir);
            }
            old_parts = existing.parts.clone();
            (existing.path.clone(), existing.ctime)
        } else {
            (n, now)
        };

        self.nodes.insert(
            k.clone(),
            VfsNode {
                path: path_keep,
                kind: "file".to_string(),
                size,
                mtime: now,
                ctime: ctime_keep,
                parts,
            },
        );
        self.children.entry(pk).or_default().insert(k);
        self.rev += 1;
        Ok(old_parts)
    }

    pub fn remove(&mut self, p: &str) -> Result<Vec<FilePart>, FsError> {
        let k = key_of(p);
        if k == "/" {
            return Err(FsError::PermissionDenied);
        }
        if !self.nodes.contains_key(&k) {
            return Err(FsError::NotFound);
        }
        let mut collected = Vec::new();
        let mut stack = vec![k.clone()];
        let mut to_remove = Vec::new();
        while let Some(cur) = stack.pop() {
            to_remove.push(cur.clone());
            if let Some(ch) = self.children.get(&cur) {
                for c in ch {
                    stack.push(c.clone());
                }
            }
        }
        let pk = key_of(&parent_of(p));
        if let Some(p_ch) = self.children.get_mut(&pk) {
            p_ch.remove(&k);
        }
        for rem in to_remove {
            self.children.remove(&rem);
            if let Some(nd) = self.nodes.remove(&rem) {
                if nd.kind == "file" {
                    collected.extend(nd.parts);
                }
            }
        }
        self.rev += 1;
        Ok(collected)
    }

    pub fn used_tags(&self) -> HashSet<String> {
        let mut set = HashSet::new();
        for nd in self.nodes.values() {
            if nd.kind == "file" {
                for pt in &nd.parts {
                    set.insert(tag_part(pt));
                }
            }
        }
        set
    }

    pub fn stats(&self) -> (usize, usize, u64) {
        let mut files = 0usize;
        let mut dirs = 0usize;
        let mut bytes = 0u64;
        for (k, nd) in &self.nodes {
            if k == "/" {
                continue;
            }
            if nd.kind == "dir" {
                dirs += 1;
            } else {
                files += 1;
                bytes += nd.size;
            }
        }
        (files, dirs, bytes)
    }
}

/// Three-way merge matching src/sync.js mesclarIndices for multi-PC TeleDisco synchronization.
pub fn three_way_merge(base: &IndexSnapshot, local: &IndexSnapshot, remote: &IndexSnapshot) -> IndexSnapshot {
    let sig = |n: &VfsNode| -> String {
        if n.kind == "dir" {
            "d".to_string()
        } else {
            serde_json::to_string(&(&n.size, &n.parts, &n.mtime)).unwrap_or_default()
        }
    };

    let map_nodes = |s: &IndexSnapshot| -> HashMap<String, VfsNode> {
        s.nodes
            .iter()
            .filter(|n| key_of(&n.path) != "/")
            .map(|n| (key_of(&n.path), n.clone()))
            .collect()
    };

    let b = map_nodes(base);
    let l = map_nodes(local);
    let r = map_nodes(remote);

    let mut all_keys: BTreeMap<String, ()> = BTreeMap::new();
    for k in l.keys().chain(r.keys()) {
        all_keys.insert(k.clone(), ());
    }

    let mut merged = Vec::new();
    if let Some(root) = local.nodes.iter().find(|n| key_of(&n.path) == "/") {
        merged.push(root.clone());
    }

    for k in all_keys.keys() {
        let ln = l.get(k);
        let rn = r.get(k);
        let bn = b.get(k);

        let chosen: Option<VfsNode> = match (ln, rn) {
            (Some(lv), Some(rv)) => {
                let sl = sig(lv);
                let sr = sig(rv);
                if sl == sr {
                    Some(lv.clone())
                } else if let Some(bv) = bn {
                    let sb = sig(bv);
                    if sl == sb {
                        Some(rv.clone())
                    } else if sr == sb {
                        Some(lv.clone())
                    } else if rv.mtime > lv.mtime {
                        Some(rv.clone())
                    } else {
                        Some(lv.clone())
                    }
                } else if rv.mtime > lv.mtime {
                    Some(rv.clone())
                } else {
                    Some(lv.clone())
                }
            }
            (Some(lv), None) => {
                if let Some(bv) = bn {
                    if sig(lv) == sig(bv) {
                        None
                    } else {
                        Some(lv.clone())
                    }
                } else {
                    Some(lv.clone())
                }
            }
            (None, Some(rv)) => {
                if let Some(bv) = bn {
                    if sig(rv) == sig(bv) {
                        None
                    } else {
                        Some(rv.clone())
                    }
                } else {
                    Some(rv.clone())
                }
            }
            (None, None) => None,
        };

        if let Some(node) = chosen {
            merged.push(node);
        }
    }

    IndexSnapshot {
        app: "xerife-teledisco".to_string(),
        version: 1,
        rev: local.rev.max(remote.rev) + 1,
        saved_at: chrono::Utc::now().timestamp_millis(),
        nodes: merged,
        meta: local.meta.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_way_merge_resolves_deletion_and_conflict() {
        let n_keep = VfsNode {
            path: "/A.txt".into(),
            kind: "file".into(),
            size: 10,
            mtime: 100,
            ctime: 100,
            parts: vec![],
        };
        let n_del = VfsNode {
            path: "/Apagar.txt".into(),
            kind: "file".into(),
            size: 20,
            mtime: 100,
            ctime: 100,
            parts: vec![],
        };

        let base = IndexSnapshot {
            app: "xerife-teledisco".into(),
            version: 1,
            rev: 1,
            saved_at: 1,
            nodes: vec![n_keep.clone(), n_del.clone()],
            meta: IndexMeta::default(),
        };
        let local = IndexSnapshot {
            app: "xerife-teledisco".into(),
            version: 1,
            rev: 2,
            saved_at: 2,
            nodes: vec![n_keep.clone(), n_del], // unchanged local
            meta: IndexMeta::default(),
        };
        let remote = IndexSnapshot {
            app: "xerife-teledisco".into(),
            version: 1,
            rev: 2,
            saved_at: 2,
            nodes: vec![n_keep], // remote deleted /Apagar.txt
            meta: IndexMeta::default(),
        };

        let merged = three_way_merge(&base, &local, &remote);
        assert!(merged.nodes.iter().all(|n| n.path != "/Apagar.txt"));
    }
}
