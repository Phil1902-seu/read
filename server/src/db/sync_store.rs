use std::collections::HashSet;

use read_core::cleaning::ReplaceRule;
use read_core::sync::{
    merge_shelf_folders, Annotation, ReadingProgress, ReadingSession, ShelfFolder, ShelfItem,
    SyncPayload, VirtualShelf,
};
use rusqlite::{params, Connection};

use super::{Database, PushStats};

impl Database {
    pub fn pull_sync(&self, since_ms: i64) -> rusqlite::Result<SyncPayload> {
        let conn = self.conn.lock().unwrap();

        let mut prog_stmt = conn.prepare(
            "SELECT book_fingerprint, device_id, device_name, anchor_json, updated_at FROM reading_progress WHERE updated_at > ?1",
        )?;
        let progress = prog_stmt
            .query_map(params![since_ms], |row| {
                let anchor_json: String = row.get(3)?;
                let anchor = serde_json::from_str(&anchor_json).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        3,
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    )
                })?;
                Ok(ReadingProgress {
                    book_fingerprint: row.get(0)?,
                    device_id: row.get(1)?,
                    device_name: row.get(2)?,
                    anchor,
                    updated_at: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut ann_stmt = conn.prepare(
            "SELECT id, book_fingerprint, kind, anchor_start_json, anchor_end_json, quote, note, color, created_at, updated_at, deleted_at FROM annotations WHERE updated_at > ?1",
        )?;
        let annotations = ann_stmt
            .query_map(params![since_ms], |row| {
                let kind_str: String = row.get(2)?;
                let kind = serde_json::from_str(&format!("\"{kind_str}\"")).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        2,
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    )
                })?;
                let start_json: String = row.get(3)?;
                let anchor_start = serde_json::from_str(&start_json).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        3,
                        rusqlite::types::Type::Text,
                        Box::new(e),
                    )
                })?;
                let end_json: Option<String> = row.get(4)?;
                let anchor_end = end_json
                    .as_deref()
                    .map(serde_json::from_str)
                    .transpose()
                    .map_err(|e| {
                        rusqlite::Error::FromSqlConversionFailure(
                            4,
                            rusqlite::types::Type::Text,
                            Box::new(e),
                        )
                    })?;

                Ok(Annotation {
                    id: row.get(0)?,
                    book_fingerprint: row.get(1)?,
                    kind,
                    anchor_start,
                    anchor_end,
                    quote: row.get(5)?,
                    note: row.get(6)?,
                    color: row.get(7)?,
                    created_at: row.get(8)?,
                    updated_at: row.get(9)?,
                    deleted_at: row.get(10)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let shelves = query_shelves(&conn, since_ms)?;
        let shelf_folders = query_shelf_folders(&conn, since_ms)?;
        let shelf_items = query_shelf_items(&conn, since_ms)?;
        let replace_rules = query_replace_rules(&conn, since_ms)?;
        let reading_sessions = query_reading_sessions(&conn, since_ms)?;

        Ok(SyncPayload {
            progress,
            annotations,
            shelves,
            shelf_folders,
            shelf_items,
            replace_rules,
            reading_sessions,
        })
    }

    pub fn push_sync(&self, payload: &SyncPayload) -> rusqlite::Result<PushStats> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let mut stats = PushStats::default();

        for p in &payload.progress {
            let anchor_json = serde_json::to_string(&p.anchor).unwrap_or_default();
            stats.progress += tx.execute(
                r#"
                INSERT INTO reading_progress (book_fingerprint, device_id, device_name, anchor_json, updated_at)
                VALUES (?1, ?2, ?3, ?4, ?5)
                ON CONFLICT(book_fingerprint) DO UPDATE SET
                    device_id = excluded.device_id,
                    device_name = excluded.device_name,
                    anchor_json = excluded.anchor_json,
                    updated_at = excluded.updated_at
                WHERE excluded.updated_at > reading_progress.updated_at
                "#,
                params![
                    p.book_fingerprint,
                    p.device_id,
                    p.device_name,
                    anchor_json,
                    p.updated_at
                ],
            )?;
        }

        for a in &payload.annotations {
            let kind_str = match a.kind {
                read_core::sync::AnnotationKind::Bookmark => "bookmark",
                read_core::sync::AnnotationKind::Highlight => "highlight",
            };
            let start_json = serde_json::to_string(&a.anchor_start).unwrap_or_default();
            let end_json = a
                .anchor_end
                .as_ref()
                .map(|e| serde_json::to_string(e).unwrap_or_default());

            stats.annotations += tx.execute(
                r#"
                INSERT INTO annotations (id, book_fingerprint, kind, anchor_start_json, anchor_end_json, quote, note, color, created_at, updated_at, deleted_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                ON CONFLICT(id) DO UPDATE SET
                    kind = excluded.kind,
                    anchor_start_json = excluded.anchor_start_json,
                    anchor_end_json = excluded.anchor_end_json,
                    quote = excluded.quote,
                    note = excluded.note,
                    color = excluded.color,
                    updated_at = excluded.updated_at,
                    deleted_at = excluded.deleted_at
                WHERE excluded.updated_at > annotations.updated_at
                "#,
                params![
                    a.id,
                    a.book_fingerprint,
                    kind_str,
                    start_json,
                    end_json,
                    a.quote,
                    a.note,
                    a.color,
                    a.created_at,
                    a.updated_at,
                    a.deleted_at
                ],
            )?;
        }

        for shelf in &payload.shelves {
            stats.shelves += tx.execute(
                r#"
                INSERT INTO shelves (id, name, sort_order, updated_at, deleted_at)
                VALUES (?1, ?2, ?3, ?4, ?5)
                ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name,
                    sort_order = excluded.sort_order,
                    updated_at = excluded.updated_at,
                    deleted_at = excluded.deleted_at
                WHERE excluded.updated_at > shelves.updated_at
                "#,
                params![
                    shelf.id,
                    shelf.name,
                    shelf.sort_order,
                    shelf.updated_at,
                    shelf.deleted_at
                ],
            )?;
        }

        for item in &payload.shelf_items {
            stats.shelf_items += tx.execute(
                r#"
                INSERT INTO shelf_items (id, shelf_id, folder_id, book_fingerprint, sort_order, created_at, updated_at, deleted_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ON CONFLICT(id) DO UPDATE SET
                    shelf_id = excluded.shelf_id,
                    folder_id = excluded.folder_id,
                    book_fingerprint = excluded.book_fingerprint,
                    sort_order = excluded.sort_order,
                    updated_at = excluded.updated_at,
                    deleted_at = excluded.deleted_at
                WHERE excluded.updated_at > shelf_items.updated_at
                "#,
                params![
                    item.id,
                    item.shelf_id,
                    item.folder_id,
                    item.book_fingerprint,
                    item.sort_order,
                    item.created_at,
                    item.updated_at,
                    item.deleted_at
                ],
            )?;
        }

        for rule in &payload.replace_rules {
            stats.replace_rules += tx.execute(
                r#"
                INSERT INTO replace_rules (id, name, pattern, replacement, is_regex, scope_fingerprint, enabled, sort_order, updated_at, deleted_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name,
                    pattern = excluded.pattern,
                    replacement = excluded.replacement,
                    is_regex = excluded.is_regex,
                    scope_fingerprint = excluded.scope_fingerprint,
                    enabled = excluded.enabled,
                    sort_order = excluded.sort_order,
                    updated_at = excluded.updated_at,
                    deleted_at = excluded.deleted_at
                WHERE excluded.updated_at > replace_rules.updated_at
                "#,
                params![
                    rule.id,
                    rule.name,
                    rule.pattern,
                    rule.replacement,
                    rule.is_regex as i64,
                    rule.scope_fingerprint,
                    rule.enabled as i64,
                    rule.sort_order,
                    rule.updated_at,
                    rule.deleted_at
                ],
            )?;
        }

        for session in &payload.reading_sessions {
            // Privacy boundary: phone-only books never link a fingerprint on the NAS.
            let fingerprint = if session.is_local_only {
                None
            } else {
                session.book_fingerprint.clone()
            };
            stats.reading_sessions += tx.execute(
                r#"
                INSERT INTO reading_sessions (id, book_fingerprint, is_local_only, device_id, started_at, ended_at, duration_ms, updated_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ON CONFLICT(id) DO UPDATE SET
                    book_fingerprint = excluded.book_fingerprint,
                    is_local_only = excluded.is_local_only,
                    device_id = excluded.device_id,
                    started_at = excluded.started_at,
                    ended_at = excluded.ended_at,
                    duration_ms = excluded.duration_ms,
                    updated_at = excluded.updated_at
                WHERE excluded.updated_at > reading_sessions.updated_at
                "#,
                params![
                    session.id,
                    fingerprint,
                    session.is_local_only as i64,
                    session.device_id,
                    session.started_at,
                    session.ended_at,
                    session.duration_ms,
                    session.updated_at
                ],
            )?;
        }

        // Merge folders per shelf and break concurrent re-parenting cycles.
        let affected_shelves: HashSet<&str> = payload
            .shelf_folders
            .iter()
            .map(|folder| folder.shelf_id.as_str())
            .collect();
        for shelf_id in affected_shelves {
            let existing = query_shelf_folders_by_shelf(&tx, shelf_id)?;
            let incoming: Vec<ShelfFolder> = payload
                .shelf_folders
                .iter()
                .filter(|folder| folder.shelf_id == shelf_id)
                .cloned()
                .collect();
            let merged = merge_shelf_folders(&existing, &incoming);
            for folder in &merged {
                stats.shelf_folders += tx.execute(
                    r#"
                    INSERT INTO shelf_folders (id, shelf_id, parent_folder_id, name, sort_order, updated_at, deleted_at)
                    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                    ON CONFLICT(id) DO UPDATE SET
                        shelf_id = excluded.shelf_id,
                        parent_folder_id = excluded.parent_folder_id,
                        name = excluded.name,
                        sort_order = excluded.sort_order,
                        updated_at = excluded.updated_at,
                        deleted_at = excluded.deleted_at
                    WHERE shelf_folders.parent_folder_id IS NOT excluded.parent_folder_id
                       OR shelf_folders.name != excluded.name
                       OR shelf_folders.sort_order != excluded.sort_order
                       OR shelf_folders.updated_at != excluded.updated_at
                       OR shelf_folders.deleted_at IS NOT excluded.deleted_at
                    "#,
                    params![
                        folder.id,
                        folder.shelf_id,
                        folder.parent_folder_id,
                        folder.name,
                        folder.sort_order,
                        folder.updated_at,
                        folder.deleted_at
                    ],
                )?;
            }
        }

        tx.commit()?;
        Ok(stats)
    }
}

fn query_shelves(conn: &Connection, since_ms: i64) -> rusqlite::Result<Vec<VirtualShelf>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, sort_order, updated_at, deleted_at FROM shelves WHERE updated_at > ?1",
    )?;
    let rows = stmt.query_map(params![since_ms], |row| {
        Ok(VirtualShelf {
            id: row.get(0)?,
            name: row.get(1)?,
            sort_order: row.get(2)?,
            updated_at: row.get(3)?,
            deleted_at: row.get(4)?,
        })
    })?;
    rows.collect()
}

fn query_shelf_folders(conn: &Connection, since_ms: i64) -> rusqlite::Result<Vec<ShelfFolder>> {
    let mut stmt = conn.prepare(
        "SELECT id, shelf_id, parent_folder_id, name, sort_order, updated_at, deleted_at FROM shelf_folders WHERE updated_at > ?1",
    )?;
    let rows = stmt.query_map(params![since_ms], |row| {
        Ok(ShelfFolder {
            id: row.get(0)?,
            shelf_id: row.get(1)?,
            parent_folder_id: row.get(2)?,
            name: row.get(3)?,
            sort_order: row.get(4)?,
            updated_at: row.get(5)?,
            deleted_at: row.get(6)?,
        })
    })?;
    rows.collect()
}

fn query_shelf_folders_by_shelf(
    conn: &Connection,
    shelf_id: &str,
) -> rusqlite::Result<Vec<ShelfFolder>> {
    let mut stmt = conn.prepare(
        "SELECT id, shelf_id, parent_folder_id, name, sort_order, updated_at, deleted_at FROM shelf_folders WHERE shelf_id = ?1",
    )?;
    let rows = stmt.query_map(params![shelf_id], |row| {
        Ok(ShelfFolder {
            id: row.get(0)?,
            shelf_id: row.get(1)?,
            parent_folder_id: row.get(2)?,
            name: row.get(3)?,
            sort_order: row.get(4)?,
            updated_at: row.get(5)?,
            deleted_at: row.get(6)?,
        })
    })?;
    rows.collect()
}

fn query_shelf_items(conn: &Connection, since_ms: i64) -> rusqlite::Result<Vec<ShelfItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, shelf_id, folder_id, book_fingerprint, sort_order, created_at, updated_at, deleted_at FROM shelf_items WHERE updated_at > ?1",
    )?;
    let rows = stmt.query_map(params![since_ms], |row| {
        Ok(ShelfItem {
            id: row.get(0)?,
            shelf_id: row.get(1)?,
            folder_id: row.get(2)?,
            book_fingerprint: row.get(3)?,
            sort_order: row.get(4)?,
            created_at: row.get(5)?,
            updated_at: row.get(6)?,
            deleted_at: row.get(7)?,
        })
    })?;
    rows.collect()
}

fn query_replace_rules(conn: &Connection, since_ms: i64) -> rusqlite::Result<Vec<ReplaceRule>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, pattern, replacement, is_regex, scope_fingerprint, enabled, sort_order, updated_at, deleted_at FROM replace_rules WHERE updated_at > ?1",
    )?;
    let rows = stmt.query_map(params![since_ms], |row| {
        let is_regex: i64 = row.get(4)?;
        let enabled: i64 = row.get(6)?;
        Ok(ReplaceRule {
            id: row.get(0)?,
            name: row.get(1)?,
            pattern: row.get(2)?,
            replacement: row.get(3)?,
            is_regex: is_regex != 0,
            scope_fingerprint: row.get(5)?,
            enabled: enabled != 0,
            sort_order: row.get(7)?,
            updated_at: row.get(8)?,
            deleted_at: row.get(9)?,
        })
    })?;
    rows.collect()
}

fn query_reading_sessions(
    conn: &Connection,
    since_ms: i64,
) -> rusqlite::Result<Vec<ReadingSession>> {
    let mut stmt = conn.prepare(
        "SELECT id, book_fingerprint, is_local_only, device_id, started_at, ended_at, duration_ms, updated_at FROM reading_sessions WHERE updated_at > ?1",
    )?;
    let rows = stmt.query_map(params![since_ms], |row| {
        let is_local_only: i64 = row.get(2)?;
        Ok(ReadingSession {
            id: row.get(0)?,
            book_fingerprint: row.get(1)?,
            is_local_only: is_local_only != 0,
            device_id: row.get(3)?,
            started_at: row.get(4)?,
            ended_at: row.get(5)?,
            duration_ms: row.get(6)?,
            updated_at: row.get(7)?,
        })
    })?;
    rows.collect()
}
