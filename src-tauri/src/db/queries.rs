use rusqlite::{params, Connection, OptionalExtension, Result};
use serde::{Deserialize, Serialize};

use crate::mail::pimalaya_client::{AttachmentMeta, EnvelopeSummary};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountRecord {
    pub id: i64,
    pub email: String,
    pub provider: String,
    pub display_name: String,
    pub imap_host: String,
    pub imap_port: u16,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub caldav_url: String,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarEventRecord {
    pub id: i64,
    pub account_id: i64,
    pub uid: String,
    pub calendar_id: String,
    pub summary: String,
    pub description: String,
    pub location: String,
    pub start_utc: String,
    pub end_utc: String,
    pub all_day: bool,
    pub rrule: Option<String>,
    pub etag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderRecord {
    pub id: i64,
    pub account_id: i64,
    pub account_email: String,
    pub account_provider: String,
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
    pub thread_id: Option<String>,
    pub subject: String,
    pub from_addr: String,
    pub date_utc: String,
    pub snippet: String,
    pub is_read: bool,
    pub is_flagged: bool,
    pub has_attachments: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftRecord {
    pub id: i64,
    pub account_id: i64,
    pub to_addr: String,
    pub cc_addr: String,
    pub bcc_addr: String,
    pub subject: String,
    pub body_text: String,
    pub body_html: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullMessageRecord {
    pub id: i64,
    pub account_id: i64,
    pub account_email: String,
    pub account_provider: String,
    pub imap_host: String,
    pub imap_port: u16,
    pub folder_id: i64,
    pub folder_name: String,
    pub uid: u32,
    pub subject: String,
    pub from_addr: String,
    pub to_addr: String,
    pub date_utc: String,
    pub snippet: String,
    pub body_text: String,
    pub body_html: Option<String>,
    pub is_read: bool,
    pub has_attachments: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentRecord {
    pub id: i64,
    pub message_id: i64,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub content_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncQueueJob {
    pub id: i64,
    pub account_id: i64,
    pub action: String,
    pub payload_json: String,
    pub status: String,
    pub retry_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactRecord {
    pub id: i64,
    pub account_id: Option<i64>,
    pub email: String,
    pub display_name: String,
    pub phone: String,
    pub organization: String,
    pub source: String,
    pub created_at: String,
}

pub fn list_contacts(
    conn: &Connection,
    query: Option<&str>,
    limit: usize,
) -> Result<Vec<ContactRecord>> {
    let lim = limit.max(1).min(500) as i64;
    let trimmed = query.map(str::trim).unwrap_or("");
    if trimmed.is_empty() {
        let mut stmt = conn.prepare(
            "SELECT id, account_id, email, display_name, phone, organization, source, created_at
             FROM contacts
             ORDER BY LOWER(COALESCE(NULLIF(display_name, ''), email)) ASC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![lim], |row| {
            Ok(ContactRecord {
                id: row.get(0)?,
                account_id: row.get(1)?,
                email: row.get(2)?,
                display_name: row.get(3)?,
                phone: row.get(4)?,
                organization: row.get(5)?,
                source: row.get(6)?,
                created_at: row.get(7)?,
            })
        })?;
        rows.collect()
    } else {
        let pattern = format!("%{}%", trimmed.to_ascii_lowercase());
        let mut stmt = conn.prepare(
            "SELECT id, account_id, email, display_name, phone, organization, source, created_at
             FROM contacts
             WHERE LOWER(email) LIKE ?1
                OR LOWER(display_name) LIKE ?1
                OR LOWER(organization) LIKE ?1
             ORDER BY LOWER(COALESCE(NULLIF(display_name, ''), email)) ASC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![pattern, lim], |row| {
            Ok(ContactRecord {
                id: row.get(0)?,
                account_id: row.get(1)?,
                email: row.get(2)?,
                display_name: row.get(3)?,
                phone: row.get(4)?,
                organization: row.get(5)?,
                source: row.get(6)?,
                created_at: row.get(7)?,
            })
        })?;
        rows.collect()
    }
}

pub fn upsert_contact(
    conn: &Connection,
    account_id: Option<i64>,
    email: &str,
    display_name: &str,
    phone: &str,
    organization: &str,
    source: &str,
) -> Result<ContactRecord> {
    let norm_email = email.trim().to_ascii_lowercase();
    conn.execute(
        "INSERT INTO contacts (account_id, email, display_name, phone, organization, source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(email) DO UPDATE SET
           display_name = excluded.display_name,
           phone = excluded.phone,
           organization = excluded.organization,
           source = excluded.source",
        params![
            account_id,
            norm_email,
            display_name.trim(),
            phone.trim(),
            organization.trim(),
            source
        ],
    )?;
    conn.query_row(
        "SELECT id, account_id, email, display_name, phone, organization, source, created_at
         FROM contacts WHERE email = ?1",
        params![norm_email],
        |row| {
            Ok(ContactRecord {
                id: row.get(0)?,
                account_id: row.get(1)?,
                email: row.get(2)?,
                display_name: row.get(3)?,
                phone: row.get(4)?,
                organization: row.get(5)?,
                source: row.get(6)?,
                created_at: row.get(7)?,
            })
        },
    )
}

pub fn delete_contact(conn: &Connection, id: i64) -> Result<usize> {
    conn.execute("DELETE FROM contacts WHERE id = ?1", params![id])
}

/// Parse one or more comma-separated `"Display Name <email>"` entries and insert them
/// with `source = 'harvested'` using `ON CONFLICT(email) DO NOTHING` so manual edits
/// are never overwritten.
pub fn harvest_contact_from_header(
    conn: &Connection,
    account_id: i64,
    raw_header: &str,
) -> Result<usize> {
    let mut inserted = 0usize;
    for part in raw_header.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (display_name, email) = if let (Some(lt), Some(gt)) = (trimmed.rfind('<'), trimmed.rfind('>')) {
            if gt > lt {
                let name = trimmed[..lt].trim().trim_matches('"').trim();
                let addr = trimmed[lt + 1..gt].trim();
                (name, addr)
            } else {
                ("", trimmed)
            }
        } else {
            ("", trimmed)
        };
        let norm_email = email.trim().to_ascii_lowercase();
        if !norm_email.contains('@') || norm_email.contains(' ') {
            continue;
        }
        let changed = conn.execute(
            "INSERT INTO contacts (account_id, email, display_name, phone, organization, source)
             VALUES (?1, ?2, ?3, '', '', 'harvested')
             ON CONFLICT(email) DO NOTHING",
            params![account_id, norm_email, display_name],
        )?;
        inserted += changed;
    }
    Ok(inserted)
}

pub fn list_accounts(conn: &Connection) -> Result<Vec<AccountRecord>> {
    let mut stmt = conn.prepare(
        "SELECT id, email, provider, display_name, imap_host, imap_port, smtp_host, smtp_port, caldav_url, signature FROM accounts ORDER BY id ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(AccountRecord {
            id: row.get(0)?,
            email: row.get(1)?,
            provider: row.get(2)?,
            display_name: row.get(3)?,
            imap_host: row.get(4)?,
            imap_port: row.get::<_, i64>(5)? as u16,
            smtp_host: row.get(6)?,
            smtp_port: row.get::<_, i64>(7)? as u16,
            caldav_url: row.get(8)?,
            signature: row.get(9)?,
        })
    })?;
    rows.collect()
}

pub fn update_account_settings(
    conn: &Connection,
    account_id: i64,
    display_name: &str,
    smtp_host: &str,
    smtp_port: u16,
    caldav_url: &str,
    signature: &str,
) -> Result<usize> {
    conn.execute(
        "UPDATE accounts
         SET display_name = ?1,
             smtp_host = ?2,
             smtp_port = ?3,
             caldav_url = ?4,
             signature = ?5
         WHERE id = ?6",
        params![
            display_name.trim(),
            smtp_host.trim(),
            smtp_port as i64,
            caldav_url.trim(),
            signature,
            account_id
        ],
    )
}

pub fn delete_account(conn: &Connection, account_id: i64) -> Result<usize> {
    conn.execute("DELETE FROM accounts WHERE id = ?1", params![account_id])
}

#[allow(clippy::too_many_arguments)]
pub fn upsert_account_full(
    conn: &Connection,
    email: &str,
    provider: &str,
    imap_host: &str,
    imap_port: u16,
    smtp_host: &str,
    smtp_port: u16,
    caldav_url: &str,
) -> Result<i64> {
    conn.execute(
        r#"
        INSERT INTO accounts (email, provider, imap_host, imap_port, smtp_host, smtp_port, caldav_url)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
        ON CONFLICT(email) DO UPDATE SET
            provider = excluded.provider,
            imap_host = excluded.imap_host,
            imap_port = excluded.imap_port,
            smtp_host = excluded.smtp_host,
            smtp_port = excluded.smtp_port,
            caldav_url = excluded.caldav_url
        "#,
        params![
            email,
            provider,
            imap_host,
            imap_port,
            smtp_host,
            smtp_port,
            caldav_url
        ],
    )?;
    conn.query_row(
        "SELECT id FROM accounts WHERE email = ?1",
        params![email],
        |r| r.get(0),
    )
}

pub fn upsert_account_with_smtp(
    conn: &Connection,
    email: &str,
    provider: &str,
    imap_host: &str,
    imap_port: u16,
    smtp_host: &str,
    smtp_port: u16,
) -> Result<i64> {
    upsert_account_full(
        conn,
        email,
        provider,
        imap_host,
        imap_port,
        smtp_host,
        smtp_port,
        "",
    )
}

pub fn upsert_account(
    conn: &Connection,
    email: &str,
    provider: &str,
    imap_host: &str,
    imap_port: u16,
) -> Result<i64> {
    let (smtp_host, smtp_port) = crate::mail::smtp_client::derive_default_smtp(provider, imap_host);
    upsert_account_with_smtp(
        conn,
        email,
        provider,
        imap_host,
        imap_port,
        &smtp_host,
        smtp_port,
    )
}

pub fn get_sent_folder_name(conn: &Connection, account_id: i64) -> Result<Option<String>> {
    conn.query_row(
        "SELECT name FROM folders WHERE account_id = ?1 AND role = 'sent' ORDER BY id ASC LIMIT 1",
        params![account_id],
        |r| r.get(0),
    )
    .optional()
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
        INSERT INTO messages (account_id, folder_id, uid, message_id, thread_id, subject, from_addr, to_addr, date_utc, is_read)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
        ON CONFLICT(account_id, folder_id, uid) DO UPDATE SET
            message_id = COALESCE(excluded.message_id, messages.message_id),
            thread_id = COALESCE(excluded.thread_id, messages.thread_id),
            subject = excluded.subject,
            from_addr = excluded.from_addr,
            to_addr = excluded.to_addr,
            date_utc = excluded.date_utc,
            is_read = excluded.is_read
        "#,
        params![
            account_id,
            folder_id,
            env.uid as i64,
            env.message_id,
            env.thread_id,
            env.subject,
            env.from_addr,
            env.to_addr,
            env.date_utc,
            if env.is_read { 1 } else { 0 }
        ],
    )?;

    Ok(existing.is_none())
}

pub fn refresh_folder_counts(conn: &Connection, folder_id: i64) -> Result<()> {
    conn.execute(
        r#"
        UPDATE folders
        SET total_count = (SELECT COUNT(*) FROM messages WHERE folder_id = ?1),
            unread_count = (SELECT COUNT(*) FROM messages WHERE folder_id = ?1 AND is_read = 0)
        WHERE id = ?1
        "#,
        params![folder_id],
    )?;
    Ok(())
}

pub fn list_cached_folders(conn: &Connection) -> Result<Vec<FolderRecord>> {
    let mut stmt = conn.prepare(
        r#"
        SELECT f.id, f.account_id, a.email, a.provider, f.name, f.role, f.uidvalidity,
               f.unread_count, f.total_count
        FROM folders f
        JOIN accounts a ON a.id = f.account_id
        ORDER BY
            f.account_id ASC,
            CASE f.role
                WHEN 'inbox' THEN 0
                WHEN 'drafts' THEN 1
                WHEN 'sent' THEN 2
                WHEN 'archive' THEN 3
                WHEN 'spam' THEN 4
                WHEN 'trash' THEN 5
                ELSE 6
            END,
            f.name ASC
        "#,
    )?;

    let rows = stmt.query_map([], |row| {
        Ok(FolderRecord {
            id: row.get(0)?,
            account_id: row.get(1)?,
            account_email: row.get(2)?,
            account_provider: row.get(3)?,
            name: row.get(4)?,
            role: row.get(5)?,
            uidvalidity: row.get::<_, Option<i64>>(6)?.map(|v| v as u32),
            unread_count: row.get::<_, i64>(7)? as u32,
            total_count: row.get::<_, i64>(8)? as u32,
        })
    })?;

    rows.collect()
}

pub fn get_unified_inbox_messages(
    conn: &Connection,
    limit: usize,
    offset: usize,
) -> Result<Vec<CachedMessage>> {
    let mut stmt = conn.prepare(
        r#"
        SELECT m.id, m.account_id, m.folder_id, m.uid, m.thread_id, m.subject, m.from_addr, m.date_utc,
               m.snippet, m.is_read, m.is_flagged, m.has_attachments
        FROM messages m
        JOIN folders f ON f.id = m.folder_id
        WHERE f.role = 'inbox'
        ORDER BY m.date_utc DESC, m.uid DESC
        LIMIT ?1 OFFSET ?2
        "#,
    )?;

    let rows = stmt.query_map(params![limit as i64, offset as i64], |row| {
        Ok(CachedMessage {
            id: row.get(0)?,
            account_id: row.get(1)?,
            folder_id: row.get(2)?,
            uid: row.get::<_, i64>(3)? as u32,
            thread_id: row.get(4)?,
            subject: row.get(5)?,
            from_addr: row.get(6)?,
            date_utc: row.get(7)?,
            snippet: row.get(8)?,
            is_read: row.get::<_, i64>(9)? != 0,
            is_flagged: row.get::<_, i64>(10)? != 0,
            has_attachments: row.get::<_, i64>(11)? != 0,
        })
    })?;

    rows.collect()
}

pub fn get_thread_messages(conn: &Connection, thread_id: &str) -> Result<Vec<CachedMessage>> {
    let mut stmt = conn.prepare(
        r#"
        SELECT id, account_id, folder_id, uid, thread_id, subject, from_addr, date_utc,
               snippet, is_read, is_flagged, has_attachments
        FROM messages
        WHERE thread_id = ?1
        ORDER BY date_utc ASC, uid ASC
        "#,
    )?;
    let rows = stmt.query_map(params![thread_id], |row| {
        Ok(CachedMessage {
            id: row.get(0)?,
            account_id: row.get(1)?,
            folder_id: row.get(2)?,
            uid: row.get::<_, i64>(3)? as u32,
            thread_id: row.get(4)?,
            subject: row.get(5)?,
            from_addr: row.get(6)?,
            date_utc: row.get(7)?,
            snippet: row.get(8)?,
            is_read: row.get::<_, i64>(9)? != 0,
            is_flagged: row.get::<_, i64>(10)? != 0,
            has_attachments: row.get::<_, i64>(11)? != 0,
        })
    })?;
    rows.collect()
}

pub fn list_drafts(conn: &Connection, account_id: Option<i64>) -> Result<Vec<DraftRecord>> {
    if let Some(aid) = account_id {
        let mut stmt = conn.prepare(
            "SELECT id, account_id, to_addr, cc_addr, bcc_addr, subject, body_text, body_html, updated_at
             FROM drafts WHERE account_id = ?1 ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map(params![aid], |r| {
            Ok(DraftRecord {
                id: r.get(0)?,
                account_id: r.get(1)?,
                to_addr: r.get(2)?,
                cc_addr: r.get(3)?,
                bcc_addr: r.get(4)?,
                subject: r.get(5)?,
                body_text: r.get(6)?,
                body_html: r.get(7)?,
                updated_at: r.get(8)?,
            })
        })?;
        rows.collect()
    } else {
        let mut stmt = conn.prepare(
            "SELECT id, account_id, to_addr, cc_addr, bcc_addr, subject, body_text, body_html, updated_at
             FROM drafts ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(DraftRecord {
                id: r.get(0)?,
                account_id: r.get(1)?,
                to_addr: r.get(2)?,
                cc_addr: r.get(3)?,
                bcc_addr: r.get(4)?,
                subject: r.get(5)?,
                body_text: r.get(6)?,
                body_html: r.get(7)?,
                updated_at: r.get(8)?,
            })
        })?;
        rows.collect()
    }
}

pub fn save_draft(
    conn: &Connection,
    draft_id: Option<i64>,
    account_id: i64,
    to_addr: &str,
    cc_addr: &str,
    bcc_addr: &str,
    subject: &str,
    body_text: &str,
    body_html: Option<&str>,
) -> Result<i64> {
    if let Some(id) = draft_id {
        conn.execute(
            r#"
            UPDATE drafts
            SET account_id = ?1, to_addr = ?2, cc_addr = ?3, bcc_addr = ?4,
                subject = ?5, body_text = ?6, body_html = ?7,
                updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
            WHERE id = ?8
            "#,
            params![account_id, to_addr, cc_addr, bcc_addr, subject, body_text, body_html, id],
        )?;
        Ok(id)
    } else {
        conn.execute(
            r#"
            INSERT INTO drafts (account_id, to_addr, cc_addr, bcc_addr, subject, body_text, body_html)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            "#,
            params![account_id, to_addr, cc_addr, bcc_addr, subject, body_text, body_html],
        )?;
        Ok(conn.last_insert_rowid())
    }
}

pub fn delete_draft(conn: &Connection, draft_id: i64) -> Result<usize> {
    conn.execute("DELETE FROM drafts WHERE id = ?1", params![draft_id])
}

pub fn get_folder_by_id(conn: &Connection, folder_id: i64) -> Result<Option<FolderRecord>> {
    conn.query_row(
        r#"
        SELECT f.id, f.account_id, a.email, a.provider, f.name, f.role, f.uidvalidity,
               f.unread_count, f.total_count
        FROM folders f
        JOIN accounts a ON a.id = f.account_id
        WHERE f.id = ?1
        "#,
        params![folder_id],
        |row| {
            Ok(FolderRecord {
                id: row.get(0)?,
                account_id: row.get(1)?,
                account_email: row.get(2)?,
                account_provider: row.get(3)?,
                name: row.get(4)?,
                role: row.get(5)?,
                uidvalidity: row.get::<_, Option<i64>>(6)?.map(|v| v as u32),
                unread_count: row.get::<_, i64>(7)? as u32,
                total_count: row.get::<_, i64>(8)? as u32,
            })
        },
    )
    .optional()
}

pub fn rename_folder_local(conn: &Connection, folder_id: i64, new_name: &str) -> Result<usize> {
    conn.execute(
        "UPDATE folders SET name = ?1 WHERE id = ?2",
        params![new_name, folder_id],
    )
}

pub fn delete_folder_local(conn: &Connection, folder_id: i64) -> Result<usize> {
    conn.execute("DELETE FROM folders WHERE id = ?1", params![folder_id])
}

pub fn move_message_to_folder(
    conn: &Connection,
    message_id: i64,
    target_folder_id: i64,
) -> Result<()> {
    let (account_id, source_folder_id, uid, source_folder_name, provider): (
        i64,
        i64,
        u32,
        String,
        String,
    ) = conn.query_row(
        r#"
        SELECT m.account_id, m.folder_id, m.uid, f.name, a.provider
        FROM messages m
        JOIN folders f ON f.id = m.folder_id
        JOIN accounts a ON a.id = m.account_id
        WHERE m.id = ?1
        "#,
        params![message_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u32, r.get(3)?, r.get(4)?)),
    )?;
    let target_name: String = conn.query_row(
        "SELECT name FROM folders WHERE id = ?1",
        params![target_folder_id],
        |r| r.get(0),
    )?;
    conn.execute(
        "UPDATE messages SET folder_id = ?1 WHERE id = ?2",
        params![target_folder_id, message_id],
    )?;
    let payload = serde_json::json!({
        "uid": uid,
        "source_folder": source_folder_name,
        "target_folder": target_name,
        "provider": provider,
    });
    conn.execute(
        "INSERT INTO sync_queue (account_id, action, payload_json) VALUES (?1, 'move', ?2)",
        params![account_id, payload.to_string()],
    )?;
    let _ = refresh_folder_counts(conn, source_folder_id);
    let _ = refresh_folder_counts(conn, target_folder_id);
    Ok(())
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
        SELECT id, account_id, folder_id, uid, thread_id, subject, from_addr, date_utc,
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
                thread_id: row.get(4)?,
                subject: row.get(5)?,
                from_addr: row.get(6)?,
                date_utc: row.get(7)?,
                snippet: row.get(8)?,
                is_read: row.get::<_, i64>(9)? != 0,
                is_flagged: row.get::<_, i64>(10)? != 0,
                has_attachments: row.get::<_, i64>(11)? != 0,
            })
        },
    )?;

    rows.collect()
}

pub fn get_message_by_id(conn: &Connection, message_id: i64) -> Result<Option<FullMessageRecord>> {
    conn.query_row(
        r#"
        SELECT m.id, m.account_id, a.email, a.provider, a.imap_host, a.imap_port, m.folder_id, f.name,
               m.uid, m.subject, m.from_addr, m.to_addr, m.date_utc,
               m.snippet, m.body_text, m.body_html, m.is_read, m.has_attachments
        FROM messages m
        JOIN folders f ON f.id = m.folder_id
        JOIN accounts a ON a.id = m.account_id
        WHERE m.id = ?1
        "#,
        params![message_id],
        |row| {
            Ok(FullMessageRecord {
                id: row.get(0)?,
                account_id: row.get(1)?,
                account_email: row.get(2)?,
                account_provider: row.get(3)?,
                imap_host: row.get(4)?,
                imap_port: row.get::<_, i64>(5)? as u16,
                folder_id: row.get(6)?,
                folder_name: row.get(7)?,
                uid: row.get::<_, i64>(8)? as u32,
                subject: row.get(9)?,
                from_addr: row.get(10)?,
                to_addr: row.get(11)?,
                date_utc: row.get(12)?,
                snippet: row.get(13)?,
                body_text: row.get(14)?,
                body_html: row.get(15)?,
                is_read: row.get::<_, i64>(16)? != 0,
                has_attachments: row.get::<_, i64>(17)? != 0,
            })
        },
    )
    .optional()
}

pub fn save_message_body(
    conn: &Connection,
    message_id: i64,
    body_text: &str,
    body_html: Option<&str>,
    snippet: &str,
    message_id_hdr: Option<&str>,
    to_addr: &str,
    attachments: &[AttachmentMeta],
) -> Result<()> {
    let has_attachments = if attachments.is_empty() { 0 } else { 1 };
    conn.execute(
        r#"
        UPDATE messages
        SET body_text = ?1,
            body_html = ?2,
            snippet = ?3,
            message_id = COALESCE(?4, message_id),
            to_addr = CASE WHEN ?5 <> '' THEN ?5 ELSE to_addr END,
            has_attachments = ?6
        WHERE id = ?7
        "#,
        params![
            body_text,
            body_html,
            snippet,
            message_id_hdr,
            to_addr,
            has_attachments,
            message_id
        ],
    )?;

    conn.execute(
        "DELETE FROM attachments WHERE message_id = ?1",
        params![message_id],
    )?;
    for att in attachments {
        conn.execute(
            r#"
            INSERT INTO attachments (message_id, filename, mime_type, size_bytes, content_id)
            VALUES (?1, ?2, ?3, ?4, ?5)
            "#,
            params![
                message_id,
                att.filename,
                att.mime_type,
                att.size_bytes as i64,
                att.content_id
            ],
        )?;
    }

    Ok(())
}

pub fn list_message_attachments(
    conn: &Connection,
    message_id: i64,
) -> Result<Vec<AttachmentRecord>> {
    let mut stmt = conn.prepare(
        r#"
        SELECT id, message_id, filename, mime_type, size_bytes, content_id
        FROM attachments
        WHERE message_id = ?1
        ORDER BY id ASC
        "#,
    )?;
    let rows = stmt.query_map(params![message_id], |row| {
        Ok(AttachmentRecord {
            id: row.get(0)?,
            message_id: row.get(1)?,
            filename: row.get(2)?,
            mime_type: row.get(3)?,
            size_bytes: row.get::<_, i64>(4)? as u64,
            content_id: row.get(5)?,
        })
    })?;
    rows.collect()
}

pub fn set_message_read(conn: &Connection, message_id: i64, is_read: bool) -> Result<bool> {
    let tx = conn.unchecked_transaction()?;
    let meta: Option<(i64, i64, String, u32)> = tx
        .query_row(
            r#"
            SELECT m.account_id, m.folder_id, f.name, m.uid
            FROM messages m
            JOIN folders f ON f.id = m.folder_id
            WHERE m.id = ?1
            "#,
            params![message_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? as u32)),
        )
        .optional()?;

    let Some((account_id, folder_id, folder_name, uid)) = meta else {
        return Ok(false);
    };

    tx.execute(
        "UPDATE messages SET is_read = ?1 WHERE id = ?2",
        params![if is_read { 1 } else { 0 }, message_id],
    )?;
    refresh_folder_counts(&tx, folder_id)?;

    let action = if is_read { "read" } else { "unread" };
    let payload = serde_json::json!({
        "folder_name": folder_name,
        "uid": uid,
    })
    .to_string();
    tx.execute(
        "INSERT INTO sync_queue (account_id, action, payload_json, status) VALUES (?1, ?2, ?3, 'pending')",
        params![account_id, action, payload],
    )?;

    tx.commit()?;
    Ok(true)
}

pub fn set_message_flagged(conn: &Connection, message_id: i64, is_flagged: bool) -> Result<bool> {
    let tx = conn.unchecked_transaction()?;
    let meta: Option<(i64, String, u32)> = tx
        .query_row(
            r#"
            SELECT m.account_id, f.name, m.uid
            FROM messages m
            JOIN folders f ON f.id = m.folder_id
            WHERE m.id = ?1
            "#,
            params![message_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? as u32)),
        )
        .optional()?;

    let Some((account_id, folder_name, uid)) = meta else {
        return Ok(false);
    };

    tx.execute(
        "UPDATE messages SET is_flagged = ?1 WHERE id = ?2",
        params![if is_flagged { 1 } else { 0 }, message_id],
    )?;

    let action = if is_flagged { "flag" } else { "unflag" };
    let payload = serde_json::json!({
        "folder_name": folder_name,
        "uid": uid,
    })
    .to_string();
    tx.execute(
        "INSERT INTO sync_queue (account_id, action, payload_json, status) VALUES (?1, ?2, ?3, 'pending')",
        params![account_id, action, payload],
    )?;

    tx.commit()?;
    Ok(true)
}

pub fn move_message_to_role(
    conn: &Connection,
    message_id: i64,
    target_role: &str,
) -> Result<bool> {
    let tx = conn.unchecked_transaction()?;
    let meta: Option<(i64, i64, String, String, u32, Option<String>, String)> = tx
        .query_row(
            r#"
            SELECT m.account_id, m.folder_id, f.name, f.role, m.uid, m.message_id, a.provider
            FROM messages m
            JOIN folders f ON f.id = m.folder_id
            JOIN accounts a ON a.id = m.account_id
            WHERE m.id = ?1
            "#,
            params![message_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get::<_, i64>(4)? as u32,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .optional()?;

    let Some((account_id, source_folder_id, source_folder, source_role, uid, message_id_hdr, provider)) = meta
    else {
        return Ok(false);
    };

    let target_folder_name = if target_role == "trash" && source_role == "trash" {
        // Already in Trash: permanently expunge instead of moving to Trash again.
        None
    } else {
        tx.query_row(
            "SELECT name FROM folders WHERE account_id = ?1 AND role = ?2 ORDER BY id ASC LIMIT 1",
            params![account_id, target_role],
            |r| r.get::<_, String>(0),
        )
        .optional()?
    };

    tx.execute("DELETE FROM messages WHERE id = ?1", params![message_id])?;
    refresh_folder_counts(&tx, source_folder_id)?;

    let action = match target_role {
        "archive" => "archive",
        "trash" => "delete",
        _ => "move",
    };
    let payload = serde_json::json!({
        "source_folder": source_folder,
        "target_folder": target_folder_name,
        "uid": uid,
        "message_id_hdr": message_id_hdr,
        "provider": provider,
    })
    .to_string();

    tx.execute(
        "INSERT INTO sync_queue (account_id, action, payload_json, status) VALUES (?1, ?2, ?3, 'pending')",
        params![account_id, action, payload],
    )?;

    tx.commit()?;
    Ok(true)
}

pub fn list_pending_sync_jobs(conn: &Connection, limit: usize) -> Result<Vec<SyncQueueJob>> {
    let mut stmt = conn.prepare(
        r#"
        SELECT id, account_id, action, payload_json, status, retry_count
        FROM sync_queue
        WHERE status = 'pending'
        ORDER BY id ASC
        LIMIT ?1
        "#,
    )?;
    let rows = stmt.query_map(params![limit as i64], |r| {
        Ok(SyncQueueJob {
            id: r.get(0)?,
            account_id: r.get(1)?,
            action: r.get(2)?,
            payload_json: r.get(3)?,
            status: r.get(4)?,
            retry_count: r.get(5)?,
        })
    })?;
    rows.collect()
}

pub fn mark_sync_job_done(conn: &Connection, job_id: i64) -> Result<()> {
    conn.execute(
        "UPDATE sync_queue SET status = 'done', updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE id = ?1",
        params![job_id],
    )?;
    Ok(())
}

pub fn mark_sync_job_retry(conn: &Connection, job_id: i64, _error_msg: &str) -> Result<()> {
    conn.execute(
        r#"
        UPDATE sync_queue
        SET retry_count = retry_count + 1,
            status = CASE WHEN retry_count + 1 >= 5 THEN 'failed' ELSE 'pending' END,
            updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
        WHERE id = ?1
        "#,
        params![job_id],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn upsert_calendar_event(
    conn: &Connection,
    account_id: i64,
    uid: &str,
    calendar_id: &str,
    summary: &str,
    description: &str,
    location: &str,
    start_utc: &str,
    end_utc: &str,
    all_day: bool,
    rrule: Option<&str>,
    etag: Option<&str>,
) -> Result<i64> {
    conn.execute(
        r#"
        INSERT INTO calendar_events (
            account_id, uid, calendar_id, summary, description, location,
            start_utc, end_utc, all_day, rrule, etag
        )
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
        ON CONFLICT(account_id, uid) DO UPDATE SET
            calendar_id = excluded.calendar_id,
            summary = excluded.summary,
            description = excluded.description,
            location = excluded.location,
            start_utc = excluded.start_utc,
            end_utc = excluded.end_utc,
            all_day = excluded.all_day,
            rrule = excluded.rrule,
            etag = COALESCE(excluded.etag, calendar_events.etag)
        "#,
        params![
            account_id,
            uid,
            calendar_id,
            summary,
            description,
            location,
            start_utc,
            end_utc,
            if all_day { 1 } else { 0 },
            rrule,
            etag,
        ],
    )?;
    conn.query_row(
        "SELECT id FROM calendar_events WHERE account_id = ?1 AND uid = ?2",
        params![account_id, uid],
        |r| r.get(0),
    )
}

pub fn list_calendar_events(
    conn: &Connection,
    start_utc: &str,
    end_utc: &str,
) -> Result<Vec<CalendarEventRecord>> {
    let mut stmt = conn.prepare(
        r#"
        SELECT id, account_id, uid, calendar_id, summary, description, location,
               start_utc, end_utc, all_day, rrule, etag
        FROM calendar_events
        WHERE start_utc <= ?2 AND end_utc >= ?1
        ORDER BY all_day DESC, start_utc ASC, id ASC
        "#,
    )?;
    let rows = stmt.query_map(params![start_utc, end_utc], |row| {
        Ok(CalendarEventRecord {
            id: row.get(0)?,
            account_id: row.get(1)?,
            uid: row.get(2)?,
            calendar_id: row.get(3)?,
            summary: row.get(4)?,
            description: row.get(5)?,
            location: row.get(6)?,
            start_utc: row.get(7)?,
            end_utc: row.get(8)?,
            all_day: row.get::<_, i64>(9)? != 0,
            rrule: row.get(10)?,
            etag: row.get(11)?,
        })
    })?;
    rows.collect()
}

pub fn delete_calendar_event(conn: &Connection, event_id: i64) -> Result<usize> {
    conn.execute(
        "DELETE FROM calendar_events WHERE id = ?1",
        params![event_id],
    )
}

// --- Mail Rules ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailRuleRecord {
    pub id: i64,
    pub name: String,
    pub field: String,
    pub pattern: String,
    pub action: String,
    pub target_folder_id: Option<i64>,
    pub enabled: bool,
}

pub fn list_mail_rules(conn: &Connection) -> Result<Vec<MailRuleRecord>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, field, pattern, action, target_folder_id, enabled FROM mail_rules ORDER BY id ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(MailRuleRecord {
            id: row.get(0)?,
            name: row.get(1)?,
            field: row.get(2)?,
            pattern: row.get(3)?,
            action: row.get(4)?,
            target_folder_id: row.get(5)?,
            enabled: row.get::<_, i64>(6)? != 0,
        })
    })?;
    rows.collect()
}

pub fn save_mail_rule(
    conn: &Connection,
    id: Option<i64>,
    name: &str,
    field: &str,
    pattern: &str,
    action: &str,
    target_folder_id: Option<i64>,
    enabled: bool,
) -> Result<i64> {
    if let Some(rule_id) = id {
        conn.execute(
            "UPDATE mail_rules SET name=?1, field=?2, pattern=?3, action=?4, target_folder_id=?5, enabled=?6 WHERE id=?7",
            params![name, field, pattern, action, target_folder_id, if enabled { 1 } else { 0 }, rule_id],
        )?;
        Ok(rule_id)
    } else {
        conn.execute(
            "INSERT INTO mail_rules (name, field, pattern, action, target_folder_id, enabled) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![name, field, pattern, action, target_folder_id, if enabled { 1 } else { 0 }],
        )?;
        Ok(conn.last_insert_rowid())
    }
}

pub fn delete_mail_rule(conn: &Connection, id: i64) -> Result<usize> {
    conn.execute("DELETE FROM mail_rules WHERE id = ?1", params![id])
}

// --- Snoozed Messages ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnoozedMessageRecord {
    pub id: i64,
    pub message_id: i64,
    pub wake_at_utc: String,
    pub original_folder_id: i64,
}

pub fn snooze_message(
    conn: &Connection,
    message_id: i64,
    wake_at_utc: &str,
    original_folder_id: i64,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO snoozed_messages (message_id, wake_at_utc, original_folder_id) VALUES (?1, ?2, ?3)
         ON CONFLICT(message_id) DO UPDATE SET wake_at_utc = excluded.wake_at_utc, original_folder_id = excluded.original_folder_id",
        params![message_id, wake_at_utc, original_folder_id],
    )?;
    conn.execute(
        "UPDATE messages SET is_read = 1 WHERE id = ?1",
        params![message_id],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn get_due_snoozes(conn: &Connection, now_utc: &str) -> Result<Vec<SnoozedMessageRecord>> {
    let mut stmt = conn.prepare(
        "SELECT id, message_id, wake_at_utc, original_folder_id FROM snoozed_messages WHERE wake_at_utc <= ?1",
    )?;
    let rows = stmt.query_map(params![now_utc], |row| {
        Ok(SnoozedMessageRecord {
            id: row.get(0)?,
            message_id: row.get(1)?,
            wake_at_utc: row.get(2)?,
            original_folder_id: row.get(3)?,
        })
    })?;
    rows.collect()
}

pub fn delete_snooze(conn: &Connection, id: i64) -> Result<usize> {
    conn.execute("DELETE FROM snoozed_messages WHERE id = ?1", params![id])
}

// --- Scheduled Sends ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledSendRecord {
    pub id: i64,
    pub account_id: i64,
    pub payload_json: String,
    pub send_at_utc: String,
    pub status: String,
}

pub fn schedule_send(
    conn: &Connection,
    account_id: i64,
    payload_json: &str,
    send_at_utc: &str,
) -> Result<i64> {
    conn.execute(
        "INSERT INTO scheduled_sends (account_id, payload_json, send_at_utc, status) VALUES (?1, ?2, ?3, 'pending')",
        params![account_id, payload_json, send_at_utc],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn list_scheduled_sends(conn: &Connection) -> Result<Vec<ScheduledSendRecord>> {
    let mut stmt = conn.prepare(
        "SELECT id, account_id, payload_json, send_at_utc, status FROM scheduled_sends WHERE status = 'pending' ORDER BY send_at_utc ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(ScheduledSendRecord {
            id: row.get(0)?,
            account_id: row.get(1)?,
            payload_json: row.get(2)?,
            send_at_utc: row.get(3)?,
            status: row.get(4)?,
        })
    })?;
    rows.collect()
}

pub fn get_due_scheduled_sends(conn: &Connection, now_utc: &str) -> Result<Vec<ScheduledSendRecord>> {
    let mut stmt = conn.prepare(
        "SELECT id, account_id, payload_json, send_at_utc, status FROM scheduled_sends WHERE status = 'pending' AND send_at_utc <= ?1 ORDER BY send_at_utc ASC",
    )?;
    let rows = stmt.query_map(params![now_utc], |row| {
        Ok(ScheduledSendRecord {
            id: row.get(0)?,
            account_id: row.get(1)?,
            payload_json: row.get(2)?,
            send_at_utc: row.get(3)?,
            status: row.get(4)?,
        })
    })?;
    rows.collect()
}

pub fn mark_scheduled_send_status(conn: &Connection, id: i64, status: &str) -> Result<usize> {
    conn.execute(
        "UPDATE scheduled_sends SET status = ?1 WHERE id = ?2",
        params![status, id],
    )
}

pub fn cancel_scheduled_send(conn: &Connection, id: i64) -> Result<usize> {
    conn.execute(
        "DELETE FROM scheduled_sends WHERE id = ?1 AND status = 'pending'",
        params![id],
    )
}

// --- CardDAV URL ---

pub fn get_account_carddav_url(conn: &Connection, account_id: i64) -> Result<String> {
    conn.query_row(
        "SELECT carddav_url FROM accounts WHERE id = ?1",
        params![account_id],
        |r| r.get(0),
    )
    .optional()
    .map(|o| o.unwrap_or_default())
}

pub fn set_account_carddav_url(conn: &Connection, account_id: i64, url: &str) -> Result<usize> {
    conn.execute(
        "UPDATE accounts SET carddav_url = ?1 WHERE id = ?2",
        params![url, account_id],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::schema::init_db;

    #[test]
    fn upsert_envelope_persists_message_id_and_updates_counts() {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_db(&conn).expect("init db");

        let acct = upsert_account(&conn, "a@example.com", "purelymail", "imap.purelymail.com", 993)
            .expect("upsert account");
        let inbox = upsert_folder(&conn, acct, "INBOX", "inbox", Some(10), 0)
            .expect("upsert inbox");

        let env = EnvelopeSummary {
            uid: 42,
            message_id: Some("<msg-42@example.com>".to_string()),
            thread_id: Some("subj:hello".to_string()),
            subject: "Hello".to_string(),
            from_addr: "sender@example.com".to_string(),
            to_addr: "a@example.com".to_string(),
            date_utc: "2026-12-21T12:00:00Z".to_string(),
            is_read: false,
        };

        assert!(upsert_envelope(&conn, acct, inbox, &env).unwrap());
        assert!(!upsert_envelope(&conn, acct, inbox, &env).unwrap());
        refresh_folder_counts(&conn, inbox).unwrap();

        let stored_mid: Option<String> = conn
            .query_row(
                "SELECT message_id FROM messages WHERE folder_id = ?1 AND uid = ?2",
                params![inbox, 42],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored_mid.as_deref(), Some("<msg-42@example.com>"));

        let folders = list_cached_folders(&conn).unwrap();
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].account_email, "a@example.com");
        assert_eq!(folders[0].account_provider, "purelymail");
        assert_eq!(folders[0].unread_count, 1);
        assert_eq!(folders[0].total_count, 1);

        let unified = get_unified_inbox_messages(&conn, 50, 0).unwrap();
        assert_eq!(unified.len(), 1);
        assert_eq!(unified[0].uid, 42);

        // Save body + attachment and verify FTS5 matches newly cached body_text
        let msg_id = unified[0].id;
        let atts = vec![AttachmentMeta {
            filename: "invoice.pdf".to_string(),
            mime_type: "application/pdf".to_string(),
            size_bytes: 2048,
            content_id: None,
        }];
        save_message_body(
            &conn,
            msg_id,
            "Secret uniquebodytoken inside cached message.",
            Some("<p>Secret uniquebodytoken inside cached message.</p>"),
            "Secret uniquebodytoken inside cached message.",
            None,
            "a@example.com",
            &atts,
        )
        .unwrap();

        let full = get_message_by_id(&conn, msg_id).unwrap().unwrap();
        assert!(full.has_attachments);
        assert_eq!(full.folder_name, "INBOX");
        assert_eq!(list_message_attachments(&conn, msg_id).unwrap().len(), 1);

        let fts_hits = crate::db::fts::search_messages(&conn, "uniquebodytoken", 10).unwrap();
        assert_eq!(fts_hits.len(), 1);
        assert_eq!(fts_hits[0].id, msg_id);
        assert!(fts_hits[0].snippet.contains("uniquebodytoken"));

        let accounts = list_accounts(&conn).unwrap();
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].email, "a@example.com");
        assert_eq!(delete_account(&conn, acct).unwrap(), 1);
        assert!(list_accounts(&conn).unwrap().is_empty());
    }

    #[test]
    fn optimistic_mutations_enqueue_and_retry_exhaustion() {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_db(&conn).expect("init db");

        let acct = upsert_account(&conn, "u@example.com", "imap", "imap.example.com", 993)
            .expect("upsert account");
        let inbox = upsert_folder(&conn, acct, "INBOX", "inbox", Some(1), 0).unwrap();
        let _archive = upsert_folder(&conn, acct, "Archive", "archive", Some(2), 0).unwrap();
        let _trash = upsert_folder(&conn, acct, "Trash", "trash", Some(3), 0).unwrap();

        let msg1 = upsert_message(&conn, acct, inbox, 10, "One", "a@b.com", "2026-12-21T01:00:00Z", "hi", false).unwrap();
        let msg2 = upsert_message(&conn, acct, inbox, 11, "Two", "a@b.com", "2026-12-21T02:00:00Z", "yo", false).unwrap();
        refresh_folder_counts(&conn, inbox).unwrap();

        assert!(set_message_read(&conn, msg1, true).unwrap());
        assert!(set_message_flagged(&conn, msg1, true).unwrap());
        assert!(move_message_to_role(&conn, msg1, "archive").unwrap());
        assert!(move_message_to_role(&conn, msg2, "trash").unwrap());

        let jobs = list_pending_sync_jobs(&conn, 20).unwrap();
        assert_eq!(jobs.len(), 4);
        assert_eq!(jobs[0].action, "read");
        assert_eq!(jobs[1].action, "flag");
        assert_eq!(jobs[2].action, "archive");
        assert_eq!(jobs[3].action, "delete");

        // Mark first job done
        mark_sync_job_done(&conn, jobs[0].id).unwrap();
        assert_eq!(list_pending_sync_jobs(&conn, 20).unwrap().len(), 3);

        // Exhaust 5 retries on second job -> marked 'failed'
        for _ in 0..5 {
            mark_sync_job_retry(&conn, jobs[1].id, "transient error").unwrap();
        }
        let status: String = conn
            .query_row("SELECT status FROM sync_queue WHERE id = ?1", params![jobs[1].id], |r| r.get(0))
            .unwrap();
        assert_eq!(status, "failed");
        assert_eq!(list_pending_sync_jobs(&conn, 20).unwrap().len(), 2);
    }

    #[test]
    fn calendar_event_upsert_and_range_query() {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_db(&conn).expect("init db");

        let acct = upsert_account_full(
            &conn,
            "cal@example.com",
            "imap",
            "imap.example.com",
            993,
            "smtp.example.com",
            465,
            "https://caldav.example.com/dav/",
        )
        .unwrap();

        let id1 = upsert_calendar_event(
            &conn,
            acct,
            "evt-1@gnamail",
            "primary",
            "Team Standup",
            "Daily sync",
            "Room A",
            "2026-12-21T09:00:00Z",
            "2026-12-21T09:30:00Z",
            false,
            Some("FREQ=DAILY;COUNT=5"),
            Some("etag-1"),
        )
        .unwrap();
        let _id2 = upsert_calendar_event(
            &conn,
            acct,
            "evt-2@gnamail",
            "primary",
            "Company Holiday",
            "",
            "",
            "2026-12-25T00:00:00Z",
            "2026-12-25T23:59:59Z",
            true,
            None,
            None,
        )
        .unwrap();

        // Update existing UID
        let id1_again = upsert_calendar_event(
            &conn,
            acct,
            "evt-1@gnamail",
            "primary",
            "Team Standup (Updated)",
            "Daily sync",
            "Room B",
            "2026-12-21T09:00:00Z",
            "2026-12-21T09:30:00Z",
            false,
            Some("FREQ=DAILY;COUNT=5"),
            None,
        )
        .unwrap();
        assert_eq!(id1, id1_again);

        let dec_events = list_calendar_events(&conn, "2026-12-01T00:00:00Z", "2026-12-31T23:59:59Z").unwrap();
        assert_eq!(dec_events.len(), 2);

        let day21 = list_calendar_events(&conn, "2026-12-21T00:00:00Z", "2026-12-21T23:59:59Z").unwrap();
        assert_eq!(day21.len(), 1);
        assert_eq!(day21[0].summary, "Team Standup (Updated)");
        assert_eq!(day21[0].location, "Room B");
        assert_eq!(day21[0].rrule.as_deref(), Some("FREQ=DAILY;COUNT=5"));
        assert_eq!(day21[0].etag.as_deref(), Some("etag-1"));

        assert_eq!(delete_calendar_event(&conn, id1).unwrap(), 1);
        let remaining = list_calendar_events(&conn, "2026-12-01T00:00:00Z", "2026-12-31T23:59:59Z").unwrap();
        assert_eq!(remaining.len(), 1);
        assert!(remaining[0].all_day);
    }

    #[test]
    fn harvest_contact_preserves_manual_and_filters() {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_db(&conn).expect("init db");

        let acct = upsert_account(&conn, "me@example.com", "imap", "imap.example.com", 993)
            .expect("upsert account");

        // Manual contact added first
        let manual = upsert_contact(
            &conn,
            Some(acct),
            "Alice@Example.com",
            "Alice Manual",
            "555-0100",
            "Acme Corp",
            "manual",
        )
        .unwrap();
        assert_eq!(manual.email, "alice@example.com");
        assert_eq!(manual.source, "manual");

        // Harvesting same email + a new contact must NOT overwrite Alice's manual record
        let inserted = harvest_contact_from_header(
            &conn,
            acct,
            "\"Alice Harvested\" <alice@example.com>, Bob Builder <bob@builder.org>",
        )
        .unwrap();
        assert_eq!(inserted, 1);

        let all = list_contacts(&conn, None, 50).unwrap();
        assert_eq!(all.len(), 2);

        let alice_hits = list_contacts(&conn, Some("acme"), 50).unwrap();
        assert_eq!(alice_hits.len(), 1);
        assert_eq!(alice_hits[0].display_name, "Alice Manual");
        assert_eq!(alice_hits[0].phone, "555-0100");
        assert_eq!(alice_hits[0].source, "manual");

        let bob_hits = list_contacts(&conn, Some("builder"), 50).unwrap();
        assert_eq!(bob_hits.len(), 1);
        assert_eq!(bob_hits[0].display_name, "Bob Builder");
        assert_eq!(bob_hits[0].source, "harvested");

        assert_eq!(delete_contact(&conn, bob_hits[0].id).unwrap(), 1);
        assert_eq!(list_contacts(&conn, None, 50).unwrap().len(), 1);
    }
}
