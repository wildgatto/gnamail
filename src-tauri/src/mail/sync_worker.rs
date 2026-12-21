use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::Connection;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::db::queries;
use crate::mail::auth_oauth::{self, GMAIL_IMAP_HOST, GMAIL_IMAP_PORT};
use crate::mail::pimalaya_client::{
    self, PURELYMAIL_IMAP_HOST, PURELYMAIL_IMAP_PORT,
};

pub const SYNC_INTERVAL_SECS: u64 = 60;
pub const INITIAL_FOLDER_LIMIT: usize = 50;

#[derive(Debug, Clone, Serialize)]
pub struct MailUpdatedPayload {
    pub folder: String,
    pub folder_id: i64,
    pub new_messages: usize,
}

/// Sync Purelymail folders and envelopes into SQLite.
/// Checks UIDVALIDITY per folder and drops/re-syncs the folder if it changed.
/// Emits a Tauri `mail:updated` event when new messages arrive.
pub async fn sync_once(app: &AppHandle, db: &Arc<Mutex<Connection>>) -> Result<(), String> {
    let creds = match pimalaya_client::load_purelymail_credentials() {
        Ok(c) => c,
        Err(_) => {
            // Credentials not yet configured in GNOME Keyring; skip silently.
            return Ok(());
        }
    };

    let account_id = {
        let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::upsert_account(
            &conn,
            &creds.email,
            "purelymail",
            PURELYMAIL_IMAP_HOST,
            PURELYMAIL_IMAP_PORT,
        )
        .map_err(|e| e.to_string())?
    };

    let mut session = pimalaya_client::connect_and_login(&creds)
        .await
        .map_err(|e| e.to_string())?;

    let folders = match pimalaya_client::fetch_folders_on_session(&mut session).await {
        Ok(f) => f,
        Err(e) => {
            let _ = session.logout().await;
            return Err(e.to_string());
        }
    };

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
            &mut session,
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

            let mut inserted = 0usize;
            for env in &envelopes {
                if let Ok(true) = queries::upsert_envelope(&conn, account_id, folder_id, env) {
                    inserted += 1;
                }
            }
            let _ = queries::refresh_folder_counts(&conn, folder_id);
            inserted
        };

        if new_count > 0 {
            let _ = app.emit(
                "mail:updated",
                MailUpdatedPayload {
                    folder: folder.name,
                    folder_id,
                    new_messages: new_count,
                },
            );
        }
    }

    let _ = session.logout().await;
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

    let folders = match pimalaya_client::fetch_folders_on_session(&mut session).await {
        Ok(f) => f,
        Err(e) => {
            let _ = session.logout().await;
            return Err(e.to_string());
        }
    };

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
            &mut session,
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

            let mut inserted = 0usize;
            for env in &envelopes {
                if let Ok(true) = queries::upsert_envelope(&conn, account_id, folder_id, env) {
                    inserted += 1;
                }
            }
            let _ = queries::refresh_folder_counts(&conn, folder_id);
            inserted
        };

        if new_count > 0 {
            let _ = app.emit(
                "mail:updated",
                MailUpdatedPayload {
                    folder: folder.name,
                    folder_id,
                    new_messages: new_count,
                },
            );
        }
    }

    let _ = session.logout().await;
    Ok(())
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

/// Spawn the background tokio sync worker loop.
pub fn spawn_sync_worker(app: AppHandle, db: Arc<Mutex<Connection>>) {
    tauri::async_runtime::spawn(async move {
        loop {
            let _ = sync_once(&app, &db).await;
            let _ = sync_gmail_once(&app, &db).await;
            tokio::time::sleep(Duration::from_secs(SYNC_INTERVAL_SECS)).await;
        }
    });
}
