use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use read_core::model::BookFormat;
use read_core::parser::parse_book_file;
use serde::Serialize;
use walkdir::WalkDir;

use crate::db::{BookSourceKind, Database};

#[derive(Debug, Serialize)]
pub struct ScanReport {
    pub scanned: usize,
    pub indexed: usize,
    pub excluded: usize,
    pub failed: usize,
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
    let mut report = ScanReport {
        scanned: 0,
        indexed: 0,
        excluded: 0,
        failed: 0,
    };

    let _ = std::fs::create_dir_all(covers_dir);
    scan_root(
        books_dir,
        covers_dir,
        db,
        BookSourceKind::BooksRo,
        true,
        &mut report,
    );
    scan_root(
        uploads_dir,
        covers_dir,
        db,
        BookSourceKind::Upload,
        false,
        &mut report,
    );
    report
}

fn scan_root(
    root: &Path,
    covers_dir: &Path,
    db: &Database,
    source_kind: BookSourceKind,
    warn_missing: bool,
    report: &mut ScanReport,
) {
    if !root.exists() {
        if warn_missing {
            tracing::warn!(path = %root.display(), "book library directory does not exist");
        }
        return;
    }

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

        report.scanned += 1;
        let path_str = path.to_string_lossy().into_owned();

        match parse_book_file(path) {
            Ok(parsed) => {
                if matches!(
                    db.is_excluded(&parsed.metadata.fingerprint, &path_str),
                    Ok(true)
                ) {
                    report.excluded += 1;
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
                    report.failed += 1;
                } else {
                    report.indexed += 1;
                }
            }
            Err(err) => {
                tracing::warn!(file = %path.display(), error = %err, "failed to parse book");
                report.failed += 1;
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
