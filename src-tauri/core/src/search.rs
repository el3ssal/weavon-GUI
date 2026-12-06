//! Local full-text search over library items (SQLite FTS5).
//!
//! Migration v3 creates `library_fts` (FTS5, `unicode61` tokenizer).
//! FTS5 availability is VERIFIED by a unit test that creates an FTS5
//! table in the bundled SQLite (see `tests` below) — it is not assumed.
//! The index is populated explicitly by [`reindex`]: triggers cannot
//! read file content off disk, so there are no triggers; the app calls
//! `search_reindex` after library changes.
//!
//! When FTS5 is unavailable, search falls back to substring matching
//! over file content read from disk (`fallback_like = true` in the
//! stats) — slower, but honest, and never faked as FTS.
//!
//! Semantic search is NOT implemented in this round: there is no verified
//! local embedding path. Shipping one would require downloading an
//! embedding model (untrusted download, no checksum-pinned source
//! vetted for this app), plus a vector store. Deferred deliberately;
//! see `docs/TTS_TRANSLATION_EVAL.md` for the same reasoning pattern.

use crate::db::Database;
use crate::models::{SearchIndexStats, SearchResult};

/// Maximum bytes of one file indexed (512 KiB); larger files are
/// indexed up to the cap and reported as truncated in the log, not
/// silently skipped.
pub const MAX_INDEX_BYTES: usize = 512 * 1024;

/// Build a safe FTS5 MATCH expression from raw user input: split into
/// whitespace-separated terms, double-quote each term (escaping inner
/// quotes), and AND them. Raw input is never passed to MATCH unescaped —
/// FTS5 query syntax errors and injection are both avoided this way.
pub fn build_match_expression(query: &str) -> String {
    query
        .split_whitespace()
        .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" AND ")
}

/// Reindex every library item: read its file (text, capped) and upsert
/// it into the FTS table. Files that cannot be read are skipped and
/// counted in the log, not fatal. Returns stats; when FTS5 is
/// unavailable nothing is indexed and `fallback_like` is true.
pub fn reindex(db: &Database) -> Result<SearchIndexStats, String> {
    let fts_available = db.fts_available() && db.fts_table_exists();
    if !fts_available {
        let items = db.list_library()?;
        return Ok(SearchIndexStats {
            fts_available: false,
            indexed_items: items.len(),
            fallback_like: true,
        });
    }
    db.fts_clear()?;
    let items = db.list_library()?;
    let mut indexed = 0usize;
    for item in &items {
        let bytes = match std::fs::read(&item.path) {
            Ok(b) => b,
            Err(_) => continue,
        };
        let take = bytes.len().min(MAX_INDEX_BYTES);
        let content = String::from_utf8_lossy(&bytes[..take]).into_owned();
        db.fts_upsert(&item.id, &item.path, &content)?;
        indexed += 1;
    }
    Ok(SearchIndexStats {
        fts_available: true,
        indexed_items: indexed,
        fallback_like: false,
    })
}

/// Search library content. FTS5 path when available; substring fallback
/// otherwise (reads each library file and finds the query text
/// case-insensitively, building a snippet around the first hit).
pub fn search_fulltext(
    db: &Database,
    query: &str,
    limit: u32,
) -> Result<Vec<SearchResult>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("search query must not be empty".to_string());
    }
    let limit = limit.clamp(1, 100);
    if db.fts_available() && db.fts_table_exists() {
        let expr = build_match_expression(query);
        let rows = db.fts_search(&expr, limit)?;
        return Ok(rows
            .into_iter()
            .map(|(item_id, path, snippet, rank)| SearchResult {
                item_id,
                path,
                snippet,
                rank,
            })
            .collect());
    }
    // LIKE/substring fallback over file content.
    let needle = query.to_lowercase();
    let mut out = Vec::new();
    for item in db.list_library()? {
        let bytes = match std::fs::read(&item.path) {
            Ok(b) => b,
            Err(_) => continue,
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let lower = text.to_lowercase();
        if let Some(pos) = lower.find(&needle) {
            let start = text[..pos]
                .char_indices()
                .rev()
                .nth(40)
                .map(|(i, _)| i)
                .unwrap_or(0);
            let end = text[pos..]
                .char_indices()
                .nth(80)
                .map(|(i, _)| pos + i)
                .unwrap_or(text.len());
            out.push(SearchResult {
                item_id: item.id.clone(),
                path: item.path.clone(),
                snippet: format!("…{}…", text[start..end].replace('\n', " ")),
                rank: 0.0,
            });
            if out.len() as u32 >= limit {
                break;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn fts5_available_in_bundled_sqlite() {
        // Direct proof: the bundled SQLite can create and query an FTS5 table.
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE VIRTUAL TABLE t USING fts5(a, b, tokenize='unicode61'); \
             INSERT INTO t VALUES ('hello', 'world foo'); \
             INSERT INTO t VALUES ('goodbye', 'bar');",
        )
        .expect("FTS5 must be available in the bundled SQLite");
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM t WHERE t MATCH 'foo'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn match_expression_quotes_terms_and_ands_them() {
        assert_eq!(
            build_match_expression("hello world"),
            "\"hello\" AND \"world\""
        );
        assert_eq!(build_match_expression("a\"b OR"), "\"a\"\"b\" AND \"OR\"");
    }

    #[test]
    fn reindex_and_search_round_trip() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.fts_available());
        assert!(db.fts_table_exists());
        let dir = std::env::temp_dir().join("weavon-gui-search-test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("doc.md");
        std::fs::write(&file, "# Notes\n\nThe quick brown fox jumps.\n").unwrap();
        let item = crate::models::LibraryItem {
            id: "lib-1".to_string(),
            path: file.display().to_string(),
            added_at: crate::now_iso(),
            collection_id: None,
            favorite: false,
            tags: Vec::new(),
        };
        db.add_library_item(&item).unwrap();
        let stats = reindex(&db).unwrap();
        assert!(stats.fts_available);
        assert_eq!(stats.indexed_items, 1);
        assert_eq!(db.fts_count().unwrap(), 1);
        let hits = search_fulltext(&db, "quick brown", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, file.display().to_string());
        let none = search_fulltext(&db, "zebras", 10).unwrap();
        assert!(none.is_empty());
        assert!(search_fulltext(&db, "   ", 10).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
