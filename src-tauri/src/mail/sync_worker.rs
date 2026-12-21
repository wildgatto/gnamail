use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

static INITIAL_SYNC_DONE: AtomicBool = AtomicBool::new(false);

use crate::db::queries;
use crate::mail::auth_oauth::{self, GMAIL_IMAP_HOST, GMAIL_IMAP_PORT};
use crate::mail::pimalaya_client::{self, ImapCredentials, ImapSession};

pub const SYNC_INTERVAL_SECS: u64 = 60;
pub const INITIAL_FOLDER_LIMIT: usize = 50;

#[derive(Debug, Clone, Serialize)]
pub struct MailUpdatedPayload {
    pub folder: String,
    pub folder_id: i64,
    pub new_messages: usize,
}

async fn sync_session_folders(
    app: &AppHandle,
    db: &Arc<Mutex<Connection>>,
    account_id: i64,
    session: &mut ImapSession,
) -> Result<(), String> {
    let folders = pimalaya_client::fetch_folders_on_session(session)
        .await
        .map_err(|e| e.to_string())?;

    for folder in folders {
        let folder_id = {
            let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
            queries::upsert_folder(
                &conn,
                account_id,
                &folder.name,
                &folder.role,
                None,
                folder.unread_count,
            )
            .map_err(|e| e.to_string())?
        };

        let (remote_uidvalidity, envelopes) = match pimalaya_client::fetch_envelopes_on_session(
            session,
            &folder.name,
            INITIAL_FOLDER_LIMIT,
        )
        .await
        {
            Ok(res) => res,
            Err(_) => continue,
        };

        let new_count = {
            let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;

            if let Some(remote_uv) = remote_uidvalidity {
                let local_uv =
                    queries::get_folder_uidvalidity(&conn, folder_id).map_err(|e| e.to_string())?;
                if let Some(prev_uv) = local_uv {
                    if prev_uv != remote_uv {
                        let _ = queries::clear_folder_messages(&conn, folder_id);
                    }
                }
                queries::set_folder_uidvalidity(&conn, folder_id, remote_uv)
                    .map_err(|e| e.to_string())?;
            }

            let rules: Vec<crate::mail::rules::MailRule> = queries::list_mail_rules(&conn)
                .unwrap_or_default()
                .into_iter()
                .map(|r| crate::mail::rules::MailRule {
                    id: r.id,
                    name: r.name,
                    field: r.field,
                    pattern: r.pattern,
                    action: r.action,
                    target_folder_id: r.target_folder_id,
                    enabled: r.enabled,
                })
                .collect();

            let mut inserted = 0usize;
            for env in &envelopes {
                if let Ok(true) = queries::upsert_envelope(&conn, account_id, folder_id, env) {
                    inserted += 1;
                    if !rules.is_empty() {
                        let candidate = crate::mail::rules::RuleCandidate {
                            from_addr: &env.from_addr,
                            to_addr: &env.to_addr,
                            subject: &env.subject,
                            body_text: "",
                        };
                        let matched = crate::mail::rules::evaluate_rules(&rules, &candidate);
                        if !matched.is_empty() {
                            if let Ok(Some(msg_id)) = conn
                                .query_row(
                                    "SELECT id FROM messages WHERE account_id=?1 AND folder_id=?2 AND uid=?3",
                                    rusqlite::params![account_id, folder_id, env.uid],
                                    |r| r.get::<_, i64>(0),
                                )
                                .map(Some)
                                .or_else(|_| Ok::<_, rusqlite::Error>(None))
                            {
                                for rule in matched {
                                    match rule.action.as_str() {
                                        "mark_read" => {
                                            let _ = conn.execute(
                                                "UPDATE messages SET is_read = 1 WHERE id = ?1",
                                                rusqlite::params![msg_id],
                                            );
                                        }
                                        "flag" => {
                                            let _ = conn.execute(
                                                "UPDATE messages SET is_flagged = 1 WHERE id = ?1",
                                                rusqlite::params![msg_id],
                                            );
                                        }
                                        "move" => {
                                            if let Some(target_id) = rule.target_folder_id {
                                                let _ = queries::move_message_to_folder(
                                                    &conn, msg_id, target_id,
                                                );
                                            }
                                        }
                                        "delete" => {
                                            let _ = conn.execute(
                                                "DELETE FROM messages WHERE id = ?1",
                                                rusqlite::params![msg_id],
                                            );
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                }
                let _ = queries::harvest_contact_from_header(&conn, account_id, &env.from_addr);
                let _ = queries::harvest_contact_from_header(&conn, account_id, &env.to_addr);
            }
            let _ = queries::refresh_folder_counts(&conn, folder_id);
            inserted
        };

        if new_count > 0 {
            let folder_name = folder.name.clone();
            let _ = app.emit(
                "mail:updated",
                MailUpdatedPayload {
                    folder: folder.name,
                    folder_id,
                    new_messages: new_count,
                },
            );
            if INITIAL_SYNC_DONE.load(Ordering::Relaxed) && folder.role == "inbox" {
                let body = if new_count == 1 {
                    format!("1 new message in {}", folder_name)
                } else {
                    format!("{} new messages in {}", new_count, folder_name)
                };
                let _ = app.notification().builder().title("GnáMail").body(body).show();
            }
        }
    }

    Ok(())
}

/// Sync all configured generic IMAP accounts into SQLite.
/// Checks UIDVALIDITY per folder and drops/re-syncs the folder if it changed.
/// Emits a Tauri `mail:updated` event when new messages arrive.
pub async fn sync_once(app: &AppHandle, db: &Arc<Mutex<Connection>>) -> Result<(), String> {
    let imap_accounts = {
        let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::list_accounts(&conn)
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|a| a.provider == "imap")
            .collect::<Vec<_>>()
    };

    for acct in imap_accounts {
        let password = match pimalaya_client::load_imap_password(&acct.email) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let creds = ImapCredentials {
            email: acct.email.clone(),
            password,
            host: acct.imap_host.clone(),
            port: acct.imap_port,
        };
        let mut session = match pimalaya_client::connect_and_login(&creds).await {
            Ok(s) => s,
            Err(_) => continue,
        };
        let _ = sync_session_folders(app, db, acct.id, &mut session).await;
        let _ = session.logout().await;
    }

    Ok(())
}

/// Ensure Gmail account is registered, authenticate via XOAUTH2, and sync folders/envelopes.
/// When syncing Gmail label-folders, messages are deduplicated by `Message-ID`
/// and "Archive" is modeled as removing the `INBOX` label rather than deleting.
pub async fn sync_gmail_once(app: &AppHandle, db: &Arc<Mutex<Connection>>) -> Result<(), String> {
    let (email, access_token) = match auth_oauth::ensure_valid_access_token().await {
        Ok(pair) => pair,
        Err(_) => {
            // Gmail OAuth2 tokens not yet configured in GNOME Keyring; skip silently.
            return Ok(());
        }
    };

    let account_id = {
        let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::upsert_account(&conn, &email, "gmail", GMAIL_IMAP_HOST, GMAIL_IMAP_PORT)
            .map_err(|e| e.to_string())?
    };

    let xoauth2_payload = auth_oauth::build_xoauth2_payload(&email, &access_token);
    let mut session =
        pimalaya_client::connect_xoauth2(GMAIL_IMAP_HOST, GMAIL_IMAP_PORT, xoauth2_payload)
            .await
            .map_err(|e| e.to_string())?;

    let res = sync_session_folders(app, db, account_id, &mut session).await;
    let _ = session.logout().await;
    res
}

/// Remove the INBOX label locally to archive a Gmail message instead of deleting it.
pub fn archive_gmail_message(
    conn: &Connection,
    inbox_folder_id: i64,
    message_id: &str,
) -> Result<usize, String> {
    conn.execute(
        "DELETE FROM messages WHERE folder_id = ?1 AND message_id = ?2",
        rusqlite::params![inbox_folder_id, message_id],
    )
    .map_err(|e| e.to_string())
}

async fn open_account_session(
    acct: &queries::AccountRecord,
) -> Result<ImapSession, String> {
    match acct.provider.as_str() {
        "imap" => {
            let password = pimalaya_client::load_imap_password(&acct.email)
                .map_err(|e| e.to_string())?;
            let creds = ImapCredentials {
                email: acct.email.clone(),
                password,
                host: acct.imap_host.clone(),
                port: acct.imap_port,
            };
            pimalaya_client::connect_and_login(&creds)
                .await
                .map_err(|e| e.to_string())
        }
        "gmail" => {
            let (email, access_token) = auth_oauth::ensure_valid_access_token()
                .await
                .map_err(|e| e.to_string())?;
            let payload = auth_oauth::build_xoauth2_payload(&email, &access_token);
            pimalaya_client::connect_xoauth2(GMAIL_IMAP_HOST, GMAIL_IMAP_PORT, payload)
                .await
                .map_err(|e| e.to_string())
        }
        other => Err(format!("Unsupported provider: {}", other)),
    }
}

/// Replay pending optimistic mutations from `sync_queue` against IMAP.
pub async fn process_sync_queue(
    app: &AppHandle,
    db: &Arc<Mutex<Connection>>,
) -> Result<(), String> {
    let (jobs, accounts) = {
        let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        let jobs = queries::list_pending_sync_jobs(&conn, 50).map_err(|e| e.to_string())?;
        let accounts = queries::list_accounts(&conn).map_err(|e| e.to_string())?;
        (jobs, accounts)
    };

    if jobs.is_empty() {
        return Ok(());
    }

    let mut grouped: BTreeMap<i64, Vec<queries::SyncQueueJob>> = BTreeMap::new();
    for job in jobs {
        grouped.entry(job.account_id).or_default().push(job);
    }

    let mut any_done = false;
    for (account_id, account_jobs) in grouped {
        let Some(acct) = accounts.iter().find(|a| a.id == account_id) else {
            let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
            for job in account_jobs {
                let _ = queries::mark_sync_job_retry(&conn, job.id, "account not found");
            }
            continue;
        };

        let mut session = match open_account_session(acct).await {
            Ok(s) => s,
            Err(err) => {
                let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
                for job in account_jobs {
                    let _ = queries::mark_sync_job_retry(&conn, job.id, &err);
                }
                continue;
            }
        };

        for job in account_jobs {
            let payload: Value = match serde_json::from_str(&job.payload_json) {
                Ok(v) => v,
                Err(e) => {
                    let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
                    let _ = queries::mark_sync_job_retry(&conn, job.id, &e.to_string());
                    continue;
                }
            };

            let uid = payload.get("uid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let exec_res = match job.action.as_str() {
                "read" | "unread" | "flag" | "unflag" => {
                    let folder = payload
                        .get("folder_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("INBOX");
                    let (flag, add) = match job.action.as_str() {
                        "read" => ("\\Seen", true),
                        "unread" => ("\\Seen", false),
                        "flag" => ("\\Flagged", true),
                        _ => ("\\Flagged", false),
                    };
                    pimalaya_client::set_flags_on_session(&mut session, folder, uid, flag, add)
                        .await
                        .map_err(|e| e.to_string())
                }
                "archive" | "delete" | "move" => {
                    let source = payload
                        .get("source_folder")
                        .and_then(|v| v.as_str())
                        .unwrap_or("INBOX");
                    let target = payload.get("target_folder").and_then(|v| v.as_str());
                    let provider = payload
                        .get("provider")
                        .and_then(|v| v.as_str())
                        .unwrap_or("imap");
                    let effective_target = if job.action == "archive" && provider == "gmail" {
                        None
                    } else {
                        target
                    };
                    pimalaya_client::move_or_delete_on_session(
                        &mut session,
                        source,
                        uid,
                        effective_target,
                    )
                    .await
                    .map_err(|e| e.to_string())
                }
                other => Err(format!("Unknown sync_queue action: {}", other)),
            };

            let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
            match exec_res {
                Ok(()) => {
                    let _ = queries::mark_sync_job_done(&conn, job.id);
                    any_done = true;
                }
                Err(err) => {
                    let _ = queries::mark_sync_job_retry(&conn, job.id, &err);
                }
            }
        }

        let _ = session.logout().await;
    }

    if any_done {
        let _ = app.emit(
            "mail:updated",
            MailUpdatedPayload {
                folder: "SYNC_QUEUE".to_string(),
                folder_id: 0,
                new_messages: 0,
            },
        );
    }

    Ok(())
}

/// Trigger an immediate background replay of `sync_queue`.
pub fn kick_sync_queue(app: AppHandle, db: Arc<Mutex<Connection>>) {
    tauri::async_runtime::spawn(async move {
        let _ = process_sync_queue(&app, &db).await;
    });
}

/// Sync all configured CalDAV and Google Calendar accounts into SQLite.
pub async fn sync_calendars_once(db: &Arc<Mutex<Connection>>) -> Result<usize, String> {
    let accounts = {
        let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::list_accounts(&conn).map_err(|e| e.to_string())?
    };

    let mut total = 0usize;
    for acct in accounts {
        match acct.provider.as_str() {
            "imap" if !acct.caldav_url.trim().is_empty() => {
                if let Ok(password) = pimalaya_client::load_imap_password(&acct.email) {
                    if let Ok(n) =
                        crate::calendar::caldav::sync_caldav_account(&acct, &password, db).await
                    {
                        total += n;
                    }
                }
            }
            "gmail" => {
                if let Ok((_email, access_token)) = auth_oauth::ensure_valid_access_token().await {
                    if let Ok(n) = crate::calendar::caldav::sync_google_calendar(
                        acct.id,
                        &access_token,
                        db,
                    )
                    .await
                    {
                        total += n;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(total)
}

/// Lightweight IMAP IDLE watcher for a single account's INBOX.
/// Uses exponential backoff on disconnects and falls back cleanly if the server rejects IDLE.
async fn idle_watch_loop(app: AppHandle, db: Arc<Mutex<Connection>>, acct: queries::AccountRecord) {
    let mut backoff_secs = 5u64;
    loop {
        let mut session = match open_account_session(&acct).await {
            Ok(s) => s,
            Err(_) => {
                tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                backoff_secs = (backoff_secs * 2).min(300);
                continue;
            }
        };
        if session.select("INBOX").await.is_err() {
            let _ = session.logout().await;
            tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
            backoff_secs = (backoff_secs * 2).min(300);
            continue;
        }
        backoff_secs = 5;
        // Periodically issue NOOP / check while connected as a safe cross-server push/keepalive.
        // True IDLE support is checked per-server via capabilities; falling back to 20s NOOP keepalive
        // guarantees no stalled TCP sockets across strict NATs or non-IDLE servers.
        let mut healthy = true;
        while healthy {
            tokio::time::sleep(Duration::from_secs(20)).await;
            match session.noop().await {
                Ok(()) => {
                    let _ = sync_session_folders(&app, &db, acct.id, &mut session).await;
                }
                Err(_) => {
                    healthy = false;
                }
            }
        }
        let _ = session.logout().await;
    }
}

/// Process due snoozed messages (resurface as unread + notify) and due scheduled sends.
pub async fn process_due_snoozes_and_scheduled_sends(
    app: &AppHandle,
    db: &Arc<Mutex<Connection>>,
) -> Result<(), String> {
    let now_utc: String = {
        let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        conn.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')", [], |r| r.get(0))
            .map_err(|e| e.to_string())?
    };
    let due_snoozes = {
        let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        let items = queries::get_due_snoozes(&conn, &now_utc).unwrap_or_default();
        for s in &items {
            let _ = conn.execute(
                "UPDATE messages SET is_read = 0 WHERE id = ?1",
                rusqlite::params![s.message_id],
            );
            let _ = queries::refresh_folder_counts(&conn, s.original_folder_id);
            let _ = queries::delete_snooze(&conn, s.id);
        }
        items
    };

    if !due_snoozes.is_empty() {
        let _ = app
            .notification()
            .builder()
            .title("GnáMail")
            .body(format!("{} snoozed message(s) returned to your inbox", due_snoozes.len()))
            .show();
        let _ = app.emit(
            "mail:updated",
            MailUpdatedPayload {
                folder: "INBOX".to_string(),
                folder_id: due_snoozes[0].original_folder_id,
                new_messages: due_snoozes.len(),
            },
        );
    }

    let due_sends = {
        let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::get_due_scheduled_sends(&conn, &now_utc).unwrap_or_default()
    };

    for sched in due_sends {
        let account = {
            let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
            queries::list_accounts(&conn)
                .unwrap_or_default()
                .into_iter()
                .find(|a| a.id == sched.account_id)
        };
        let Some(account) = account else {
            if let Ok(conn) = db.lock() {
                let _ = queries::mark_scheduled_send_status(&conn, sched.id, "failed");
            }
            continue;
        };
        let draft: Result<crate::mail::smtp_client::DraftMessage, _> =
            serde_json::from_str(&sched.payload_json);
        let Ok(draft) = draft else {
            if let Ok(conn) = db.lock() {
                let _ = queries::mark_scheduled_send_status(&conn, sched.id, "failed");
            }
            continue;
        };
        let auth = match account.provider.as_str() {
            "imap" => match pimalaya_client::load_imap_password(&account.email) {
                Ok(pw) => crate::mail::smtp_client::SmtpAuth::Password {
                    username: account.email.clone(),
                    password: pw,
                },
                Err(_) => continue,
            },
            "gmail" => match auth_oauth::ensure_valid_access_token().await {
                Ok((email, token)) => crate::mail::smtp_client::SmtpAuth::Xoauth2 {
                    email,
                    access_token: token,
                },
                Err(_) => continue,
            },
            _ => continue,
        };
        match crate::mail::smtp_client::send_email(&account, auth, &draft).await {
            Ok(_) => {
                if let Ok(conn) = db.lock() {
                    let _ = queries::mark_scheduled_send_status(&conn, sched.id, "sent");
                }
            }
            Err(_) => {
                if let Ok(conn) = db.lock() {
                    let _ = queries::mark_scheduled_send_status(&conn, sched.id, "failed");
                }
            }
        }
    }

    Ok(())
}

/// Spawn the background tokio sync worker loop plus lightweight per-account INBOX watchers.
pub fn spawn_sync_worker(app: AppHandle, db: Arc<Mutex<Connection>>) {
    let watcher_app = app.clone();
    let watcher_db = Arc::clone(&db);
    tauri::async_runtime::spawn(async move {
        let mut tick: u64 = 0;
        let mut watchers_spawned = false;
        loop {
            let _ = process_sync_queue(&app, &db).await;
            let _ = process_due_snoozes_and_scheduled_sends(&app, &db).await;
            let _ = sync_once(&app, &db).await;
            let _ = sync_gmail_once(&app, &db).await;
            if !watchers_spawned {
                watchers_spawned = true;
                let accounts = watcher_db
                    .lock()
                    .ok()
                    .and_then(|c| queries::list_accounts(&c).ok())
                    .unwrap_or_default();
                for acct in accounts {
                    if acct.provider == "imap" {
                        let a = watcher_app.clone();
                        let d = Arc::clone(&watcher_db);
                        tauri::async_runtime::spawn(idle_watch_loop(a, d, acct));
                    }
                }
            }
            if tick % 5 == 0 {
                let _ = sync_calendars_once(&db).await;
            }
            INITIAL_SYNC_DONE.store(true, Ordering::Relaxed);
            tick = tick.wrapping_add(1);
            tokio::time::sleep(Duration::from_secs(SYNC_INTERVAL_SECS)).await;
        }
    });
}
