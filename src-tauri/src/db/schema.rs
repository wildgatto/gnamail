use rusqlite::{Connection, Result};

/// Initialize SQLite in WAL mode with foreign keys enabled and create all GnáMail tables
/// plus FTS5 virtual table and sync triggers.
pub fn init_db(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        PRAGMA journal_mode = WAL;
        PRAGMA foreign_keys = ON;
        PRAGMA synchronous = NORMAL;

        CREATE TABLE IF NOT EXISTS accounts (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            email         TEXT NOT NULL UNIQUE,
            provider      TEXT NOT NULL DEFAULT 'imap',
            display_name  TEXT NOT NULL DEFAULT '',
            imap_host     TEXT NOT NULL,
            imap_port     INTEGER NOT NULL DEFAULT 993,
            smtp_host     TEXT NOT NULL DEFAULT '',
            smtp_port     INTEGER NOT NULL DEFAULT 465,
            caldav_url    TEXT NOT NULL DEFAULT '',
            signature     TEXT NOT NULL DEFAULT '',
            created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
        );

        CREATE TABLE IF NOT EXISTS folders (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            account_id    INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
            name          TEXT NOT NULL,
            role          TEXT NOT NULL DEFAULT 'custom',
            uidvalidity   INTEGER,
            unread_count  INTEGER NOT NULL DEFAULT 0,
            total_count   INTEGER NOT NULL DEFAULT 0,
            UNIQUE(account_id, name)
        );

        CREATE TABLE IF NOT EXISTS messages (
            id              INTEGER PRIMARY KEY AUTOINCREMENT,
            account_id      INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
            folder_id       INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
            uid             INTEGER NOT NULL,
            message_id      TEXT,
            thread_id       TEXT,
            subject         TEXT NOT NULL DEFAULT '',
            from_addr       TEXT NOT NULL DEFAULT '',
            to_addr         TEXT NOT NULL DEFAULT '',
            date_utc        TEXT NOT NULL DEFAULT '',
            snippet         TEXT NOT NULL DEFAULT '',
            body_text       TEXT NOT NULL DEFAULT '',
            body_html       TEXT,
            is_read         INTEGER NOT NULL DEFAULT 0,
            is_flagged      INTEGER NOT NULL DEFAULT 0,
            has_attachments INTEGER NOT NULL DEFAULT 0,
            UNIQUE(account_id, folder_id, uid)
        );

        CREATE INDEX IF NOT EXISTS idx_messages_folder_date
            ON messages(folder_id, date_utc DESC);

        CREATE TABLE IF NOT EXISTS attachments (
            id           INTEGER PRIMARY KEY AUTOINCREMENT,
            message_id   INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
            filename     TEXT NOT NULL,
            mime_type    TEXT NOT NULL DEFAULT 'application/octet-stream',
            size_bytes   INTEGER NOT NULL DEFAULT 0,
            content_id   TEXT,
            local_path   TEXT
        );

        CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
            subject,
            from_addr,
            body_text,
            content='messages',
            content_rowid='id'
        );

        CREATE TRIGGER IF NOT EXISTS messages_ai AFTER INSERT ON messages BEGIN
            INSERT INTO messages_fts(rowid, subject, from_addr, body_text)
            VALUES (new.id, new.subject, new.from_addr, new.body_text);
        END;

        CREATE TRIGGER IF NOT EXISTS messages_ad AFTER DELETE ON messages BEGIN
            INSERT INTO messages_fts(messages_fts, rowid, subject, from_addr, body_text)
            VALUES ('delete', old.id, old.subject, old.from_addr, old.body_text);
        END;

        CREATE TRIGGER IF NOT EXISTS messages_au AFTER UPDATE ON messages BEGIN
            INSERT INTO messages_fts(messages_fts, rowid, subject, from_addr, body_text)
            VALUES ('delete', old.id, old.subject, old.from_addr, old.body_text);
            INSERT INTO messages_fts(rowid, subject, from_addr, body_text)
            VALUES (new.id, new.subject, new.from_addr, new.body_text);
        END;

        CREATE TABLE IF NOT EXISTS sync_queue (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            account_id    INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
            action        TEXT NOT NULL,
            payload_json  TEXT NOT NULL,
            status        TEXT NOT NULL DEFAULT 'pending',
            retry_count   INTEGER NOT NULL DEFAULT 0,
            created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
            updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
        );

        CREATE TABLE IF NOT EXISTS calendar_events (
            id           INTEGER PRIMARY KEY AUTOINCREMENT,
            account_id   INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
            uid          TEXT NOT NULL,
            calendar_id  TEXT NOT NULL DEFAULT 'primary',
            summary      TEXT NOT NULL DEFAULT '',
            description  TEXT NOT NULL DEFAULT '',
            location     TEXT NOT NULL DEFAULT '',
            start_utc    TEXT NOT NULL,
            end_utc      TEXT NOT NULL,
            all_day      INTEGER NOT NULL DEFAULT 0,
            rrule        TEXT,
            etag         TEXT,
            UNIQUE(account_id, uid)
        );

        CREATE TABLE IF NOT EXISTS contacts (
            id           INTEGER PRIMARY KEY AUTOINCREMENT,
            account_id   INTEGER REFERENCES accounts(id) ON DELETE CASCADE,
            email        TEXT NOT NULL UNIQUE,
            display_name TEXT NOT NULL DEFAULT '',
            phone        TEXT NOT NULL DEFAULT '',
            organization TEXT NOT NULL DEFAULT '',
            source       TEXT NOT NULL DEFAULT 'manual',
            created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
        );

        CREATE TABLE IF NOT EXISTS drafts (
            id           INTEGER PRIMARY KEY AUTOINCREMENT,
            account_id   INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
            to_addr      TEXT NOT NULL DEFAULT '',
            cc_addr      TEXT NOT NULL DEFAULT '',
            bcc_addr     TEXT NOT NULL DEFAULT '',
            subject      TEXT NOT NULL DEFAULT '',
            body_text    TEXT NOT NULL DEFAULT '',
            body_html    TEXT,
            updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
        );

        CREATE TABLE IF NOT EXISTS mail_rules (
            id               INTEGER PRIMARY KEY AUTOINCREMENT,
            name             TEXT NOT NULL,
            field            TEXT NOT NULL DEFAULT 'from',
            pattern          TEXT NOT NULL,
            action           TEXT NOT NULL DEFAULT 'mark_read',
            target_folder_id INTEGER REFERENCES folders(id) ON DELETE SET NULL,
            enabled          INTEGER NOT NULL DEFAULT 1
        );

        CREATE TABLE IF NOT EXISTS snoozed_messages (
            id                 INTEGER PRIMARY KEY AUTOINCREMENT,
            message_id         INTEGER NOT NULL UNIQUE REFERENCES messages(id) ON DELETE CASCADE,
            wake_at_utc        TEXT NOT NULL,
            original_folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS scheduled_sends (
            id           INTEGER PRIMARY KEY AUTOINCREMENT,
            account_id   INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
            payload_json TEXT NOT NULL,
            send_at_utc  TEXT NOT NULL,
            status       TEXT NOT NULL DEFAULT 'pending'
        );

        CREATE INDEX IF NOT EXISTS idx_messages_thread_id
            ON messages(thread_id);
        "#,
    )?;

    // Idempotent migrations for existing databases created before SMTP support.
    let mut stmt = conn.prepare("PRAGMA table_info(accounts);")?;
    let cols: Vec<String> = stmt
        .query_map([], |row| row.get(1))?
        .collect::<Result<Vec<_>>>()?;
    if !cols.iter().any(|c| c == "smtp_host") {
        conn.execute(
            "ALTER TABLE accounts ADD COLUMN smtp_host TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !cols.iter().any(|c| c == "smtp_port") {
        conn.execute(
            "ALTER TABLE accounts ADD COLUMN smtp_port INTEGER NOT NULL DEFAULT 465",
            [],
        )?;
    }
    if !cols.iter().any(|c| c == "caldav_url") {
        conn.execute(
            "ALTER TABLE accounts ADD COLUMN caldav_url TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !cols.iter().any(|c| c == "signature") {
        conn.execute(
            "ALTER TABLE accounts ADD COLUMN signature TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }
    if !cols.iter().any(|c| c == "carddav_url") {
        conn.execute(
            "ALTER TABLE accounts ADD COLUMN carddav_url TEXT NOT NULL DEFAULT ''",
            [],
        )?;
    }

    // Idempotent migrations for messages columns.
    let mut msg_stmt = conn.prepare("PRAGMA table_info(messages);")?;
    let msg_cols: Vec<String> = msg_stmt
        .query_map([], |row| row.get(1))?
        .collect::<Result<Vec<_>>>()?;
    if !msg_cols.iter().any(|c| c == "list_unsubscribe") {
        conn.execute("ALTER TABLE messages ADD COLUMN list_unsubscribe TEXT", [])?;
    }

    // Idempotent migrations for calendar_events columns.
    let mut cal_stmt = conn.prepare("PRAGMA table_info(calendar_events);")?;
    let cal_cols: Vec<String> = cal_stmt
        .query_map([], |row| row.get(1))?
        .collect::<Result<Vec<_>>>()?;
    if !cal_cols.iter().any(|c| c == "calendar_id") {
        conn.execute(
            "ALTER TABLE calendar_events ADD COLUMN calendar_id TEXT NOT NULL DEFAULT 'primary'",
            [],
        )?;
    }
    if !cal_cols.iter().any(|c| c == "rrule") {
        conn.execute("ALTER TABLE calendar_events ADD COLUMN rrule TEXT", [])?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_initializes_with_fk_and_tables() {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_db(&conn).expect("init schema");

        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys;", [], |r| r.get(0))
            .expect("query foreign_keys");
        assert_eq!(fk, 1);

        let expected = [
            "accounts",
            "folders",
            "messages",
            "attachments",
            "messages_fts",
            "sync_queue",
            "calendar_events",
            "contacts",
        ];
        for table in expected {
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    [table],
                    |r| r.get(0),
                )
                .expect("check table");
            assert_eq!(exists, 1, "expected table {} to exist", table);
        }
    }
}
