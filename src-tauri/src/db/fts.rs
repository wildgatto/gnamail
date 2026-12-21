use rusqlite::{params, Connection, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub id: i64,
    pub folder_id: i64,
    pub uid: u32,
    pub subject: String,
    pub from_addr: String,
    pub date_utc: String,
    pub snippet: String,
    pub is_read: bool,
    pub rank: f64,
}

/// Sanitize raw user input into a safe FTS5 query by quoting each whitespace-delimited token.
/// Prevents syntax errors from hyphenated words, unclosed quotes, colons, or trailing operators.
pub fn sanitize_fts_query(raw: &str) -> String {
    raw.split_whitespace()
        .filter_map(|token| {
            let escaped = token.replace('"', "\"\"");
            if escaped.is_empty() {
                None
            } else {
                Some(format!("\"{}\"", escaped))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Run an FTS5 full-text search across subject, from_addr, and body_text,
/// returning results ordered by BM25 relevance rank (lower is better in SQLite FTS5).
pub fn search_messages(
    conn: &Connection,
    query: &str,
    limit: usize,
) -> Result<Vec<SearchResult>> {
    let safe_query = sanitize_fts_query(query);
    if safe_query.is_empty() {
        return Ok(Vec::new());
    }

    let mut stmt = conn.prepare(
        r#"
        SELECT m.id, m.folder_id, m.uid, m.subject, m.from_addr, m.date_utc, m.snippet, m.is_read,
               bm25(messages_fts) AS rank
        FROM messages_fts
        JOIN messages m ON m.id = messages_fts.rowid
        WHERE messages_fts MATCH ?1
        ORDER BY rank ASC, m.date_utc DESC
        LIMIT ?2
        "#,
    )?;

    let rows = stmt.query_map(params![safe_query, limit as i64], |row| {
        Ok(SearchResult {
            id: row.get(0)?,
            folder_id: row.get(1)?,
            uid: row.get::<_, i64>(2)? as u32,
            subject: row.get(3)?,
            from_addr: row.get(4)?,
            date_utc: row.get(5)?,
            snippet: row.get(6)?,
            is_read: row.get::<_, i64>(7)? != 0,
            rank: row.get(8)?,
        })
    })?;

    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::queries::{clear_folder_messages, upsert_account, upsert_folder, upsert_message};
    use crate::db::schema::init_db;

    #[test]
    fn fts5_insert_update_delete_triggers_and_ranking() {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_db(&conn).expect("init db");

        let acct = upsert_account(&conn, "me@example.com", "purelymail", "imap.purelymail.com", 993)
            .expect("upsert account");
        let inbox = upsert_folder(&conn, acct, "INBOX", "inbox", Some(1), 0)
            .expect("upsert folder");

        upsert_message(
            &conn,
            acct,
            inbox,
            1,
            "Quarterly Rust Invoice",
            "billing@example.com",
            "2026-12-20T10:00:00Z",
            "Please find your invoice attached.",
            false,
        )
        .expect("insert msg 1");

        upsert_message(
            &conn,
            acct,
            inbox,
            2,
            "Lunch plans",
            "friend@example.com",
            "2026-12-21T10:00:00Z",
            "Want to grab tacos tomorrow?",
            true,
        )
        .expect("insert msg 2");

        let hits = search_messages(&conn, "invoice", 10).expect("search invoice");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].uid, 1);

        // Update trigger test
        upsert_message(
            &conn,
            acct,
            inbox,
            1,
            "Quarterly Rust Receipt",
            "billing@example.com",
            "2026-12-20T10:00:00Z",
            "Receipt confirmed.",
            true,
        )
        .expect("update msg 1");

        assert!(search_messages(&conn, "invoice", 10).unwrap().is_empty());
        assert_eq!(search_messages(&conn, "receipt", 10).unwrap().len(), 1);

        // Delete trigger test
        clear_folder_messages(&conn, inbox).expect("clear folder");
        assert!(search_messages(&conn, "receipt", 10).unwrap().is_empty());
    }

    #[test]
    fn fts5_handles_special_characters_without_syntax_error() {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_db(&conn).expect("init db");

        let acct = upsert_account(&conn, "me@example.com", "purelymail", "imap.purelymail.com", 993)
            .expect("upsert account");
        let inbox = upsert_folder(&conn, acct, "INBOX", "inbox", Some(1), 0)
            .expect("upsert folder");

        upsert_message(
            &conn,
            acct,
            inbox,
            1,
            "Follow-up: Q4 report",
            "boss@example.com",
            "2026-12-21T10:00:00Z",
            "See the follow-up notes.",
            false,
        )
        .expect("insert msg");

        for weird in ["follow-up", "\"unclosed", "report AND", "Q4:test", "OR"] {
            let res = search_messages(&conn, weird, 10);
            assert!(res.is_ok(), "query '{}' should not fail: {:?}", weird, res);
        }
        assert_eq!(search_messages(&conn, "follow-up", 10).unwrap().len(), 1);
    }
}
