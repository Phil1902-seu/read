use read_core::model::{BookMetadata, ChapterInfo};
#[cfg(test)]
use read_core::model::BookFormat;
use rusqlite::{params, OptionalExtension};

use super::{
    now_millis, non_empty, row_to_summary, BookDetail, BookQuery, BookSort, BookSourceKind,
    BookSummary, BookUpdatePatch, Database, DeleteOutcome, ExcludedBook, ShelfAssignment,
};

impl Database {
    pub fn upsert_book(
        &self,
        meta: &BookMetadata,
        file_path: &str,
        cover_mime: Option<&str>,
        source_kind: BookSourceKind,
        now_ms: i64,
    ) -> rusqlite::Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        // Remove stale row if another book previously occupied this path or fingerprint.
        tx.execute(
            "DELETE FROM books WHERE file_path = ?1 AND fingerprint != ?2",
            params![file_path, meta.fingerprint],
        )?;

        tx.execute(
            r#"
            INSERT INTO books (fingerprint, format, title, author, description, language, file_size, has_cover, cover_mime, file_path, source_kind, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            ON CONFLICT(fingerprint) DO UPDATE SET
                format = excluded.format,
                title = CASE WHEN books.title = '' THEN excluded.title ELSE books.title END,
                author = COALESCE(books.author, excluded.author),
                description = COALESCE(books.description, excluded.description),
                language = COALESCE(books.language, excluded.language),
                file_size = excluded.file_size,
                has_cover = MAX(books.has_cover, excluded.has_cover),
                cover_mime = COALESCE(books.cover_mime, excluded.cover_mime),
                file_path = excluded.file_path,
                source_kind = excluded.source_kind,
                updated_at = excluded.updated_at
            "#,
            params![
                meta.fingerprint,
                meta.format.as_str(),
                meta.title,
                meta.author,
                meta.description,
                meta.language,
                meta.file_size as i64,
                if meta.has_cover { 1 } else { 0 },
                cover_mime,
                file_path,
                source_kind.as_str(),
                now_ms
            ],
        )?;

        tx.execute(
            "DELETE FROM book_chapters WHERE book_fingerprint = ?1",
            params![meta.fingerprint],
        )?;

        {
            let mut stmt = tx.prepare(
                "INSERT INTO book_chapters (book_fingerprint, chapter_index, title, locator, byte_offset) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for ch in &meta.chapters {
                stmt.execute(params![
                    meta.fingerprint,
                    ch.index as i64,
                    ch.title,
                    ch.locator,
                    ch.byte_offset.map(|v| v as i64),
                ])?;
            }
        }

        tx.commit()
    }

    pub fn txt_book_files(&self) -> rusqlite::Result<Vec<(String, String)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT file_path, source_kind FROM books WHERE format = 'txt'")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.collect()
    }

    #[cfg(test)]
    pub fn list_books(
        &self,
        query: Option<&str>,
        format: Option<BookFormat>,
        limit: usize,
        offset: usize,
    ) -> rusqlite::Result<Vec<BookSummary>> {
        self.query_books(&BookQuery::simple(query, format, limit, offset))
    }

    pub fn query_books(&self, query: &BookQuery) -> rusqlite::Result<Vec<BookSummary>> {
        let conn = self.conn.lock().unwrap();
        let pattern = query
            .text
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(|q| format!("%{q}%"));
        let fmt_str = query.format.map(|f| f.as_str().to_string());
        let source_str = query.source.as_str();
        let shelf_code = match query.shelf {
            ShelfAssignment::All => 0,
            ShelfAssignment::Unassigned => 1,
            ShelfAssignment::Assigned => 2,
        };

        let order_by = match query.sort {
            BookSort::Recent => "updated_at",
            BookSort::Title => "title COLLATE NOCASE",
            BookSort::Author => "COALESCE(author, '') COLLATE NOCASE",
            BookSort::Size => "file_size",
        };
        let direction = if query.descending { "DESC" } else { "ASC" };
        let sql = format!(
            r#"
            SELECT fingerprint, format, title, author, description, language, file_size, has_cover, file_path, source_kind, updated_at
            FROM books
            WHERE (?1 IS NULL OR title LIKE ?1 OR COALESCE(author, '') LIKE ?1)
              AND (?2 IS NULL OR format = ?2)
              AND (?3 IS NULL OR source_kind = ?3)
              AND (?4 = 0
                   OR (?4 = 1 AND NOT EXISTS (
                        SELECT 1 FROM shelf_items si
                        WHERE si.book_fingerprint = books.fingerprint AND si.deleted_at IS NULL
                   ))
                   OR (?4 = 2 AND EXISTS (
                        SELECT 1 FROM shelf_items si
                        WHERE si.book_fingerprint = books.fingerprint AND si.deleted_at IS NULL
                   )))
            ORDER BY {order_by} {direction}, title COLLATE NOCASE ASC
            LIMIT ?5 OFFSET ?6
            "#
        );

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(
            params![
                pattern,
                fmt_str,
                source_str,
                shelf_code,
                query.limit as i64,
                query.offset as i64
            ],
            row_to_summary,
        )?;
        rows.collect()
    }

    pub fn count_books(&self, query: &BookQuery) -> rusqlite::Result<usize> {
        let conn = self.conn.lock().unwrap();
        let pattern = query
            .text
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(|q| format!("%{q}%"));
        let fmt_str = query.format.map(|f| f.as_str().to_string());
        let source_str = query.source.as_str();
        let shelf_code = match query.shelf {
            ShelfAssignment::All => 0,
            ShelfAssignment::Unassigned => 1,
            ShelfAssignment::Assigned => 2,
        };
        let total: i64 = conn.query_row(
            r#"
            SELECT COUNT(*)
            FROM books
            WHERE (?1 IS NULL OR title LIKE ?1 OR COALESCE(author, '') LIKE ?1)
              AND (?2 IS NULL OR format = ?2)
              AND (?3 IS NULL OR source_kind = ?3)
              AND (?4 = 0
                   OR (?4 = 1 AND NOT EXISTS (
                        SELECT 1 FROM shelf_items si
                        WHERE si.book_fingerprint = books.fingerprint AND si.deleted_at IS NULL
                   ))
                   OR (?4 = 2 AND EXISTS (
                        SELECT 1 FROM shelf_items si
                        WHERE si.book_fingerprint = books.fingerprint AND si.deleted_at IS NULL
                   )))
            "#,
            params![pattern, fmt_str, source_str, shelf_code],
            |row| row.get(0),
        )?;
        Ok(total as usize)
    }

    pub fn get_book(&self, fingerprint: &str) -> rusqlite::Result<Option<BookDetail>> {
        let conn = self.conn.lock().unwrap();
        let summary = conn
            .query_row(
                r#"
                SELECT fingerprint, format, title, author, description, language, file_size, has_cover, file_path, source_kind, updated_at
                FROM books WHERE fingerprint = ?1
                "#,
                params![fingerprint],
                row_to_summary,
            )
            .optional()?;

        let Some(summary) = summary else {
            return Ok(None);
        };

        let mut stmt = conn.prepare(
            "SELECT chapter_index, title, locator, byte_offset FROM book_chapters WHERE book_fingerprint = ?1 ORDER BY chapter_index ASC",
        )?;
        let chapters = stmt
            .query_map(params![fingerprint], |row| {
                let idx: i64 = row.get(0)?;
                let byte_offset: Option<i64> = row.get(3)?;
                Ok(ChapterInfo {
                    index: idx as usize,
                    title: row.get(1)?,
                    locator: row.get(2)?,
                    byte_offset: byte_offset.map(|v| v as u64),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(Some(BookDetail { summary, chapters }))
    }

    pub fn get_cover_mime(&self, fingerprint: &str) -> rusqlite::Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT cover_mime FROM books WHERE fingerprint = ?1",
            params![fingerprint],
            |row| row.get(0),
        )
        .optional()
        .map(|opt| opt.flatten())
    }

    pub fn update_book_metadata(
        &self,
        fingerprint: &str,
        patch: &BookUpdatePatch,
    ) -> rusqlite::Result<Option<BookSummary>> {
        let conn = self.conn.lock().unwrap();
        let Some(mut current) = conn
            .query_row(
                r#"
                SELECT fingerprint, format, title, author, description, language, file_size, has_cover, file_path, source_kind, updated_at
                FROM books WHERE fingerprint = ?1
                "#,
                params![fingerprint],
                row_to_summary,
            )
            .optional()?
        else {
            return Ok(None);
        };

        if let Some(title) = patch.title.as_ref().map(|value| value.trim()).filter(|v| !v.is_empty()) {
            current.title = title.to_string();
        }
        if let Some(author) = &patch.author {
            current.author = non_empty(author);
        }
        if let Some(description) = &patch.description {
            current.description = non_empty(description);
        }
        if let Some(language) = &patch.language {
            current.language = non_empty(language);
        }

        conn.execute(
            "UPDATE books SET title = ?2, author = ?3, description = ?4, language = ?5, updated_at = ?6 WHERE fingerprint = ?1",
            params![
                fingerprint,
                current.title,
                current.author,
                current.description,
                current.language,
                now_millis()
            ],
        )?;

        Ok(Some(current))
    }

    pub fn update_book_cover(
        &self,
        fingerprint: &str,
        cover_mime: &str,
    ) -> rusqlite::Result<bool> {
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "UPDATE books SET has_cover = 1, cover_mime = ?2, updated_at = ?3 WHERE fingerprint = ?1",
            params![fingerprint, cover_mime, now_millis()],
        )?;
        Ok(changed > 0)
    }

    pub fn delete_book(
        &self,
        fingerprint: &str,
        delete_disk_file: bool,
    ) -> rusqlite::Result<DeleteOutcome> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        let row: Option<(String, String, BookSourceKind)> = tx
            .query_row(
                "SELECT title, file_path, source_kind FROM books WHERE fingerprint = ?1",
                params![fingerprint],
                |row| {
                    let kind: String = row.get(2)?;
                    Ok((row.get(0)?, row.get(1)?, BookSourceKind::from_str(&kind)))
                },
            )
            .optional()?;

        let Some((title, file_path, source_kind)) = row else {
            return Ok(DeleteOutcome::NotFound);
        };

        tx.execute(
            "DELETE FROM books WHERE fingerprint = ?1",
            params![fingerprint],
        )?;

        match source_kind {
            BookSourceKind::BooksRo => {
                tx.execute(
                    "INSERT INTO excluded_books (fingerprint, file_path, title, excluded_at)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(fingerprint) DO UPDATE SET
                        file_path = excluded.file_path,
                        title = excluded.title,
                        excluded_at = excluded.excluded_at",
                    params![fingerprint, file_path, title, now_millis()],
                )?;
                tx.commit()?;
                Ok(DeleteOutcome::ExcludedFromRo)
            }
            BookSourceKind::Upload => {
                tx.commit()?;
                let removed_file = if delete_disk_file {
                    std::fs::remove_file(&file_path).is_ok()
                } else {
                    false
                };
                Ok(DeleteOutcome::DeletedUpload { removed_file })
            }
        }
    }

    pub fn restore_excluded_book(&self, fingerprint: &str) -> rusqlite::Result<bool> {
        let conn = self.conn.lock().unwrap();
        let changed = conn.execute(
            "DELETE FROM excluded_books WHERE fingerprint = ?1",
            params![fingerprint],
        )?;
        Ok(changed > 0)
    }

    pub fn list_excluded_books(&self) -> rusqlite::Result<Vec<ExcludedBook>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT fingerprint, file_path, title, excluded_at FROM excluded_books ORDER BY excluded_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ExcludedBook {
                fingerprint: row.get(0)?,
                file_path: row.get(1)?,
                title: row.get(2)?,
                excluded_at: row.get(3)?,
            })
        })?;
        rows.collect()
    }

    pub fn is_excluded(&self, fingerprint: &str, file_path: &str) -> rusqlite::Result<bool> {
        let conn = self.conn.lock().unwrap();
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM excluded_books WHERE fingerprint = ?1 OR file_path = ?2 LIMIT 1",
                params![fingerprint, file_path],
                |row| row.get(0),
            )
            .optional()?;
        Ok(exists.is_some())
    }
}
