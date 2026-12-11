use rusqlite::params;

use super::{now_millis, BookStat, DailyStat, Database, RecentSession, StatsSummary};

impl Database {
    pub fn get_stats(&self, days: u32) -> rusqlite::Result<StatsSummary> {
        let conn = self.conn.lock().unwrap();
        let days = days.clamp(1, 365) as i64;
        let now = now_millis();

        let (total_duration_ms, session_count): (i64, i64) = conn.query_row(
            "SELECT COALESCE(SUM(duration_ms), 0), COUNT(*) FROM reading_sessions",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;

        // Always return a complete day window so the web chart has a stable axis,
        // including days without any reading session (duration 0).
        let mut daily_stmt = conn.prepare(
            r#"
            WITH RECURSIVE span(day) AS (
                SELECT date(?1 / 1000, 'unixepoch', '-' || ?2 || ' days')
                UNION ALL
                SELECT date(day, '+1 day')
                FROM span
                WHERE day < date(?1 / 1000, 'unixepoch')
            )
            SELECT span.day, COALESCE(SUM(rs.duration_ms), 0)
            FROM span
            LEFT JOIN reading_sessions rs
              ON date(rs.started_at / 1000, 'unixepoch') = span.day
            GROUP BY span.day
            ORDER BY span.day ASC
            "#,
        )?;
        let daily = daily_stmt
            .query_map(params![now, days - 1], |row| {
                Ok(DailyStat {
                    date: row.get(0)?,
                    duration_ms: row.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut book_stmt = conn.prepare(
            r#"
            SELECT rs.book_fingerprint, b.title, SUM(rs.duration_ms), COUNT(*)
            FROM reading_sessions rs
            LEFT JOIN books b ON b.fingerprint = rs.book_fingerprint
            WHERE rs.book_fingerprint IS NOT NULL AND rs.is_local_only = 0
            GROUP BY rs.book_fingerprint
            ORDER BY SUM(rs.duration_ms) DESC
            "#,
        )?;
        let by_book = book_stmt
            .query_map([], |row| {
                Ok(BookStat {
                    book_fingerprint: row.get(0)?,
                    title: row.get(1)?,
                    duration_ms: row.get(2)?,
                    session_count: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut recent_stmt = conn.prepare(
            r#"
            SELECT rs.id, rs.book_fingerprint, b.title, rs.is_local_only, rs.device_id,
                   rs.started_at, rs.duration_ms
            FROM reading_sessions rs
            LEFT JOIN books b ON b.fingerprint = rs.book_fingerprint
            ORDER BY rs.started_at DESC
            LIMIT 20
            "#,
        )?;
        let recent = recent_stmt
            .query_map([], |row| {
                let is_local_only: i64 = row.get(3)?;
                Ok(RecentSession {
                    id: row.get(0)?,
                    book_fingerprint: row.get(1)?,
                    title: row.get(2)?,
                    is_local_only: is_local_only != 0,
                    device_id: row.get(4)?,
                    started_at: row.get(5)?,
                    duration_ms: row.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(StatsSummary {
            total_duration_ms,
            session_count,
            daily,
            by_book,
            recent,
        })
    }
}
