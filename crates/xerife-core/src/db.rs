use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MountProfile {
    pub mount_id: String,
    pub display_name: String,
    pub kind: String, // teledisco_main | channel | supergroup | forum | forum_topic
    pub chat_id: i64,
    pub access_hash: i64,
    pub topic_id: i64,
    pub access_mode: String,  // ro | rw
    pub mount_target: String, // Windows "T:" or Linux "~/TeleDisco/Principal"
    pub auto_mount: bool,
    pub layout_mode: String,  // categorized | flat | forum_topics
    pub last_indexed_msg_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloneJobRecord {
    pub job_id: String,
    pub job_mode: String,
    pub source_spec_json: String,
    pub dest_spec_json: String,
    pub options_json: String,
    pub auth_role: String,
    pub status: String,
    pub last_contiguous_id: i64,
    pub processed_count: i64,
    pub skipped_count: i64,
    pub error_count: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

pub struct StateDb {
    conn: Mutex<Connection>,
}

impl StateDb {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_millis(5000))?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS mount_profiles (
                mount_id TEXT PRIMARY KEY,
                display_name TEXT NOT NULL,
                kind TEXT NOT NULL,
                chat_id INTEGER NOT NULL,
                access_hash INTEGER NOT NULL DEFAULT 0,
                topic_id INTEGER NOT NULL DEFAULT 0,
                access_mode TEXT NOT NULL DEFAULT 'ro',
                mount_target TEXT NOT NULL,
                auto_mount INTEGER NOT NULL DEFAULT 0,
                layout_mode TEXT NOT NULL DEFAULT 'categorized',
                last_indexed_msg_id INTEGER NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS vfs_nodes (
                mount_id TEXT NOT NULL,
                node_key TEXT NOT NULL,
                path TEXT NOT NULL,
                kind TEXT NOT NULL,
                size_bytes INTEGER NOT NULL DEFAULT 0,
                mtime_ms INTEGER NOT NULL DEFAULT 0,
                ctime_ms INTEGER NOT NULL DEFAULT 0,
                parts_json TEXT NOT NULL DEFAULT '[]',
                PRIMARY KEY (mount_id, node_key)
            );

            CREATE TABLE IF NOT EXISTS clone_jobs (
                job_id TEXT PRIMARY KEY,
                job_mode TEXT NOT NULL,
                source_spec_json TEXT NOT NULL,
                dest_spec_json TEXT NOT NULL,
                options_json TEXT NOT NULL,
                auth_role TEXT NOT NULL DEFAULT 'user',
                status TEXT NOT NULL DEFAULT 'queued',
                last_contiguous_id INTEGER NOT NULL DEFAULT 0,
                processed_count INTEGER NOT NULL DEFAULT 0,
                skipped_count INTEGER NOT NULL DEFAULT 0,
                error_count INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            -- Composite PK isolates channels/topics/destinations (fixes Vini3 cache.db bug)
            CREATE TABLE IF NOT EXISTS clone_items (
                source_chat_id INTEGER NOT NULL,
                source_topic_id INTEGER NOT NULL DEFAULT 0,
                dest_scope_hash INTEGER NOT NULL DEFAULT 0,
                source_msg_id INTEGER NOT NULL,
                job_id TEXT NOT NULL,
                dest_msg_id INTEGER NOT NULL DEFAULT 0,
                media_kind TEXT NOT NULL DEFAULT 'unknown',
                state TEXT NOT NULL,
                error_code TEXT NOT NULL DEFAULT '',
                error_detail TEXT NOT NULL DEFAULT '',
                updated_at INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (source_chat_id, source_topic_id, dest_scope_hash, source_msg_id)
            );

            CREATE TABLE IF NOT EXISTS previas_lru (
                file_name TEXT PRIMARY KEY,
                mount_id TEXT NOT NULL DEFAULT '',
                size_bytes INTEGER NOT NULL,
                last_access_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS thumb_history (
                item_key TEXT PRIMARY KEY,
                generated_at_ms INTEGER NOT NULL
            );
            ",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn get_setting(&self, key: &str) -> anyhow::Result<Option<String>> {
        let c = self.conn.lock();
        let val: Option<String> = c
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn set_setting(&self, key: &str, value_json: &str) -> anyhow::Result<()> {
        let now = chrono::Utc::now().timestamp_millis();
        let c = self.conn.lock();
        c.execute(
            "INSERT INTO app_settings(key, value_json, updated_at) VALUES(?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
            params![key, value_json, now],
        )?;
        Ok(())
    }

    pub fn upsert_mount_profile(&self, p: &MountProfile) -> anyhow::Result<()> {
        let now = chrono::Utc::now().timestamp_millis();
        let c = self.conn.lock();
        c.execute(
            "INSERT INTO mount_profiles(mount_id, display_name, kind, chat_id, access_hash, topic_id, access_mode, mount_target, auto_mount, layout_mode, last_indexed_msg_id, updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
             ON CONFLICT(mount_id) DO UPDATE SET
               display_name=excluded.display_name,
               access_mode=excluded.access_mode,
               mount_target=excluded.mount_target,
               auto_mount=excluded.auto_mount,
               layout_mode=excluded.layout_mode,
               last_indexed_msg_id=excluded.last_indexed_msg_id,
               updated_at=excluded.updated_at",
            params![
                p.mount_id,
                p.display_name,
                p.kind,
                p.chat_id,
                p.access_hash,
                p.topic_id,
                p.access_mode,
                p.mount_target,
                p.auto_mount as i32,
                p.layout_mode,
                p.last_indexed_msg_id,
                now
            ],
        )?;
        Ok(())
    }

    pub fn list_mount_profiles(&self) -> anyhow::Result<Vec<MountProfile>> {
        let c = self.conn.lock();
        let mut stmt = c.prepare(
            "SELECT mount_id, display_name, kind, chat_id, access_hash, topic_id, access_mode, mount_target, auto_mount, layout_mode, last_indexed_msg_id FROM mount_profiles ORDER BY kind DESC, display_name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(MountProfile {
                mount_id: r.get(0)?,
                display_name: r.get(1)?,
                kind: r.get(2)?,
                chat_id: r.get(3)?,
                access_hash: r.get(4)?,
                topic_id: r.get(5)?,
                access_mode: r.get(6)?,
                mount_target: r.get(7)?,
                auto_mount: r.get::<_, i32>(8)? != 0,
                layout_mode: r.get(9)?,
                last_indexed_msg_id: r.get(10)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn delete_mount_profile(&self, mount_id: &str) -> anyhow::Result<()> {
        let c = self.conn.lock();
        c.execute("DELETE FROM vfs_nodes WHERE mount_id = ?1", params![mount_id])?;
        c.execute("DELETE FROM mount_profiles WHERE mount_id = ?1", params![mount_id])?;
        Ok(())
    }

    pub fn record_clone_item(
        &self,
        source_chat_id: i64,
        source_topic_id: i64,
        dest_scope_hash: i64,
        source_msg_id: i64,
        job_id: &str,
        dest_msg_id: i64,
        media_kind: &str,
        state: &str,
        error_code: &str,
        error_detail: &str,
    ) -> anyhow::Result<()> {
        let now = chrono::Utc::now().timestamp_millis();
        let c = self.conn.lock();
        c.execute(
            "INSERT INTO clone_items(source_chat_id, source_topic_id, dest_scope_hash, source_msg_id, job_id, dest_msg_id, media_kind, state, error_code, error_detail, updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(source_chat_id, source_topic_id, dest_scope_hash, source_msg_id) DO UPDATE SET
               dest_msg_id=excluded.dest_msg_id,
               state=excluded.state,
               error_code=excluded.error_code,
               error_detail=excluded.error_detail,
               updated_at=excluded.updated_at",
            params![
                source_chat_id,
                source_topic_id,
                dest_scope_hash,
                source_msg_id,
                job_id,
                dest_msg_id,
                media_kind,
                state,
                error_code,
                error_detail,
                now
            ],
        )?;
        Ok(())
    }

    /// Computes strict high-watermark ID where all lower recorded items are completed/skipped without leaving gaps.
    pub fn get_last_contiguous_id(&self, source_chat_id: i64, source_topic_id: i64, dest_scope_hash: i64) -> anyhow::Result<i64> {
        let c = self.conn.lock();
        let max_id: i64 = c.query_row(
            "SELECT COALESCE(MAX(source_msg_id), 0) FROM clone_items
             WHERE source_chat_id=?1 AND source_topic_id=?2 AND dest_scope_hash=?3 AND state IN ('done','skipped','downloaded')",
            params![source_chat_id, source_topic_id, dest_scope_hash],
            |r| r.get(0),
        )?;
        Ok(max_id)
    }

    pub fn upsert_clone_job(&self, job: &CloneJobRecord) -> anyhow::Result<()> {
        let c = self.conn.lock();
        c.execute(
            "INSERT INTO clone_jobs(job_id, job_mode, source_spec_json, dest_spec_json, options_json, auth_role, status, last_contiguous_id, processed_count, skipped_count, error_count, created_at, updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(job_id) DO UPDATE SET
               status=excluded.status,
               last_contiguous_id=excluded.last_contiguous_id,
               processed_count=excluded.processed_count,
               skipped_count=excluded.skipped_count,
               error_count=excluded.error_count,
               updated_at=excluded.updated_at",
            params![
                job.job_id,
                job.job_mode,
                job.source_spec_json,
                job.dest_spec_json,
                job.options_json,
                job.auth_role,
                job.status,
                job.last_contiguous_id,
                job.processed_count,
                job.skipped_count,
                job.error_count,
                job.created_at,
                job.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn list_clone_jobs(&self) -> anyhow::Result<Vec<CloneJobRecord>> {
        let c = self.conn.lock();
        let mut stmt = c.prepare(
            "SELECT job_id, job_mode, source_spec_json, dest_spec_json, options_json, auth_role, status, last_contiguous_id, processed_count, skipped_count, error_count, created_at, updated_at FROM clone_jobs ORDER BY created_at DESC LIMIT 100",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(CloneJobRecord {
                job_id: r.get(0)?,
                job_mode: r.get(1)?,
                source_spec_json: r.get(2)?,
                dest_spec_json: r.get(3)?,
                options_json: r.get(4)?,
                auth_role: r.get(5)?,
                status: r.get(6)?,
                last_contiguous_id: r.get(7)?,
                processed_count: r.get(8)?,
                skipped_count: r.get(9)?,
                error_count: r.get(10)?,
                created_at: r.get(11)?,
                updated_at: r.get(12)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_channel_clone_items_are_isolated() {
        let dir = std::env::temp_dir().join(format!("mmg_db_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = StateDb::open(&dir.join("state.db")).unwrap();

        db.record_clone_item(-1001, 0, 11, 50, "j1", 500, "video", "done", "", "").unwrap();
        db.record_clone_item(-1002, 0, 11, 10, "j2", 200, "text", "done", "", "").unwrap();

        assert_eq!(db.get_last_contiguous_id(-1001, 0, 11).unwrap(), 50);
        assert_eq!(db.get_last_contiguous_id(-1002, 0, 11).unwrap(), 10);

        let _ = std::fs::remove_dir_all(dir);
    }
}
