use rusqlite::{params, Connection, OptionalExtension, Result};
use serde::{Deserialize, Serialize};

use crate::mail::pimalaya_client::EnvelopeSummary;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderRecord {
    pub id: i64,
    pub account_id: i64,
    pub name: String,
    pub role: String,
    pub uidvalidity: Option<u32>,
    pub unread_count: u32,
    pub total_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedMessage {
    pub id: i64,
    pub account_id: i64,
    pub folder_id: i64,
    pub uid: u32,
    pub subject: String,
    pub from_addr: String,
    pub date_utc: String,
    pub snippet: String,
    pub is_read: bool,
    pub is_flagged: bool,
    pub has_attachments: bool,
}

pub fn upsert_account(
    conn: &Connection,
    email: &str,
    provider: &str,
    imap_host: &str,
    imap_port: u16,
) -> Result<i64> {
    conn.execute(
        r#"
        INSERT INTO accounts (email, provider, imap_host, imap_port)
        VALUES (?1, ?2, ?3, ?4)
        ON CONFLICT(email) DO UPDATE SET
            provider = excluded.provider,
            imap_host = excluded.imap_host,
            imap_port = excluded.imap_port
        "#,
        params![email, provider, imap_host, imap_port],
    )?;
    conn.query_row(
        "SELECT id FROM accounts WHERE email = ?1",
        params![email],
        |r| r.get(0),
    )
}

pub fn upsert_folder(
    conn: &Connection,
    account_id: i64,
    name: &str,
    role: &str,
    uidvalidity: Option<u32>,
    unread_count: u32,
) -> Result<i64> {
    conn.execute(
        r#"
        INSERT INTO folders (account_id, name, role, uidvalidity, unread_count)
        VALUES (?1, ?2, ?3, ?4, ?5)
        ON CONFLICT(account_id, name) DO UPDATE SET
            role = excluded.role,
            uidvalidity = COALESCE(excluded.uidvalidity, folders.uidvalidity),
            unread_count = excluded.unread_count
        "#,
        params![
            account_id,
            name,
            role,
            uidvalidity.map(|v| v as i64),
            unread_count as i64
        ],
    )?;
    conn.query_row(
        "SELECT id FROM folders WHERE account_id = ?1 AND name = ?2",
        params![account_id, name],
        |r| r.get(0),
    )
}

pub fn get_folder_uidvalidity(conn: &Connection, folder_id: i64) -> Result<Option<u32>> {
    let val: Option<Option<i64>> = conn
        .query_row(
            "SELECT uidvalidity FROM folders WHERE id = ?1",
            params![folder_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(val.flatten().map(|v| v as u32))
}

pub fn set_folder_uidvalidity(
    conn: &Connection,
    folder_id: i64,
    uidvalidity: u32,
) -> Result<()> {
    conn.execute(
        "UPDATE folders SET uidvalidity = ?1 WHERE id = ?2",
        params![uidvalidity as i64, folder_id],
    )?;
    Ok(())
}

pub fn clear_folder_messages(conn: &Connection, folder_id: i64) -> Result<usize> {
    conn.execute(
        "DELETE FROM messages WHERE folder_id = ?1",
        params![folder_id],
    )
}

pub fn upsert_envelope(
    conn: &Connection,
    account_id: i64,
    folder_id: i64,
    env: &EnvelopeSummary,
) -> Result<bool> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM messages WHERE account_id = ?1 AND folder_id = ?2 AND uid = ?3",
            params![account_id, folder_id, env.uid as i64],
            |r| r.get(0),
        )
        .optional()?;

    conn.execute(
        r#"
        INSERT INTO messages (account_id, folder_id, uid, subject, from_addr, date_utc, is_read)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        ON CONFLICT(account_id, folder_id, uid) DO UPDATE SET
            subject = excluded.subject,
            from_addr = excluded.from_addr,
            date_utc = excluded.date_utc,
            is_read = excluded.is_read
        "#,
        params![
            account_id,
            folder_id,
            env.uid as i64,
            env.subject,
            env.from_addr,
            env.date_utc,
            if env.is_read { 1 } else { 0 }
        ],
    )?;

    Ok(existing.is_none())
}

pub fn upsert_message(
    conn: &Connection,
    account_id: i64,
    folder_id: i64,
    uid: u32,
    subject: &str,
    from_addr: &str,
    date_utc: &str,
    body_text: &str,
    is_read: bool,
) -> Result<i64> {
    conn.execute(
        r#"
        INSERT INTO messages (account_id, folder_id, uid, subject, from_addr, date_utc, body_text, is_read)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
        ON CONFLICT(account_id, folder_id, uid) DO UPDATE SET
            subject = excluded.subject,
            from_addr = excluded.from_addr,
            date_utc = excluded.date_utc,
            body_text = excluded.body_text,
            is_read = excluded.is_read
        "#,
        params![
            account_id,
            folder_id,
            uid as i64,
            subject,
            from_addr,
            date_utc,
            body_text,
            if is_read { 1 } else { 0 }
        ],
    )?;
    conn.query_row(
        "SELECT id FROM messages WHERE account_id = ?1 AND folder_id = ?2 AND uid = ?3",
        params![account_id, folder_id, uid as i64],
        |r| r.get(0),
    )
}

pub fn get_cached_messages(
    conn: &Connection,
    folder_id: i64,
    limit: usize,
    offset: usize,
) -> Result<Vec<CachedMessage>> {
    let mut stmt = conn.prepare(
        r#"
        SELECT id, account_id, folder_id, uid, subject, from_addr, date_utc,
               snippet, is_read, is_flagged, has_attachments
        FROM messages
        WHERE folder_id = ?1
        ORDER BY date_utc DESC, uid DESC
        LIMIT ?2 OFFSET ?3
        "#,
    )?;

    let rows = stmt.query_map(
        params![folder_id, limit as i64, offset as i64],
        |row| {
            Ok(CachedMessage {
                id: row.get(0)?,
                account_id: row.get(1)?,
                folder_id: row.get(2)?,
                uid: row.get::<_, i64>(3)? as u32,
                subject: row.get(4)?,
                from_addr: row.get(5)?,
                date_utc: row.get(6)?,
                snippet: row.get(7)?,
                is_read: row.get::<_, i64>(8)? != 0,
                is_flagged: row.get::<_, i64>(9)? != 0,
                has_attachments: row.get::<_, i64>(10)? != 0,
            })
        },
    )?;

    rows.collect()
}
