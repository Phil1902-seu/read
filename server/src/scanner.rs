use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use read_core::model::BookFormat;
use read_core::parser::parse_book_file_with_rule;
use serde::Serialize;
use walkdir::WalkDir;

use crate::db::{BookSourceKind, Database};

#[derive(Debug, Clone, Serialize)]
pub struct ScanReport {
    pub scanned: usize,
    pub indexed: usize,
    pub excluded: usize,
    pub failed: usize,
}

/// Live counters updated while a scan is running, so the web console can show
/// progress without waiting for the whole scan to finish.
#[derive(Debug, Default)]
pub struct ScanProgress {
    scanned: AtomicUsize,
    indexed: AtomicUsize,
    excluded: AtomicUsize,
    failed: AtomicUsize,
}

impl ScanProgress {
    pub fn reset(&self) {
        self.scanned.store(0, Ordering::Relaxed);
        self.indexed.store(0, Ordering::Relaxed);
        self.excluded.store(0, Ordering::Relaxed);
        self.failed.store(0, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> ScanReport {
        ScanReport {
            scanned: self.scanned.load(Ordering::Relaxed),
            indexed: self.indexed.load(Ordering::Relaxed),
            excluded: self.excluded.load(Ordering::Relaxed),
            failed: self.failed.load(Ordering::Relaxed),
        }
    }
}

pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Scans the read-only library (`/books`) and the writable upload directory
/// (`/data/uploads`), indexing both through the same `rf1` fingerprint.
pub fn scan_libraries(
    books_dir: &Path,
    uploads_dir: &Path,
    covers_dir: &Path,
    db: &Database,
) -> ScanReport {
    scan_libraries_tracked(
        books_dir,
        uploads_dir,
        covers_dir,
        db,
        &ScanProgress::default(),
    )
}

/// Same as [`scan_libraries`], but reports counters through `progress` while
/// the scan is still running.
pub fn scan_libraries_tracked(
    books_dir: &Path,
    uploads_dir: &Path,
    covers_dir: &Path,
    db: &Database,
    progress: &ScanProgress,
) -> ScanReport {
    let _ = std::fs::create_dir_all(covers_dir);
    scan_root(
        books_dir,
        covers_dir,
        db,
        BookSourceKind::BooksRo,
        true,
        progress,
    );
    scan_root(
        uploads_dir,
        covers_dir,
        db,
        BookSourceKind::Upload,
        false,
        progress,
    );
    progress.snapshot()
}

fn scan_root(
    root: &Path,
    covers_dir: &Path,
    db: &Database,
    source_kind: BookSourceKind,
    warn_missing: bool,
    progress: &ScanProgress,
) {
    if !root.exists() {
        if warn_missing {
            tracing::warn!(path = %root.display(), "book library directory does not exist");
        }
        return;
    }

    let txt_rule = db
        .get_setting("txt_chapter_rule")
        .ok()
        .flatten()
        .filter(|r| !r.trim().is_empty());

    for entry in WalkDir::new(root).follow_links(true).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if BookFormat::from_extension(ext).is_none() {
            continue;
        }

        progress.scanned.fetch_add(1, Ordering::Relaxed);
        let path_str = path.to_string_lossy().into_owned();

        match parse_book_file_with_rule(path, txt_rule.as_deref()) {
            Ok(parsed) => {
                if matches!(
                    db.is_excluded(&parsed.metadata.fingerprint, &path_str),
                    Ok(true)
                ) {
                    progress.excluded.fetch_add(1, Ordering::Relaxed);
                    continue;
                }

                let mut cover_mime = None;
                if let Some((bytes, mime)) = parsed.cover_bytes {
                    let cover_path = covers_dir.join(&parsed.metadata.fingerprint);
                    if let Err(err) = std::fs::write(&cover_path, bytes) {
                        tracing::warn!(error = %err, "failed to write cover cache");
                    } else {
                        cover_mime = Some(mime);
                    }
                }

                if let Err(err) = db.upsert_book(
                    &parsed.metadata,
                    &path_str,
                    cover_mime.as_deref(),
                    source_kind,
                    now_millis(),
                ) {
                    tracing::warn!(file = %path_str, error = %err, "failed to upsert book");
                    progress.failed.fetch_add(1, Ordering::Relaxed);
                } else {
                    progress.indexed.fetch_add(1, Ordering::Relaxed);
                }
            }
            Err(err) => {
                tracing::warn!(file = %path.display(), error = %err, "failed to parse book");
                progress.failed.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::DeleteOutcome;

    #[test]
    fn excluded_books_survive_rescan_until_restored() {
        let dir = std::env::temp_dir().join("read_test_excluded_scan");
        let _ = std::fs::remove_dir_all(&dir);
        let books_dir = dir.join("books");
        let uploads_dir = dir.join("uploads");
        let covers_dir = dir.join("covers");
        std::fs::create_dir_all(&books_dir).unwrap();
        std::fs::create_dir_all(&uploads_dir).unwrap();
        std::fs::write(books_dir.join("sample.txt"), "第一章 开头\n内容").unwrap();
        let db = Database::open(&dir.join("read.db")).unwrap();

        let r1 = scan_libraries(&books_dir, &uploads_dir, &covers_dir, &db);
        assert_eq!(r1.indexed, 1);
        let fp = db.list_books(None, None, 10, 0).unwrap()[0].fingerprint.clone();

        assert_eq!(
            db.delete_book(&fp, false).unwrap(),
            DeleteOutcome::ExcludedFromRo
        );
        let r2 = scan_libraries(&books_dir, &uploads_dir, &covers_dir, &db);
        assert_eq!(r2.indexed, 0);
        assert_eq!(r2.excluded, 1);
        assert!(db.list_books(None, None, 10, 0).unwrap().is_empty());

        assert!(db.restore_excluded_book(&fp).unwrap());
        let r3 = scan_libraries(&books_dir, &uploads_dir, &covers_dir, &db);
        assert_eq!(r3.indexed, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scans_uploads_and_tags_source_kind() {
        let dir = std::env::temp_dir().join("read_test_dual_root_scan");
        let _ = std::fs::remove_dir_all(&dir);
        let books_dir = dir.join("books");
        let uploads_dir = dir.join("uploads");
        let covers_dir = dir.join("covers");
        std::fs::create_dir_all(&books_dir).unwrap();
        std::fs::create_dir_all(&uploads_dir).unwrap();
        std::fs::write(books_dir.join("ro.txt"), "第一章 甲\n只读").unwrap();
        std::fs::write(uploads_dir.join("up.txt"), "第一章 乙\n上传").unwrap();
        let db = Database::open(&dir.join("read.db")).unwrap();

        let report = scan_libraries(&books_dir, &uploads_dir, &covers_dir, &db);
        assert_eq!(report.indexed, 2);

        let books = db.list_books(None, None, 10, 0).unwrap();
        let ro = books
            .iter()
            .find(|book| book.file_path.contains("books/ro.txt"))
            .unwrap();
        let up = books
            .iter()
            .find(|book| book.file_path.contains("uploads/up.txt"))
            .unwrap();
        assert_eq!(ro.source_kind, BookSourceKind::BooksRo);
        assert_eq!(up.source_kind, BookSourceKind::Upload);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
