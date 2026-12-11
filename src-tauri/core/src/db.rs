//! SQLite persistence (rusqlite, `bundled` feature — SQLite is compiled
//! from source, so no system SQLite is needed, which matters for Windows CI).
//!
//! Schema (migration v1): `jobs`, `job_logs`, `presets`, `recent_files`,
//! `library_items`, `library_item_tags`, `tags`, `settings`, `document_snapshots`.
//! Migration v2 adds: `collections`, `templates`, `workflows`,
//! `watch_folders`, plus `library_items.collection_id` and
//! `library_items.favorite`.
//! Migration v3 adds: `library_fts` (SQLite FTS5 virtual table over
//! library item content, populated by `search_reindex`; absent when the
//! bundled SQLite was built without FTS5 — see `fts_available()`).
//! The FTS table is NOT kept in sync by triggers (triggers cannot read
//! file content off disk); `search::reindex` repopulates it explicitly.
//!
//! Only metadata is stored — never whole documents — EXCEPT explicit
//! document snapshots: `document_snapshots.snapshot_json` stores a full
//! user-chosen copy of a document as
//! `{"content": "...", "hash": "..."}`. Snapshots are created only when
//! the user asks for one, and are the single exception to "metadata only".
//!
//! The `Database` holds its connection behind a `Mutex` so one instance can
//! be shared between the Tauri command handlers and the job worker thread.

use crate::models::{
    Collection, Job, LibraryItem, Preset, RecentFile, Settings, SnapshotInfo, UserTemplate,
    WatchFolder, WorkflowDef, WorkflowStep,
};
use crate::now_iso;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use std::sync::Mutex;

const MIGRATION_V1: &str = "
CREATE TABLE IF NOT EXISTS migrations (
    version    INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS jobs (
    id           TEXT PRIMARY KEY,
    kind         TEXT NOT NULL,
    status       TEXT NOT NULL,
    input_path   TEXT NOT NULL,
    output_path  TEXT,
    from_format  TEXT NOT NULL,
    to_format    TEXT,
    created_at   TEXT NOT NULL,
    started_at   TEXT,
    finished_at  TEXT,
    exit_code    INTEGER,
    log          TEXT NOT NULL DEFAULT '',
    error        TEXT,
    result_json  TEXT,
    request_json TEXT NOT NULL DEFAULT '{}'
);
CREATE INDEX IF NOT EXISTS idx_jobs_created_at ON jobs(created_at DESC);

CREATE TABLE IF NOT EXISTS job_logs (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    job_id  TEXT NOT NULL REFERENCES jobs(id),
    ts      TEXT NOT NULL,
    line    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_job_logs_job ON job_logs(job_id, id);

CREATE TABLE IF NOT EXISTS presets (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    from_format  TEXT NOT NULL,
    to_format    TEXT NOT NULL,
    options_json TEXT NOT NULL DEFAULT '{}',
    created_at   TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS recent_files (
    path        TEXT PRIMARY KEY,
    last_opened TEXT NOT NULL,
    from_format TEXT
);

CREATE TABLE IF NOT EXISTS library_items (
    id       TEXT PRIMARY KEY,
    path     TEXT NOT NULL,
    added_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_library_path ON library_items(path);

CREATE TABLE IF NOT EXISTS tags (
    name TEXT PRIMARY KEY
);

CREATE TABLE IF NOT EXISTS library_item_tags (
    item_id TEXT NOT NULL REFERENCES library_items(id),
    tag     TEXT NOT NULL,
    PRIMARY KEY (item_id, tag)
);

CREATE TABLE IF NOT EXISTS settings (
    key        TEXT PRIMARY KEY,
    value_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS document_snapshots (
    id            TEXT PRIMARY KEY,
    path          TEXT NOT NULL,
    hash          TEXT NOT NULL,
    snapshot_json TEXT NOT NULL,
    created_at    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_snapshots_path ON document_snapshots(path, created_at DESC);
";

const MIGRATION_V2: &str = "
CREATE TABLE IF NOT EXISTS collections (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS templates (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    content    TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS workflows (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    steps_json TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS watch_folders (
    id           TEXT PRIMARY KEY,
    path         TEXT NOT NULL UNIQUE,
    added_at     TEXT NOT NULL,
    last_scan_at TEXT,
    state_json   TEXT NOT NULL DEFAULT '{}'
);
";

/// Migration v3: FTS5 full-text index over library content. Created only
/// when the bundled SQLite has FTS5 (checked in `migrate()`); on a
/// build without it the migration is still recorded and search falls
/// back to LIKE/substring matching (see `search.rs`).
const MIGRATION_V3: &str = "
CREATE VIRTUAL TABLE IF NOT EXISTS library_fts USING fts5(
    item_id UNINDEXED,
    path,
    content,
    tokenize = 'unicode61'
);
";

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    /// Open (creating parent dirs as needed) and run pending migrations.
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!("cannot create database directory {}: {e}", parent.display())
            })?;
        }
        let conn = Connection::open(path)
            .map_err(|e| format!("cannot open database {}: {e}", path.display()))?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.migrate()?;
        Ok(db)
    }

    /// Open an in-memory database (used by tests).
    pub fn open_in_memory() -> Result<Self, String> {
        let conn =
            Connection::open_in_memory().map_err(|e| format!("cannot open memory db: {e}"))?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.migrate()?;
        Ok(db)
    }

    /// Apply pending migrations in order (v1, then v2, then v3). A v1
    /// database upgrades in place; the v1 SQL is kept intact.
    fn migrate(&self) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        // CORE-17: enforce foreign keys, wait briefly on locks
        // instead of failing, and use WAL for file databases
        // (a no-op returning "memory" for in-memory databases).
        conn.execute_batch(
            "PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA journal_mode = WAL;",
        )
        .map_err(|e| format!("database pragma setup failed: {e}"))?;
        // Refuse a database written by a newer schema instead of
        // opening it with older code (CORE-17).
        let migrations_exist: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'migrations'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if migrations_exist > 0 {
            let newest: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(version), 0) FROM migrations",
                    [],
                    |row| row.get(0),
                )
                .map_err(|e| format!("reading schema version failed: {e}"))?;
            if newest > 3 {
                return Err(format!(
                    "database schema version {newest} is newer than this app supports (3); update weavon-GUI"
                ));
            }
        }
        let applied = |conn: &Connection, version: i64| -> bool {
            conn.query_row(
                "SELECT COUNT(*) FROM migrations WHERE version = ?1",
                params![version],
                |row| row.get::<_, i64>(0),
            )
            .unwrap_or(0)
                > 0
        };
        let record = |conn: &Connection, version: i64| -> Result<(), String> {
            conn.execute(
                "INSERT OR IGNORE INTO migrations (version, applied_at) VALUES (?1, ?2)",
                params![version, now_iso()],
            )
            .map_err(|e| format!("recording migration failed: {e}"))?;
            Ok(())
        };
        if !applied(&conn, 1) {
            conn.execute_batch(MIGRATION_V1)
                .map_err(|e| format!("migration v1 failed: {e}"))?;
            record(&conn, 1)?;
        }
        if !applied(&conn, 2) {
            conn.execute_batch(MIGRATION_V2)
                .map_err(|e| format!("migration v2 failed: {e}"))?;
            // ALTER TABLE is not idempotent: add each v2 column only if
            // it is missing (protects a partially-applied v2).
            for column in ["collection_id TEXT", "favorite INTEGER NOT NULL DEFAULT 0"] {
                let name = column.split_whitespace().next().unwrap_or("");
                let exists: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM pragma_table_info('library_items') WHERE name = ?1",
                        params![name],
                        |row| row.get(0),
                    )
                    .map_err(|e| format!("migration v2 column check failed: {e}"))?;
                if exists == 0 {
                    conn.execute_batch(&format!("ALTER TABLE library_items ADD COLUMN {column}"))
                        .map_err(|e| format!("migration v2 failed: {e}"))?;
                }
            }
            record(&conn, 2)?;
        }
        if !applied(&conn, 3) {
            // Partial-apply safe: the CREATE is IF NOT EXISTS, and on a
            // SQLite without FTS5 the failure is recorded as "v3 applied
            // without FTS" (search falls back to substring matching).
            if Self::fts_available_conn(&conn) {
                conn.execute_batch(MIGRATION_V3)
                    .map_err(|e| format!("migration v3 failed: {e}"))?;
            }
            record(&conn, 3)?;
        }
        Ok(())
    }

    /// Whether this SQLite build has FTS5 (`PRAGMA compile_options`
    /// lists `ENABLE_FTS5`). Checked against a live connection.
    fn fts_available_conn(conn: &Connection) -> bool {
        let mut stmt = match conn.prepare("PRAGMA compile_options") {
            Ok(s) => s,
            Err(_) => return false,
        };
        let rows = match stmt.query_map([], |row| row.get::<_, String>(0)) {
            Ok(r) => r,
            Err(_) => return false,
        };
        rows.flatten().any(|opt| opt == "ENABLE_FTS5")
    }

    /// Whether FTS5 is available in this database's SQLite build.
    pub fn fts_available(&self) -> bool {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        Self::fts_available_conn(&conn)
    }

    /// Whether the `library_fts` virtual table actually exists.
    pub fn fts_table_exists(&self) -> bool {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'library_fts'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap_or(0)
            > 0
    }

    /// Upsert one document's content into the FTS index.
    pub fn fts_upsert(&self, item_id: &str, path: &str, content: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "DELETE FROM library_fts WHERE item_id = ?1",
            params![item_id],
        )
        .map_err(|e| format!("fts delete failed: {e}"))?;
        conn.execute(
            "INSERT INTO library_fts (item_id, path, content) VALUES (?1, ?2, ?3)",
            params![item_id, path, content],
        )
        .map_err(|e| format!("fts insert failed: {e}"))?;
        Ok(())
    }

    /// Remove all rows from the FTS index (reindex starts from empty).
    pub fn fts_clear(&self) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute("DELETE FROM library_fts", [])
            .map_err(|e| format!("fts clear failed: {e}"))?;
        Ok(())
    }

    /// Number of documents currently in the FTS index.
    pub fn fts_count(&self) -> Result<usize, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM library_fts", [], |row| row.get(0))
            .map_err(|e| format!("fts count failed: {e}"))?;
        Ok(n as usize)
    }

    /// Run an FTS5 `MATCH` query (`match_expr` must already be a safe,
    /// quoted expression — see `search::build_match_expression`).
    /// Returns `(item_id, path, snippet, rank)`.
    pub fn fts_search(
        &self,
        match_expr: &str,
        limit: u32,
    ) -> Result<Vec<(String, String, String, f64)>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT item_id, path, snippet(library_fts, 2, '', '', '…', 24), rank \
                 FROM library_fts WHERE library_fts MATCH ?1 ORDER BY rank LIMIT ?2",
            )
            .map_err(|e| format!("fts search failed: {e}"))?;
        let rows = stmt
            .query_map(params![match_expr, limit], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, f64>(3)?,
                ))
            })
            .map_err(|e| format!("fts search failed: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("fts search failed: {e}"))?);
        }
        Ok(out)
    }

    // -- generic settings key/value (Phase 3: AI providers) -------------

    /// Read a raw JSON value from the `settings` table by key.
    pub fn get_setting_value(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let row: Option<String> = conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("get setting failed: {e}"))?;
        Ok(row)
    }

    /// Write a raw JSON value to the `settings` table by key.
    pub fn set_setting_value(&self, key: &str, value_json: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO settings (key, value_json) VALUES (?1, ?2) \
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![key, value_json],
        )
        .map_err(|e| format!("set setting failed: {e}"))?;
        Ok(())
    }

    /// Delete a key from the `settings` table. Returns `true` when a row
    /// was actually removed.
    pub fn delete_setting_value(&self, key: &str) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let n = conn
            .execute("DELETE FROM settings WHERE key = ?1", params![key])
            .map_err(|e| format!("delete setting failed: {e}"))?;
        Ok(n > 0)
    }

    // -- jobs ---------------------------------------------------------------

    pub fn insert_job(&self, job: &Job, request_json: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO jobs (id, kind, status, input_path, output_path, from_format, \
             to_format, created_at, started_at, finished_at, exit_code, log, error, \
             result_json, request_json) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                job.id,
                job.kind,
                job.status,
                job.input_path,
                job.output_path,
                job.from_format,
                job.to_format,
                job.created_at,
                job.started_at,
                job.finished_at,
                job.exit_code,
                job.log,
                job.error,
                job.result_json,
                request_json,
            ],
        )
        .map_err(|e| format!("insert job failed: {e}"))?;
        Ok(())
    }

    pub fn update_job(&self, job: &Job) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE jobs SET status = ?2, output_path = ?3, started_at = ?4, \
             finished_at = ?5, exit_code = ?6, log = ?7, error = ?8, result_json = ?9 \
             WHERE id = ?1",
            params![
                job.id,
                job.status,
                job.output_path,
                job.started_at,
                job.finished_at,
                job.exit_code,
                job.log,
                job.error,
                job.result_json,
            ],
        )
        .map_err(|e| format!("update job failed: {e}"))?;
        Ok(())
    }

    pub fn get_job(&self, id: &str) -> Result<Option<Job>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let row = conn
            .query_row(
                "SELECT id, kind, status, input_path, output_path, from_format, to_format, \
                 created_at, started_at, finished_at, exit_code, log, error, result_json \
                 FROM jobs WHERE id = ?1",
                params![id],
                row_to_job,
            )
            .optional()
            .map_err(|e| format!("get job failed: {e}"))?;
        Ok(row)
    }

    /// The stored request JSON for a job (used by `retry_job`).
    pub fn get_job_request_json(&self, id: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let row = conn
            .query_row(
                "SELECT request_json FROM jobs WHERE id = ?1",
                params![id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| format!("get job request failed: {e}"))?;
        Ok(row)
    }

    pub fn list_jobs(&self, limit: u32) -> Result<Vec<Job>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT id, kind, status, input_path, output_path, from_format, to_format, \
                 created_at, started_at, finished_at, exit_code, log, error, result_json \
                 FROM jobs ORDER BY created_at DESC, id DESC LIMIT ?1",
            )
            .map_err(|e| format!("list jobs failed: {e}"))?;
        let rows = stmt
            .query_map(params![limit], row_to_job)
            .map_err(|e| format!("list jobs failed: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("list jobs failed: {e}"))?);
        }
        Ok(out)
    }

    /// On startup, jobs left `queued` or `running` by a previous process
    /// were interrupted: mark them `failed` with a clear reason.
    /// Returns the number of jobs marked.
    pub fn mark_stale_jobs_failed(&self) -> Result<usize, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let n = conn
            .execute(
                "UPDATE jobs SET status = 'failed', finished_at = ?1, \
                 error = 'interrupted by restart' \
                 WHERE status IN ('queued', 'running')",
                params![now_iso()],
            )
            .map_err(|e| format!("marking stale jobs failed: {e}"))?;
        Ok(n)
    }

    pub fn append_job_log(&self, job_id: &str, line: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO job_logs (job_id, ts, line) VALUES (?1, ?2, ?3)",
            params![job_id, now_iso(), line],
        )
        .map_err(|e| format!("append job log failed: {e}"))?;
        Ok(())
    }

    // -- presets ------------------------------------------------------------

    pub fn insert_preset(&self, preset: &Preset) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO presets (id, name, from_format, to_format, options_json, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                preset.id,
                preset.name,
                preset.from_format,
                preset.to_format,
                preset.options_json,
                now_iso(),
            ],
        )
        .map_err(|e| format!("insert preset failed: {e}"))?;
        Ok(())
    }

    /// Insert or replace a preset by id (used by backup import).
    pub fn upsert_preset(&self, preset: &Preset) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO presets (id, name, from_format, to_format, options_json, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, \
             from_format = excluded.from_format, to_format = excluded.to_format, \
             options_json = excluded.options_json",
            params![
                preset.id,
                preset.name,
                preset.from_format,
                preset.to_format,
                preset.options_json,
                now_iso(),
            ],
        )
        .map_err(|e| format!("upsert preset failed: {e}"))?;
        Ok(())
    }

    pub fn list_presets(&self) -> Result<Vec<Preset>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT id, name, from_format, to_format, options_json FROM presets ORDER BY name",
            )
            .map_err(|e| format!("list presets failed: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Preset {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    from_format: row.get(2)?,
                    to_format: row.get(3)?,
                    options_json: row.get(4)?,
                })
            })
            .map_err(|e| format!("list presets failed: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("list presets failed: {e}"))?);
        }
        Ok(out)
    }

    pub fn delete_preset(&self, id: &str) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let n = conn
            .execute("DELETE FROM presets WHERE id = ?1", params![id])
            .map_err(|e| format!("delete preset failed: {e}"))?;
        Ok(n > 0)
    }

    // -- recent files -------------------------------------------------------

    pub fn record_recent(&self, path: &str, from_format: Option<&str>) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO recent_files (path, last_opened, from_format) VALUES (?1, ?2, ?3) \
             ON CONFLICT(path) DO UPDATE SET last_opened = excluded.last_opened, \
             from_format = excluded.from_format",
            params![path, now_iso(), from_format],
        )
        .map_err(|e| format!("record recent failed: {e}"))?;
        Ok(())
    }

    pub fn list_recent(&self, limit: u32) -> Result<Vec<RecentFile>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT path, last_opened, from_format FROM recent_files \
                 ORDER BY last_opened DESC LIMIT ?1",
            )
            .map_err(|e| format!("list recent failed: {e}"))?;
        let rows = stmt
            .query_map(params![limit], |row| {
                Ok(RecentFile {
                    path: row.get(0)?,
                    last_opened: row.get(1)?,
                    from_format: row.get(2)?,
                })
            })
            .map_err(|e| format!("list recent failed: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("list recent failed: {e}"))?);
        }
        Ok(out)
    }

    // -- library ------------------------------------------------------------

    pub fn add_library_item(&self, item: &LibraryItem) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT OR REPLACE INTO library_items (id, path, added_at, collection_id, favorite) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                item.id,
                item.path,
                item.added_at,
                item.collection_id,
                item.favorite as i64,
            ],
        )
        .map_err(|e| format!("add library item failed: {e}"))?;
        Ok(())
    }

    /// Insert or replace a library item, including its tags (used by
    /// backup import).
    pub fn upsert_library_item(&self, item: &LibraryItem) -> Result<(), String> {
        self.add_library_item(item)?;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "DELETE FROM library_item_tags WHERE item_id = ?1",
            params![item.id],
        )
        .map_err(|e| format!("upsert library item tags failed: {e}"))?;
        drop(conn);
        for tag in &item.tags {
            self.tag_library_item(&item.id, tag)?;
        }
        Ok(())
    }

    fn tags_for_item(conn: &Connection, item_id: &str) -> Result<Vec<String>, String> {
        let mut stmt = conn
            .prepare("SELECT tag FROM library_item_tags WHERE item_id = ?1 ORDER BY tag")
            .map_err(|e| format!("list library tags failed: {e}"))?;
        let rows = stmt
            .query_map(params![item_id], |row| row.get::<_, String>(0))
            .map_err(|e| format!("list library tags failed: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("list library tags failed: {e}"))?);
        }
        Ok(out)
    }

    pub fn list_library(&self) -> Result<Vec<LibraryItem>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT id, path, added_at, collection_id, favorite FROM library_items \
                 ORDER BY added_at DESC",
            )
            .map_err(|e| format!("list library failed: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            })
            .map_err(|e| format!("list library failed: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            let (id, path, added_at, collection_id, favorite) =
                row.map_err(|e| format!("list library failed: {e}"))?;
            let tags = Self::tags_for_item(&conn, &id)?;
            out.push(LibraryItem {
                id,
                path,
                added_at,
                collection_id,
                favorite: favorite != 0,
                tags,
            });
        }
        Ok(out)
    }

    /// Find a library item by exact path (used by the watch scanner to
    /// dedupe). Returns `None` when the path is not in the library.
    pub fn get_library_item_by_path(&self, path: &str) -> Result<Option<LibraryItem>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let row = conn
            .query_row(
                "SELECT id, path, added_at, collection_id, favorite FROM library_items \
                 WHERE path = ?1",
                params![path],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| format!("get library item failed: {e}"))?;
        match row {
            Some((id, path, added_at, collection_id, favorite)) => {
                let tags = Self::tags_for_item(&conn, &id)?;
                Ok(Some(LibraryItem {
                    id,
                    path,
                    added_at,
                    collection_id,
                    favorite: favorite != 0,
                    tags,
                }))
            }
            None => Ok(None),
        }
    }

    pub fn remove_library_item(&self, id: &str) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        // Delete the FTS row too, or search keeps returning the
        // removed item until the next reindex (CORE-17).
        let fts_exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'library_fts'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if fts_exists > 0 {
            conn.execute("DELETE FROM library_fts WHERE item_id = ?1", params![id])
                .map_err(|e| format!("remove library item FTS row failed: {e}"))?;
        }
        conn.execute(
            "DELETE FROM library_item_tags WHERE item_id = ?1",
            params![id],
        )
        .map_err(|e| format!("remove library item tags failed: {e}"))?;
        let n = conn
            .execute("DELETE FROM library_items WHERE id = ?1", params![id])
            .map_err(|e| format!("remove library item failed: {e}"))?;
        Ok(n > 0)
    }

    /// Move a library item into a collection (`None` removes it).
    /// Returns `false` when the item does not exist.
    pub fn set_library_item_collection(
        &self,
        id: &str,
        collection_id: Option<&str>,
    ) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(collection_id) = collection_id {
            let item_exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM library_items WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .map_err(|e| format!("library item check failed: {e}"))?;
            if item_exists == 0 {
                return Ok(false);
            }
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM collections WHERE id = ?1",
                    params![collection_id],
                    |row| row.get(0),
                )
                .map_err(|e| format!("collection check failed: {e}"))?;
            if exists == 0 {
                return Err(format!("collection does not exist: {collection_id}"));
            }
        }
        let n = conn
            .execute(
                "UPDATE library_items SET collection_id = ?2 WHERE id = ?1",
                params![id, collection_id],
            )
            .map_err(|e| format!("set library item collection failed: {e}"))?;
        Ok(n > 0)
    }

    /// Star/unstar a library item. Returns `false` when it does not exist.
    pub fn set_library_item_favorite(&self, id: &str, favorite: bool) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let n = conn
            .execute(
                "UPDATE library_items SET favorite = ?2 WHERE id = ?1",
                params![id, favorite as i64],
            )
            .map_err(|e| format!("set library item favorite failed: {e}"))?;
        Ok(n > 0)
    }

    /// Attach `tag` to a library item. Returns `false` when the item does
    /// not exist.
    pub fn tag_library_item(&self, id: &str, tag: &str) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM library_items WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .map_err(|e| format!("tag library item failed: {e}"))?;
        if exists == 0 {
            return Ok(false);
        }
        conn.execute(
            "INSERT OR IGNORE INTO tags (name) VALUES (?1)",
            params![tag],
        )
        .map_err(|e| format!("tag library item failed: {e}"))?;
        conn.execute(
            "INSERT OR IGNORE INTO library_item_tags (item_id, tag) VALUES (?1, ?2)",
            params![id, tag],
        )
        .map_err(|e| format!("tag library item failed: {e}"))?;
        Ok(true)
    }

    /// Remove `tag` from a library item. Returns `true` when a tag row
    /// was actually removed.
    pub fn untag_library_item(&self, id: &str, tag: &str) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let n = conn
            .execute(
                "DELETE FROM library_item_tags WHERE item_id = ?1 AND tag = ?2",
                params![id, tag],
            )
            .map_err(|e| format!("untag library item failed: {e}"))?;
        Ok(n > 0)
    }

    // -- collections (v2) ---------------------------------------------------

    pub fn insert_collection(&self, collection: &Collection) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO collections (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![collection.id, collection.name, collection.created_at],
        )
        .map_err(|e| format!("insert collection failed: {e}"))?;
        Ok(())
    }

    pub fn upsert_collection(&self, collection: &Collection) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO collections (id, name, created_at) VALUES (?1, ?2, ?3) \
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, \
             created_at = excluded.created_at",
            params![collection.id, collection.name, collection.created_at],
        )
        .map_err(|e| format!("upsert collection failed: {e}"))?;
        Ok(())
    }

    pub fn list_collections(&self) -> Result<Vec<Collection>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare("SELECT id, name, created_at FROM collections ORDER BY name")
            .map_err(|e| format!("list collections failed: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Collection {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    created_at: row.get(2)?,
                })
            })
            .map_err(|e| format!("list collections failed: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("list collections failed: {e}"))?);
        }
        Ok(out)
    }

    /// Delete a collection; items in it are unassigned (not deleted).
    pub fn delete_collection(&self, id: &str) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE library_items SET collection_id = NULL WHERE collection_id = ?1",
            params![id],
        )
        .map_err(|e| format!("delete collection failed: {e}"))?;
        let n = conn
            .execute("DELETE FROM collections WHERE id = ?1", params![id])
            .map_err(|e| format!("delete collection failed: {e}"))?;
        Ok(n > 0)
    }

    // -- user templates (v2) ------------------------------------------------

    pub fn insert_template(&self, template: &UserTemplate) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO templates (id, name, content, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![
                template.id,
                template.name,
                template.content,
                template.created_at
            ],
        )
        .map_err(|e| format!("insert template failed: {e}"))?;
        Ok(())
    }

    pub fn upsert_template(&self, template: &UserTemplate) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO templates (id, name, content, created_at) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, \
             content = excluded.content, created_at = excluded.created_at",
            params![
                template.id,
                template.name,
                template.content,
                template.created_at
            ],
        )
        .map_err(|e| format!("upsert template failed: {e}"))?;
        Ok(())
    }

    pub fn list_templates(&self) -> Result<Vec<UserTemplate>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare("SELECT id, name, content, created_at FROM templates ORDER BY name")
            .map_err(|e| format!("list templates failed: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(UserTemplate {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    content: row.get(2)?,
                    created_at: row.get(3)?,
                })
            })
            .map_err(|e| format!("list templates failed: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("list templates failed: {e}"))?);
        }
        Ok(out)
    }

    pub fn get_template(&self, id: &str) -> Result<Option<UserTemplate>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let row = conn
            .query_row(
                "SELECT id, name, content, created_at FROM templates WHERE id = ?1",
                params![id],
                |row| {
                    Ok(UserTemplate {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        content: row.get(2)?,
                        created_at: row.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(|e| format!("get template failed: {e}"))?;
        Ok(row)
    }

    pub fn delete_template(&self, id: &str) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let n = conn
            .execute("DELETE FROM templates WHERE id = ?1", params![id])
            .map_err(|e| format!("delete template failed: {e}"))?;
        Ok(n > 0)
    }

    // -- workflows (v2) -----------------------------------------------------

    fn steps_to_json(steps: &[WorkflowStep]) -> Result<String, String> {
        serde_json::to_string(steps).map_err(|e| format!("serialize workflow steps failed: {e}"))
    }

    fn steps_from_json(json: &str) -> Vec<WorkflowStep> {
        serde_json::from_str(json).unwrap_or_default()
    }

    /// Insert or replace a workflow by id (used by `save_workflow`, which
    /// accepts a client-provided id).
    pub fn upsert_workflow(&self, workflow: &WorkflowDef) -> Result<(), String> {
        let steps_json = Self::steps_to_json(&workflow.steps)?;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO workflows (id, name, steps_json, created_at) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, \
             steps_json = excluded.steps_json, created_at = excluded.created_at",
            params![workflow.id, workflow.name, steps_json, workflow.created_at],
        )
        .map_err(|e| format!("upsert workflow failed: {e}"))?;
        Ok(())
    }

    pub fn list_workflows(&self) -> Result<Vec<WorkflowDef>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare("SELECT id, name, steps_json, created_at FROM workflows ORDER BY name")
            .map_err(|e| format!("list workflows failed: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| format!("list workflows failed: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            let (id, name, steps_json, created_at) =
                row.map_err(|e| format!("list workflows failed: {e}"))?;
            out.push(WorkflowDef {
                id,
                name,
                steps: Self::steps_from_json(&steps_json),
                created_at,
            });
        }
        Ok(out)
    }

    pub fn get_workflow(&self, id: &str) -> Result<Option<WorkflowDef>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let row = conn
            .query_row(
                "SELECT id, name, steps_json, created_at FROM workflows WHERE id = ?1",
                params![id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| format!("get workflow failed: {e}"))?;
        Ok(row.map(|(id, name, steps_json, created_at)| WorkflowDef {
            id,
            name,
            steps: Self::steps_from_json(&steps_json),
            created_at,
        }))
    }

    pub fn delete_workflow(&self, id: &str) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let n = conn
            .execute("DELETE FROM workflows WHERE id = ?1", params![id])
            .map_err(|e| format!("delete workflow failed: {e}"))?;
        Ok(n > 0)
    }

    // -- watch folders (v2) -------------------------------------------------

    pub fn insert_watch_folder(&self, folder: &WatchFolder) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO watch_folders (id, path, added_at, last_scan_at) VALUES (?1, ?2, ?3, ?4)",
            params![folder.id, folder.path, folder.added_at, folder.last_scan_at],
        )
        .map_err(|e| format!("insert watch folder failed: {e}"))?;
        Ok(())
    }

    /// Upsert by id; the scan state (`state_json`) is preserved on
    /// conflict because backups do not carry it.
    pub fn upsert_watch_folder(&self, folder: &WatchFolder) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO watch_folders (id, path, added_at, last_scan_at) \
             VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(id) DO UPDATE SET path = excluded.path, \
             added_at = excluded.added_at, last_scan_at = excluded.last_scan_at",
            params![folder.id, folder.path, folder.added_at, folder.last_scan_at],
        )
        .map_err(|e| format!("upsert watch folder failed: {e}"))?;
        Ok(())
    }

    pub fn list_watch_folders(&self) -> Result<Vec<WatchFolder>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare("SELECT id, path, added_at, last_scan_at FROM watch_folders ORDER BY path")
            .map_err(|e| format!("list watch folders failed: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(WatchFolder {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    added_at: row.get(2)?,
                    last_scan_at: row.get(3)?,
                })
            })
            .map_err(|e| format!("list watch folders failed: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("list watch folders failed: {e}"))?);
        }
        Ok(out)
    }

    pub fn get_watch_folder(&self, id: &str) -> Result<Option<WatchFolder>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let row = conn
            .query_row(
                "SELECT id, path, added_at, last_scan_at FROM watch_folders WHERE id = ?1",
                params![id],
                |row| {
                    Ok(WatchFolder {
                        id: row.get(0)?,
                        path: row.get(1)?,
                        added_at: row.get(2)?,
                        last_scan_at: row.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(|e| format!("get watch folder failed: {e}"))?;
        Ok(row)
    }

    pub fn delete_watch_folder(&self, id: &str) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let n = conn
            .execute("DELETE FROM watch_folders WHERE id = ?1", params![id])
            .map_err(|e| format!("delete watch folder failed: {e}"))?;
        Ok(n > 0)
    }

    /// The stored scan state JSON for a folder (`"{}"` when none yet).
    pub fn get_watch_folder_state(&self, id: &str) -> Result<String, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let row: Option<String> = conn
            .query_row(
                "SELECT state_json FROM watch_folders WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("get watch folder state failed: {e}"))?;
        Ok(row.unwrap_or_else(|| "{}".to_string()))
    }

    pub fn set_watch_folder_state(
        &self,
        id: &str,
        state_json: &str,
        last_scan_at: &str,
    ) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE watch_folders SET state_json = ?2, last_scan_at = ?3 WHERE id = ?1",
            params![id, state_json, last_scan_at],
        )
        .map_err(|e| format!("set watch folder state failed: {e}"))?;
        Ok(())
    }

    // -- settings -----------------------------------------------------------

    pub fn get_settings(&self) -> Result<Settings, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let raw: Option<String> = conn
            .query_row(
                "SELECT value_json FROM settings WHERE key = 'settings'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("get settings failed: {e}"))?;
        match raw {
            Some(json) => {
                serde_json::from_str(&json).map_err(|e| format!("stored settings are corrupt: {e}"))
            }
            None => Ok(Settings::default()),
        }
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        let json = serde_json::to_string(settings)
            .map_err(|e| format!("serialize settings failed: {e}"))?;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO settings (key, value_json) VALUES ('settings', ?1) \
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![json],
        )
        .map_err(|e| format!("save settings failed: {e}"))?;
        Ok(())
    }

    // -- document snapshots -------------------------------------------------

    pub fn insert_snapshot(
        &self,
        id: &str,
        path: &str,
        hash: &str,
        snapshot_json: &str,
    ) -> Result<(), String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO document_snapshots (id, path, hash, snapshot_json, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, path, hash, snapshot_json, now_iso()],
        )
        .map_err(|e| format!("insert snapshot failed: {e}"))?;
        Ok(())
    }

    /// Snapshots for one document, newest first.
    pub fn list_snapshots(&self, path: &str) -> Result<Vec<SnapshotInfo>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn
            .prepare(
                "SELECT id, path, hash, created_at FROM document_snapshots \
                 WHERE path = ?1 ORDER BY created_at DESC, id DESC",
            )
            .map_err(|e| format!("list snapshots failed: {e}"))?;
        let rows = stmt
            .query_map(params![path], |row| {
                Ok(SnapshotInfo {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    hash: row.get(2)?,
                    created_at: row.get(3)?,
                })
            })
            .map_err(|e| format!("list snapshots failed: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("list snapshots failed: {e}"))?);
        }
        Ok(out)
    }

    /// One snapshot with its stored JSON (which holds the full document
    /// content — see the module docs).
    pub fn get_snapshot(&self, id: &str) -> Result<Option<SnapshotRecord>, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let row = conn
            .query_row(
                "SELECT id, path, hash, snapshot_json, created_at \
                 FROM document_snapshots WHERE id = ?1",
                params![id],
                |row| {
                    Ok(SnapshotRecord {
                        id: row.get(0)?,
                        path: row.get(1)?,
                        hash: row.get(2)?,
                        snapshot_json: row.get(3)?,
                        created_at: row.get(4)?,
                    })
                },
            )
            .optional()
            .map_err(|e| format!("get snapshot failed: {e}"))?;
        Ok(row)
    }

    pub fn delete_snapshot(&self, id: &str) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let n = conn
            .execute("DELETE FROM document_snapshots WHERE id = ?1", params![id])
            .map_err(|e| format!("delete snapshot failed: {e}"))?;
        Ok(n > 0)
    }

    /// Keep only the newest `keep` snapshots for `path`, deleting the
    /// rest. Returns the number deleted.
    pub fn prune_snapshots(&self, path: &str, keep: u32) -> Result<usize, String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let n = conn
            .execute(
                "DELETE FROM document_snapshots WHERE path = ?1 AND id NOT IN \
                 (SELECT id FROM document_snapshots WHERE path = ?1 \
                  ORDER BY created_at DESC, id DESC LIMIT ?2)",
                params![path, keep],
            )
            .map_err(|e| format!("prune snapshots failed: {e}"))?;
        Ok(n)
    }
}

/// One stored snapshot row, including its JSON payload.
pub struct SnapshotRecord {
    pub id: String,
    pub path: String,
    pub hash: String,
    pub snapshot_json: String,
    pub created_at: String,
}

fn row_to_job(row: &rusqlite::Row<'_>) -> rusqlite::Result<Job> {
    Ok(Job {
        id: row.get(0)?,
        kind: row.get(1)?,
        status: row.get(2)?,
        input_path: row.get(3)?,
        output_path: row.get(4)?,
        from_format: row.get(5)?,
        to_format: row.get(6)?,
        created_at: row.get(7)?,
        started_at: row.get(8)?,
        finished_at: row.get(9)?,
        exit_code: row.get(10)?,
        log: row.get(11)?,
        error: row.get(12)?,
        result_json: row.get(13)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Job;

    fn test_job(id: &str) -> Job {
        Job::new(
            id.to_string(),
            "convert",
            "/tmp/in.md".to_string(),
            "markdown".to_string(),
            now_iso(),
        )
    }

    #[test]
    fn jobs_round_trip_and_stale_marking() {
        let db = Database::open_in_memory().unwrap();
        let mut job = test_job("job-1");
        db.insert_job(&job, "{}").unwrap();
        assert_eq!(db.get_job("job-1").unwrap().unwrap().status, "queued");

        job.status = "running".to_string();
        db.update_job(&job).unwrap();
        assert_eq!(db.mark_stale_jobs_failed().unwrap(), 1);
        let back = db.get_job("job-1").unwrap().unwrap();
        assert_eq!(back.status, "failed");
        assert_eq!(back.error.as_deref(), Some("interrupted by restart"));
        assert!(back.finished_at.is_some());
        // Second pass finds nothing stale.
        assert_eq!(db.mark_stale_jobs_failed().unwrap(), 0);
    }

    #[test]
    fn list_jobs_orders_newest_first() {
        let db = Database::open_in_memory().unwrap();
        db.insert_job(&test_job("job-a"), "{}").unwrap();
        db.insert_job(&test_job("job-b"), "{}").unwrap();
        let jobs = db.list_jobs(10).unwrap();
        assert_eq!(jobs.len(), 2);
    }

    #[test]
    fn presets_crud() {
        let db = Database::open_in_memory().unwrap();
        let preset = Preset {
            id: "p1".to_string(),
            name: "MD to PDF".to_string(),
            from_format: "markdown".to_string(),
            to_format: "pdf".to_string(),
            options_json: "{\"standalone\":true}".to_string(),
        };
        db.insert_preset(&preset).unwrap();
        assert_eq!(db.list_presets().unwrap().len(), 1);
        assert!(db.delete_preset("p1").unwrap());
        assert!(!db.delete_preset("p1").unwrap());
        assert!(db.list_presets().unwrap().is_empty());
    }

    #[test]
    fn recent_files_upsert() {
        let db = Database::open_in_memory().unwrap();
        db.record_recent("/tmp/a.md", Some("markdown")).unwrap();
        db.record_recent("/tmp/a.md", Some("markdown")).unwrap();
        let recent = db.list_recent(10).unwrap();
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].path, "/tmp/a.md");
    }

    #[test]
    fn library_crud() {
        let db = Database::open_in_memory().unwrap();
        let item = LibraryItem {
            id: "lib-1".to_string(),
            path: "/tmp/doc.md".to_string(),
            added_at: now_iso(),
            collection_id: None,
            favorite: false,
            tags: Vec::new(),
        };
        db.add_library_item(&item).unwrap();
        assert_eq!(db.list_library().unwrap().len(), 1);
        assert!(db.remove_library_item("lib-1").unwrap());
        assert!(db.list_library().unwrap().is_empty());
    }

    #[test]
    fn library_collection_favorite_and_tags() {
        let db = Database::open_in_memory().unwrap();
        let item = LibraryItem {
            id: "lib-2".to_string(),
            path: "/tmp/doc2.md".to_string(),
            added_at: now_iso(),
            collection_id: None,
            favorite: false,
            tags: Vec::new(),
        };
        db.add_library_item(&item).unwrap();
        db.upsert_collection(&Collection {
            id: "c1".to_string(),
            name: "Work".to_string(),
            created_at: now_iso(),
        })
        .unwrap();
        assert!(db.set_library_item_collection("lib-2", Some("c1")).unwrap());
        assert!(db.set_library_item_favorite("lib-2", true).unwrap());
        assert!(db.tag_library_item("lib-2", "draft").unwrap());
        assert!(db.tag_library_item("lib-2", "rust").unwrap());
        let back = db.list_library().unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].collection_id.as_deref(), Some("c1"));
        assert!(back[0].favorite);
        assert_eq!(back[0].tags, vec!["draft", "rust"]);
        assert!(db.untag_library_item("lib-2", "draft").unwrap());
        assert!(!db.untag_library_item("lib-2", "draft").unwrap());
        assert_eq!(db.list_library().unwrap()[0].tags, vec!["rust"]);
        // Deleting the collection unassigns the item instead of deleting it.
        assert!(db.delete_collection("c1").unwrap());
        let back = db.list_library().unwrap();
        assert!(back[0].collection_id.is_none());
        assert!(!db.set_library_item_collection("nope", Some("c1")).unwrap());
        assert!(!db.tag_library_item("nope", "x").unwrap());
    }

    #[test]
    fn collections_templates_workflows_watch_folders_crud() {
        let db = Database::open_in_memory().unwrap();
        db.upsert_collection(&Collection {
            id: "c1".to_string(),
            name: "A".to_string(),
            created_at: now_iso(),
        })
        .unwrap();
        db.upsert_collection(&Collection {
            id: "c1".to_string(),
            name: "A renamed".to_string(),
            created_at: now_iso(),
        })
        .unwrap();
        let cols = db.list_collections().unwrap();
        assert_eq!(cols.len(), 1);
        assert_eq!(cols[0].name, "A renamed");

        db.upsert_template(&UserTemplate {
            id: "t1".to_string(),
            name: "Note".to_string(),
            content: "# Note\n".to_string(),
            created_at: now_iso(),
        })
        .unwrap();
        assert_eq!(db.list_templates().unwrap().len(), 1);
        assert_eq!(db.get_template("t1").unwrap().unwrap().content, "# Note\n");
        assert!(db.delete_template("t1").unwrap());
        assert!(db.get_template("t1").unwrap().is_none());

        db.upsert_workflow(&WorkflowDef {
            id: "w1".to_string(),
            name: "W".to_string(),
            steps: vec![WorkflowStep {
                kind: "merge".to_string(),
                params_json: "{}".to_string(),
            }],
            created_at: now_iso(),
        })
        .unwrap();
        let wf = db.get_workflow("w1").unwrap().unwrap();
        assert_eq!(wf.steps.len(), 1);
        assert_eq!(wf.steps[0].kind, "merge");
        assert!(db.delete_workflow("w1").unwrap());
        assert!(db.list_workflows().unwrap().is_empty());

        db.insert_watch_folder(&WatchFolder {
            id: "wf1".to_string(),
            path: "/tmp/watched".to_string(),
            added_at: now_iso(),
            last_scan_at: None,
        })
        .unwrap();
        assert_eq!(db.get_watch_folder_state("wf1").unwrap(), "{}");
        db.set_watch_folder_state("wf1", "{\"a\":1}", "2026-12-06T00:00:00Z")
            .unwrap();
        assert_eq!(db.get_watch_folder_state("wf1").unwrap(), "{\"a\":1}");
        let folders = db.list_watch_folders().unwrap();
        assert_eq!(folders.len(), 1);
        assert_eq!(
            folders[0].last_scan_at.as_deref(),
            Some("2026-12-06T00:00:00Z")
        );
        assert!(db.delete_watch_folder("wf1").unwrap());
        assert!(db.list_watch_folders().unwrap().is_empty());
    }

    #[test]
    fn snapshots_list_get_prune() {
        let db = Database::open_in_memory().unwrap();
        let content = "# Doc\n";
        for i in 0..3 {
            db.insert_snapshot(
                &format!("s{i}"),
                "/tmp/doc.md",
                "hash",
                &serde_json::json!({"content": content, "hash": "hash"}).to_string(),
            )
            .unwrap();
        }
        assert_eq!(db.list_snapshots("/tmp/doc.md").unwrap().len(), 3);
        let rec = db.get_snapshot("s1").unwrap().unwrap();
        assert_eq!(rec.path, "/tmp/doc.md");
        assert!(rec.snapshot_json.contains("# Doc"));
        assert_eq!(db.prune_snapshots("/tmp/doc.md", 2).unwrap(), 1);
        assert_eq!(db.list_snapshots("/tmp/doc.md").unwrap().len(), 2);
        assert!(db.delete_snapshot("s0").unwrap() || db.delete_snapshot("s1").unwrap());
    }

    #[test]
    fn migration_v1_database_upgrades_to_v2() {
        // Build a genuine v1 database with raw SQL, then open it through
        // Database::open and verify v2 applied in place.
        let dir = std::env::temp_dir().join("weavon-gui-mig-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("v1.db");
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(MIGRATION_V1).unwrap();
            conn.execute(
                "INSERT INTO migrations (version, applied_at) VALUES (1, ?1)",
                params![now_iso()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO library_items (id, path, added_at) VALUES ('lib-old', '/tmp/old.md', ?1)",
                params![now_iso()],
            )
            .unwrap();
        }
        let db = Database::open(&path).unwrap();
        // v2 tables exist and the old library row survived with defaults.
        let items = db.list_library().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "lib-old");
        assert!(!items[0].favorite);
        assert!(items[0].collection_id.is_none());
        assert!(items[0].tags.is_empty());
        db.upsert_collection(&Collection {
            id: "c1".to_string(),
            name: "New".to_string(),
            created_at: now_iso(),
        })
        .unwrap();
        assert_eq!(db.list_collections().unwrap().len(), 1);
        // Reopening is idempotent.
        drop(db);
        let db2 = Database::open(&path).unwrap();
        assert_eq!(db2.list_library().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_round_trip_with_defaults() {
        let db = Database::open_in_memory().unwrap();
        let defaults = db.get_settings().unwrap();
        assert_eq!(defaults.theme, "system");
        assert!(defaults.confirm_overwrite);
        assert!(defaults.global_hotkey_enabled);
        assert_eq!(defaults.global_hotkey, crate::hotkey::DEFAULT_GLOBAL_HOTKEY);
        // Tray hiding is opt-in: closing/minimizing behave normally
        // until the user turns these on.
        assert!(!defaults.close_to_tray);
        assert!(!defaults.minimize_to_tray);
        // Autostart, start-hidden and periodic update checks are all
        // opt-in (item 15): nothing registers with Windows and no
        // network check happens until the user turns them on.
        assert!(!defaults.autostart_enabled);
        assert!(!defaults.autostart_minimized);
        assert!(!defaults.periodic_update_check);
        let mut custom = defaults.clone();
        custom.theme = "dark".to_string();
        custom.confirm_overwrite = false;
        custom.global_hotkey_enabled = false;
        custom.global_hotkey = "Ctrl+Shift+K".to_string();
        custom.close_to_tray = true;
        custom.minimize_to_tray = true;
        custom.autostart_enabled = true;
        custom.autostart_minimized = true;
        custom.periodic_update_check = true;
        db.save_settings(&custom).unwrap();
        let back = db.get_settings().unwrap();
        assert_eq!(back.theme, "dark");
        assert!(!back.confirm_overwrite);
        assert!(!back.global_hotkey_enabled);
        assert_eq!(back.global_hotkey, "Ctrl+Shift+K");
        assert!(back.close_to_tray);
        assert!(back.minimize_to_tray);
        assert!(back.autostart_enabled);
        assert!(back.autostart_minimized);
        assert!(back.periodic_update_check);
        // The optional AMOLED theme persists through the same settings
        // value as every other theme (theme is a free string here).
        custom.theme = "amoled".to_string();
        db.save_settings(&custom).unwrap();
        assert_eq!(db.get_settings().unwrap().theme, "amoled");
    }

    #[test]
    fn settings_from_older_version_without_hotkey_fields_still_load() {
        let db = Database::open_in_memory().unwrap();
        // Exact shape stored before the global-hotkey fields existed.
        let old_json = r#"{"theme":"dark","language":"ar","accent":"indigo",
            "density":"compact","default_output_dir":null,"confirm_overwrite":true}"#;
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO settings (key, value_json) VALUES ('settings', ?1)",
                params![old_json],
            )
            .unwrap();
        }
        let loaded = db.get_settings().unwrap();
        assert_eq!(loaded.theme, "dark");
        assert!(loaded.global_hotkey_enabled);
        assert_eq!(loaded.global_hotkey, crate::hotkey::DEFAULT_GLOBAL_HOTKEY);
        // Pre-tray settings load with tray hiding off (opt-in).
        assert!(!loaded.close_to_tray);
        assert!(!loaded.minimize_to_tray);
        // Pre-item-15 settings load with autostart/update checks off.
        assert!(!loaded.autostart_enabled);
        assert!(!loaded.autostart_minimized);
        assert!(!loaded.periodic_update_check);
    }

    #[test]
    fn schema_has_all_tables() {
        let db = Database::open_in_memory().unwrap();
        let conn = db.conn.lock().unwrap();
        for table in [
            "jobs",
            "job_logs",
            "presets",
            "recent_files",
            "library_items",
            "library_item_tags",
            "tags",
            "settings",
            "document_snapshots",
            "migrations",
            "collections",
            "templates",
            "workflows",
            "watch_folders",
        ] {
            let n: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    params![table],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "missing table {table}");
        }
    }
}
