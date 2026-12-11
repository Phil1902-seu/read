use rusqlite::params;

use super::{now_millis, BookStat, DailyStat, Database, StatsSummary};

impl Database {
    pub fn get_stats(&self, days: u32) -> rusqlite::Result<StatsSummary> {
        let conn = self.conn.lock().unwrap();

        let (total_duration_ms, session_count): (i64, i64) = conn.query_row(
            "SELECT COALESCE(SUM(duration_ms), 0), COUNT(*) FROM reading_sessions",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;

        let cutoff = now_millis() - (days as i64) * 86_400_000;
        let mut daily_stmt = conn.prepare(
            r#"
            SELECT strftime('%Y-%m-%d', started_at / 1000, 'unixepoch') AS day,
                   COALESCE(SUM(duration_ms), 0)
            FROM reading_sessions
            WHERE started_at >= ?1
            GROUP BY day
            ORDER BY day ASC
            "#,
        )?;
        let daily = daily_stmt
            .query_map(params![cutoff], |row| {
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

        Ok(StatsSummary {
            total_duration_ms,
            session_count,
            daily,
            by_book,
        })
    }
}
