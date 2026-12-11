use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use read_core::model::{BookFormat, ChapterInfo};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BookSourceKind {
    BooksRo,
    Upload,
}

impl BookSourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::BooksRo => "books_ro",
            Self::Upload => "upload",
        }
    }

    fn from_str(value: &str) -> Self {
        match value {
            "upload" => Self::Upload,
            _ => Self::BooksRo,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookSort {
    Recent,
    Title,
    Author,
    Size,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookSourceFilter {
    All,
    BooksRo,
    Upload,
}

impl BookSourceFilter {
    fn as_str(&self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::BooksRo => Some("books_ro"),
            Self::Upload => Some("upload"),
        }
    }
}

/// Restricts the library listing by whether a book is on a shelf.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ShelfAssignment {
    #[default]
    All,
    Assigned,
    Unassigned,
}

/// Filtering, ordering and pagination options for the library listing.
#[derive(Debug, Clone)]
pub struct BookQuery {
    pub text: Option<String>,
    pub format: Option<BookFormat>,
    pub source: BookSourceFilter,
    pub shelf: ShelfAssignment,
    pub sort: BookSort,
    pub descending: bool,
    pub limit: usize,
    pub offset: usize,
}

impl BookQuery {
    #[cfg(test)]
    pub fn simple(
        text: Option<&str>,
        format: Option<BookFormat>,
        limit: usize,
        offset: usize,
    ) -> Self {
        Self {
            text: text.map(str::to_string),
            format,
            source: BookSourceFilter::All,
            shelf: ShelfAssignment::All,
            sort: BookSort::Recent,
            descending: true,
            limit,
            offset,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookSummary {
    pub fingerprint: String,
    pub format: BookFormat,
    pub title: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
    pub file_size: u64,
    pub has_cover: bool,
    pub file_path: String,
    pub source_kind: BookSourceKind,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BookDetail {
    #[serde(flatten)]
    pub summary: BookSummary,
    pub chapters: Vec<ChapterInfo>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct BookUpdatePatch {
    pub title: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExcludedBook {
    pub fingerprint: String,
    pub file_path: String,
    pub title: String,
    pub excluded_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteOutcome {
    NotFound,
    ExcludedFromRo,
    DeletedUpload { removed_file: bool },
}

#[derive(Debug, Clone, Serialize)]
pub struct DailyStat {
    pub date: String,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BookStat {
    pub book_fingerprint: String,
    pub title: Option<String>,
    pub duration_ms: i64,
    pub session_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecentSession {
    pub id: String,
    pub book_fingerprint: Option<String>,
    pub title: Option<String>,
    pub is_local_only: bool,
    pub device_id: String,
    pub started_at: i64,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatsSummary {
    pub total_duration_ms: i64,
    pub session_count: i64,
    pub daily: Vec<DailyStat>,
    pub by_book: Vec<BookStat>,
    pub recent: Vec<RecentSession>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PushStats {
    pub progress: usize,
    pub annotations: usize,
    pub shelves: usize,
    pub shelf_folders: usize,
    pub shelf_items: usize,
    pub replace_rules: usize,
    pub reading_sessions: usize,
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

mod books;
mod stats;
mod sync_store;

impl Database {
    pub fn open(db_path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = db_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS books (
                fingerprint TEXT PRIMARY KEY,
                format TEXT NOT NULL,
                title TEXT NOT NULL,
                author TEXT,
                description TEXT,
                language TEXT,
                file_size INTEGER NOT NULL,
                has_cover INTEGER NOT NULL DEFAULT 0,
                cover_mime TEXT,
                file_path TEXT NOT NULL UNIQUE,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS book_chapters (
                book_fingerprint TEXT NOT NULL,
                chapter_index INTEGER NOT NULL,
                title TEXT NOT NULL,
                locator TEXT NOT NULL,
                byte_offset INTEGER,
                PRIMARY KEY (book_fingerprint, chapter_index),
                FOREIGN KEY (book_fingerprint) REFERENCES books(fingerprint) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS reading_progress (
                book_fingerprint TEXT PRIMARY KEY,
                device_id TEXT NOT NULL,
                device_name TEXT,
                anchor_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS annotations (
                id TEXT PRIMARY KEY,
                book_fingerprint TEXT NOT NULL,
                kind TEXT NOT NULL,
                anchor_start_json TEXT NOT NULL,
                anchor_end_json TEXT,
                quote TEXT,
                note TEXT,
                color TEXT,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                deleted_at INTEGER
            );

            CREATE TABLE IF NOT EXISTS excluded_books (
                fingerprint TEXT PRIMARY KEY,
                file_path TEXT NOT NULL,
                title TEXT NOT NULL,
                excluded_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS shelves (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                sort_order INTEGER NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL,
                deleted_at INTEGER
            );

            CREATE TABLE IF NOT EXISTS shelf_folders (
                id TEXT PRIMARY KEY,
                shelf_id TEXT NOT NULL,
                parent_folder_id TEXT,
                name TEXT NOT NULL,
                sort_order INTEGER NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL,
                deleted_at INTEGER
            );

            CREATE TABLE IF NOT EXISTS shelf_items (
                id TEXT PRIMARY KEY,
                shelf_id TEXT NOT NULL,
                folder_id TEXT,
                book_fingerprint TEXT NOT NULL,
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                deleted_at INTEGER
            );

            CREATE TABLE IF NOT EXISTS replace_rules (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                pattern TEXT NOT NULL,
                replacement TEXT NOT NULL,
                is_regex INTEGER NOT NULL,
                scope_fingerprint TEXT,
                enabled INTEGER NOT NULL,
                sort_order INTEGER NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL,
                deleted_at INTEGER
            );

            CREATE TABLE IF NOT EXISTS reading_sessions (
                id TEXT PRIMARY KEY,
                book_fingerprint TEXT,
                is_local_only INTEGER NOT NULL DEFAULT 0,
                device_id TEXT NOT NULL,
                started_at INTEGER NOT NULL,
                ended_at INTEGER NOT NULL,
                duration_ms INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_annotations_updated ON annotations(updated_at);
            CREATE INDEX IF NOT EXISTS idx_progress_updated ON reading_progress(updated_at);
            CREATE INDEX IF NOT EXISTS idx_shelf_folders_shelf ON shelf_folders(shelf_id);
            CREATE INDEX IF NOT EXISTS idx_shelf_items_shelf ON shelf_items(shelf_id);
            CREATE INDEX IF NOT EXISTS idx_sessions_started ON reading_sessions(started_at);
            CREATE INDEX IF NOT EXISTS idx_sessions_book ON reading_sessions(book_fingerprint);
            "#,
        )?;

        // Idempotent migration for databases created before upload support.
        let has_source_kind: bool = conn
            .prepare("PRAGMA table_info(books)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .iter()
            .any(|name| name == "source_kind");
        if !has_source_kind {
            conn.execute(
                "ALTER TABLE books ADD COLUMN source_kind TEXT NOT NULL DEFAULT 'books_ro'",
                [],
            )?;
        }

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_books_source ON books(source_kind)",
            [],
        )?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn get_setting(&self, key: &str) -> rusqlite::Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            rusqlite::params![key],
            |row| row.get(0),
        )
        .optional()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![key, value],
        )?;
        Ok(())
    }
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn row_to_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<BookSummary> {
    let fmt_str: String = row.get(1)?;
    let format = BookFormat::from_extension(&fmt_str).unwrap_or(BookFormat::Txt);
    let file_size: i64 = row.get(6)?;
    let has_cover: i64 = row.get(7)?;
    let source_kind: String = row.get(9)?;
    Ok(BookSummary {
        fingerprint: row.get(0)?,
        format,
        title: row.get(2)?,
        author: row.get(3)?,
        description: row.get(4)?,
        language: row.get(5)?,
        file_size: file_size as u64,
        has_cover: has_cover != 0,
        file_path: row.get(8)?,
        source_kind: BookSourceKind::from_str(&source_kind),
        updated_at: row.get(10)?,
    })
}

#[cfg(test)]
mod tests;
