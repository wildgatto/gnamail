use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::calendar::caldav;
use crate::db::fts::{self, SearchResult};
use crate::db::queries::{
    self, AccountRecord, AttachmentRecord, CachedMessage, CalendarEventRecord, FolderRecord,
};
use crate::mail::auth_oauth;
use crate::mail::pimalaya_client::{self, ImapCredentials};
use crate::mail::sanitizer;
use crate::mail::smtp_client::{self, DraftMessage, OutgoingAttachment, SmtpAuth};
use crate::mail::sync_worker;

pub struct DbState(pub Arc<Mutex<Connection>>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageBodyResponse {
    pub id: i64,
    pub subject: String,
    pub from_addr: String,
    pub to_addr: String,
    pub date_utc: String,
    pub sanitized_html: Option<String>,
    pub body_text: String,
    pub blocked_remote_images: bool,
    pub attachments: Vec<AttachmentRecord>,
}

fn open_external_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(target_os = "linux")]
    let cmd = "xdg-open";
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    return Err("Opening external URLs is only supported on Linux and macOS.".to_string());

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        std::process::Command::new(cmd)
            .arg(url)
            .spawn()
            .map_err(|e| format!("Failed to open browser with {}: {}", cmd, e))?;
        Ok(())
    }
}

#[tauri::command]
pub fn list_accounts(state: State<'_, DbState>) -> Result<Vec<AccountRecord>, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::list_accounts(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn add_imap_account(
    app: AppHandle,
    state: State<'_, DbState>,
    email: String,
    password: String,
    imap_host: String,
    imap_port: u16,
    smtp_host: Option<String>,
    smtp_port: Option<u16>,
    caldav_url: Option<String>,
    display_name: Option<String>,
) -> Result<AccountRecord, String> {
    let trimmed_email = email.trim().to_string();
    let trimmed_host = imap_host.trim().to_string();
    if trimmed_email.is_empty() || password.is_empty() || trimmed_host.is_empty() {
        return Err("Email, password, and IMAP host are required.".to_string());
    }

    let (default_smtp_host, default_smtp_port) =
        smtp_client::derive_default_smtp("imap", &trimmed_host);
    let resolved_smtp_host = smtp_host
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(default_smtp_host);
    let resolved_smtp_port = smtp_port.unwrap_or(default_smtp_port);
    let resolved_caldav_url = caldav_url.map(|s| s.trim().to_string()).unwrap_or_default();

    let test_creds = ImapCredentials {
        email: trimmed_email.clone(),
        password: password.clone(),
        host: trimmed_host.clone(),
        port: imap_port,
    };
    let mut session = pimalaya_client::connect_and_login(&test_creds)
        .await
        .map_err(|e| format!("Login verification failed: {}", e))?;
    let _ = session.logout().await;

    pimalaya_client::save_imap_password(&trimmed_email, &password).map_err(|e| e.to_string())?;

    let account = {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        let id = queries::upsert_account_full(
            &conn,
            &trimmed_email,
            "imap",
            &trimmed_host,
            imap_port,
            &resolved_smtp_host,
            resolved_smtp_port,
            &resolved_caldav_url,
        )
        .map_err(|e| e.to_string())?;
        AccountRecord {
            id,
            email: trimmed_email,
            provider: "imap".to_string(),
            display_name: display_name.unwrap_or_default(),
            imap_host: trimmed_host,
            imap_port,
            smtp_host: resolved_smtp_host,
            smtp_port: resolved_smtp_port,
            caldav_url: resolved_caldav_url,
            signature: String::new(),
        }
    };

    let db = Arc::clone(&state.0);
    let _ = sync_worker::sync_once(&app, &db).await;

    Ok(account)
}

#[tauri::command]
pub fn remove_account(state: State<'_, DbState>, account_id: i64) -> Result<(), String> {
    let account = {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        let found = queries::list_accounts(&conn)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|a| a.id == account_id);
        queries::delete_account(&conn, account_id).map_err(|e| e.to_string())?;
        found
    };
    if let Some(acct) = account {
        if acct.provider == "imap" {
            let _ = pimalaya_client::delete_imap_password(&acct.email);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn check_gmail_credentials() -> bool {
    auth_oauth::has_gmail_credentials()
}

#[tauri::command]
pub fn has_gmail_oauth_config() -> bool {
    auth_oauth::load_client_id().is_ok()
}

#[tauri::command]
pub fn save_gmail_oauth_config(
    client_id: String,
    client_secret: Option<String>,
) -> Result<(), String> {
    auth_oauth::save_oauth_config(&client_id, client_secret.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn start_gmail_oauth(app: AppHandle, state: State<'_, DbState>) -> Result<String, String> {
    let client_id = auth_oauth::load_client_id().map_err(|e| e.to_string())?;
    let pkce = auth_oauth::generate_pkce().map_err(|e| e.to_string())?;
    let oauth_state = auth_oauth::generate_state().map_err(|e| e.to_string())?;
    let (listener, redirect_uri) = auth_oauth::bind_loopback_listener()
        .await
        .map_err(|e| e.to_string())?;

    let auth_url =
        auth_oauth::build_auth_url(&client_id, &redirect_uri, &oauth_state, &pkce.challenge)
            .map_err(|e| e.to_string())?;

    open_external_url(&auth_url)?;

    let code = auth_oauth::listen_for_auth_code(listener, &oauth_state)
        .await
        .map_err(|e| e.to_string())?;

    let tokens =
        auth_oauth::exchange_code_for_tokens(&client_id, &code, &redirect_uri, &pkce.verifier)
            .await
            .map_err(|e| e.to_string())?;

    let email = auth_oauth::fetch_google_email(&tokens.access_token)
        .await
        .map_err(|e| e.to_string())?;

    auth_oauth::store_gmail_tokens(&email, &tokens).map_err(|e| e.to_string())?;

    let db = Arc::clone(&state.0);
    let _ = sync_worker::sync_gmail_once(&app, &db).await;

    Ok(email)
}

#[tauri::command]
pub fn list_cached_folders(state: State<'_, DbState>) -> Result<Vec<FolderRecord>, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::list_cached_folders(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_cached_messages(
    state: State<'_, DbState>,
    folder_id: i64,
    limit: usize,
    offset: usize,
) -> Result<Vec<CachedMessage>, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::get_cached_messages(&conn, folder_id, limit, offset).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_unified_inbox_messages(
    state: State<'_, DbState>,
    limit: usize,
    offset: usize,
) -> Result<Vec<CachedMessage>, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::get_unified_inbox_messages(&conn, limit, offset).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn trigger_sync(app: AppHandle, state: State<'_, DbState>) -> Result<(), String> {
    let db = Arc::clone(&state.0);
    sync_worker::sync_once(&app, &db).await?;
    sync_worker::sync_gmail_once(&app, &db).await
}

#[tauri::command]
pub fn search_messages(
    state: State<'_, DbState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<SearchResult>, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    fts::search_messages(&conn, &query, limit.unwrap_or(50)).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_message_body(
    state: State<'_, DbState>,
    message_id: i64,
    allow_remote_images: bool,
) -> Result<MessageBodyResponse, String> {
    let mut record = {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::get_message_by_id(&conn, message_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("Message {} not found", message_id))?
    };

    let needs_fetch = record.body_text.trim().is_empty()
        && record
            .body_html
            .as_deref()
            .map(|s| s.trim().is_empty())
            .unwrap_or(true);

    if needs_fetch {
        let mut session = match record.account_provider.as_str() {
            "imap" => {
                let password = pimalaya_client::load_imap_password(&record.account_email)
                    .map_err(|e| e.to_string())?;
                let creds = ImapCredentials {
                    email: record.account_email.clone(),
                    password,
                    host: record.imap_host.clone(),
                    port: record.imap_port,
                };
                pimalaya_client::connect_and_login(&creds)
                    .await
                    .map_err(|e| e.to_string())?
            }
            "gmail" => {
                let (email, access_token) = auth_oauth::ensure_valid_access_token()
                    .await
                    .map_err(|e| e.to_string())?;
                let payload = auth_oauth::build_xoauth2_payload(&email, &access_token);
                pimalaya_client::connect_xoauth2(
                    auth_oauth::GMAIL_IMAP_HOST,
                    auth_oauth::GMAIL_IMAP_PORT,
                    payload,
                )
                .await
                .map_err(|e| e.to_string())?
            }
            other => {
                return Err(format!("Unsupported mail provider: {}", other));
            }
        };

        let parsed_res = pimalaya_client::fetch_message_body_on_session(
            &mut session,
            &record.folder_name,
            record.uid,
        )
        .await;
        let _ = session.logout().await;
        let parsed = parsed_res.map_err(|e| e.to_string())?;

        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::save_message_body(
            &conn,
            message_id,
            &parsed.body_text,
            parsed.body_html.as_deref(),
            &parsed.snippet,
            parsed.message_id.as_deref(),
            &parsed.to_addr,
            &parsed.attachments,
        )
        .map_err(|e| e.to_string())?;

        record = queries::get_message_by_id(&conn, message_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("Message {} disappeared", message_id))?;
    }

    let attachments = {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::list_message_attachments(&conn, message_id).map_err(|e| e.to_string())?
    };

    let (sanitized_html, blocked_remote_images) = match record.body_html.as_deref() {
        Some(raw_html) if !raw_html.trim().is_empty() => {
            let out = sanitizer::sanitize_email_html(raw_html, allow_remote_images);
            (Some(out.html), out.blocked_remote_images)
        }
        _ => (None, false),
    };

    Ok(MessageBodyResponse {
        id: record.id,
        subject: record.subject,
        from_addr: record.from_addr,
        to_addr: record.to_addr,
        date_utc: record.date_utc,
        sanitized_html,
        body_text: record.body_text,
        blocked_remote_images,
        attachments,
    })
}

#[tauri::command]
pub fn mark_message_read(
    app: AppHandle,
    state: State<'_, DbState>,
    message_id: i64,
    is_read: bool,
) -> Result<(), String> {
    {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::set_message_read(&conn, message_id, is_read).map_err(|e| e.to_string())?;
    }
    sync_worker::kick_sync_queue(app, Arc::clone(&state.0));
    Ok(())
}

#[tauri::command]
pub fn toggle_message_flag(
    app: AppHandle,
    state: State<'_, DbState>,
    message_id: i64,
    is_flagged: bool,
) -> Result<(), String> {
    {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::set_message_flagged(&conn, message_id, is_flagged).map_err(|e| e.to_string())?;
    }
    sync_worker::kick_sync_queue(app, Arc::clone(&state.0));
    Ok(())
}

#[tauri::command]
pub fn archive_message(
    app: AppHandle,
    state: State<'_, DbState>,
    message_id: i64,
) -> Result<(), String> {
    {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::move_message_to_role(&conn, message_id, "archive").map_err(|e| e.to_string())?;
    }
    sync_worker::kick_sync_queue(app, Arc::clone(&state.0));
    Ok(())
}

#[tauri::command]
pub fn delete_message(
    app: AppHandle,
    state: State<'_, DbState>,
    message_id: i64,
) -> Result<(), String> {
    {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::move_message_to_role(&conn, message_id, "trash").map_err(|e| e.to_string())?;
    }
    sync_worker::kick_sync_queue(app, Arc::clone(&state.0));
    Ok(())
}

#[tauri::command]
pub async fn empty_trash(
    state: State<'_, DbState>,
    folder_id: i64,
) -> Result<usize, String> {
    let (folder, account) = {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        let folder = queries::list_cached_folders(&conn)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|f| f.id == folder_id)
            .ok_or_else(|| format!("Folder {} not found", folder_id))?;
        if folder.role != "trash" {
            return Err("Only the Trash folder can be emptied.".to_string());
        }
        let account = queries::list_accounts(&conn)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|a| a.id == folder.account_id)
            .ok_or_else(|| format!("Account {} not found", folder.account_id))?;
        (folder, account)
    };

    // Best-effort IMAP expunge (proceed with local delete if offline/empty).
    let session_res = match account.provider.as_str() {
        "imap" => match pimalaya_client::load_imap_password(&account.email) {
            Ok(password) => {
                let creds = ImapCredentials {
                    email: account.email.clone(),
                    password,
                    host: account.imap_host.clone(),
                    port: account.imap_port,
                };
                pimalaya_client::connect_and_login(&creds)
                    .await
                    .map_err(|e| e.to_string())
            }
            Err(e) => Err(e.to_string()),
        },
        "gmail" => match auth_oauth::ensure_valid_access_token().await {
            Ok((email, access_token)) => {
                let payload = auth_oauth::build_xoauth2_payload(&email, &access_token);
                pimalaya_client::connect_xoauth2(
                    auth_oauth::GMAIL_IMAP_HOST,
                    auth_oauth::GMAIL_IMAP_PORT,
                    payload,
                )
                .await
                .map_err(|e| e.to_string())
            }
            Err(e) => Err(e.to_string()),
        },
        other => Err(format!("Unsupported mail provider: {}", other)),
    };

    if let Ok(mut session) = session_res {
        let _ = pimalaya_client::empty_folder_on_session(&mut session, &folder.name).await;
        let _ = session.logout().await;
    }

    let deleted = {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        let n = queries::clear_folder_messages(&conn, folder_id).map_err(|e| e.to_string())?;
        queries::refresh_folder_counts(&conn, folder_id).map_err(|e| e.to_string())?;
        n
    };
    Ok(deleted)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn send_message(
    app: AppHandle,
    state: State<'_, DbState>,
    account_id: i64,
    to: Vec<String>,
    cc: Vec<String>,
    bcc: Vec<String>,
    subject: String,
    body_text: String,
    body_html: Option<String>,
    in_reply_to: Option<String>,
    references: Option<String>,
    attachments: Vec<OutgoingAttachment>,
) -> Result<(), String> {
    let (account, sent_folder) = {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        let acct = queries::list_accounts(&conn)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|a| a.id == account_id)
            .ok_or_else(|| format!("Account {} not found", account_id))?;
        let sent = queries::get_sent_folder_name(&conn, account_id).unwrap_or(None);
        (acct, sent)
    };

    let draft = DraftMessage {
        to,
        cc,
        bcc,
        subject,
        body_text,
        body_html,
        in_reply_to,
        references,
        attachments,
    };

    let auth = match account.provider.as_str() {
        "imap" => {
            let password = pimalaya_client::load_imap_password(&account.email)
                .map_err(|e| e.to_string())?;
            SmtpAuth::Password {
                username: account.email.clone(),
                password,
            }
        }
        "gmail" => {
            let (email, access_token) = auth_oauth::ensure_valid_access_token()
                .await
                .map_err(|e| e.to_string())?;
            SmtpAuth::Xoauth2 {
                email,
                access_token,
            }
        }
        other => return Err(format!("Unsupported mail provider: {}", other)),
    };

    let raw_bytes = smtp_client::send_email(&account, auth, &draft).await?;

    // For non-Gmail IMAP accounts, append a copy into the Sent folder.
    if account.provider == "imap" {
        let target_sent = sent_folder.unwrap_or_else(|| "Sent".to_string());
        if let Ok(password) = pimalaya_client::load_imap_password(&account.email) {
            let creds = ImapCredentials {
                email: account.email.clone(),
                password,
                host: account.imap_host.clone(),
                port: account.imap_port,
            };
            if let Ok(mut session) = pimalaya_client::connect_and_login(&creds).await {
                let _ = pimalaya_client::append_message_on_session(
                    &mut session,
                    &target_sent,
                    &raw_bytes,
                )
                .await;
                let _ = session.logout().await;
            }
        }
        let db = Arc::clone(&state.0);
        let _ = sync_worker::sync_once(&app, &db).await;
    } else if account.provider == "gmail" {
        let db = Arc::clone(&state.0);
        let _ = sync_worker::sync_gmail_once(&app, &db).await;
    }

    Ok(())
}

#[tauri::command]
pub fn open_external_link(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err("Only http:// and https:// links can be opened externally.".to_string());
    }
    open_external_url(trimmed)
}

#[tauri::command]
pub async fn download_attachment(
    app: AppHandle,
    state: State<'_, DbState>,
    message_id: i64,
    attachment_index: usize,
) -> Result<String, String> {
    let record = {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::get_message_by_id(&conn, message_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("Message {} not found", message_id))?
    };

    let mut session = match record.account_provider.as_str() {
        "imap" => {
            let password = pimalaya_client::load_imap_password(&record.account_email)
                .map_err(|e| e.to_string())?;
            let creds = ImapCredentials {
                email: record.account_email.clone(),
                password,
                host: record.imap_host.clone(),
                port: record.imap_port,
            };
            pimalaya_client::connect_and_login(&creds)
                .await
                .map_err(|e| e.to_string())?
        }
        "gmail" => {
            let (email, access_token) = auth_oauth::ensure_valid_access_token()
                .await
                .map_err(|e| e.to_string())?;
            let payload = auth_oauth::build_xoauth2_payload(&email, &access_token);
            pimalaya_client::connect_xoauth2(
                auth_oauth::GMAIL_IMAP_HOST,
                auth_oauth::GMAIL_IMAP_PORT,
                payload,
            )
            .await
            .map_err(|e| e.to_string())?
        }
        other => return Err(format!("Unsupported mail provider: {}", other)),
    };

    let raw_res = pimalaya_client::fetch_raw_message_on_session(
        &mut session,
        &record.folder_name,
        record.uid,
    )
    .await;
    let _ = session.logout().await;
    let raw = raw_res.map_err(|e| e.to_string())?;

    let msg = mail_parser::MessageParser::default()
        .parse(&raw)
        .ok_or_else(|| "Failed to parse RFC 5322 message".to_string())?;

    use mail_parser::MimeHeaders;
    let att = msg
        .attachment(attachment_index)
        .ok_or_else(|| format!("Attachment index {} not found", attachment_index))?;
    let safe_name = pimalaya_client::sanitize_attachment_filename(
        att.attachment_name().unwrap_or("attachment"),
    );

    let downloads_dir = app
        .path()
        .download_dir()
        .map_err(|e| format!("Could not locate Downloads directory: {}", e))?;
    std::fs::create_dir_all(&downloads_dir)
        .map_err(|e| format!("Failed to create Downloads directory: {}", e))?;

    let mut dest = downloads_dir.join(&safe_name);
    if dest.exists() {
        let stem = dest
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("attachment")
            .to_string();
        let ext = dest
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{}", e))
            .unwrap_or_default();
        let mut n = 1u32;
        while dest.exists() {
            dest = downloads_dir.join(format!("{} ({}){}", stem, n, ext));
            n += 1;
        }
    }

    std::fs::write(&dest, att.contents())
        .map_err(|e| format!("Failed to write attachment: {}", e))?;

    Ok(dest.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn load_older_messages(
    state: State<'_, DbState>,
    folder_id: i64,
) -> Result<usize, String> {
    let (folder, account, cached_count) = {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        let folder = queries::list_cached_folders(&conn)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|f| f.id == folder_id)
            .ok_or_else(|| format!("Folder {} not found", folder_id))?;
        let account = queries::list_accounts(&conn)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|a| a.id == folder.account_id)
            .ok_or_else(|| format!("Account {} not found", folder.account_id))?;
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE folder_id = ?1",
                rusqlite::params![folder_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        (folder, account, usize::try_from(count).unwrap_or(0))
    };

    let mut session = match account.provider.as_str() {
        "imap" => {
            let password = pimalaya_client::load_imap_password(&account.email)
                .map_err(|e| e.to_string())?;
            let creds = ImapCredentials {
                email: account.email.clone(),
                password,
                host: account.imap_host.clone(),
                port: account.imap_port,
            };
            pimalaya_client::connect_and_login(&creds)
                .await
                .map_err(|e| e.to_string())?
        }
        "gmail" => {
            let (email, access_token) = auth_oauth::ensure_valid_access_token()
                .await
                .map_err(|e| e.to_string())?;
            let payload = auth_oauth::build_xoauth2_payload(&email, &access_token);
            pimalaya_client::connect_xoauth2(
                auth_oauth::GMAIL_IMAP_HOST,
                auth_oauth::GMAIL_IMAP_PORT,
                payload,
            )
            .await
            .map_err(|e| e.to_string())?
        }
        other => return Err(format!("Unsupported mail provider: {}", other)),
    };

    let res = pimalaya_client::fetch_envelopes_page_on_session(
        &mut session,
        &folder.name,
        50,
        cached_count,
    )
    .await;
    let _ = session.logout().await;
    let (_uidvalidity, envelopes) = res.map_err(|e| e.to_string())?;
    let fetched = envelopes.len();

    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    for env in &envelopes {
        queries::upsert_envelope(&conn, account.id, folder.id, env)
            .map_err(|e| e.to_string())?;
    }
    queries::refresh_folder_counts(&conn, folder.id).map_err(|e| e.to_string())?;
    Ok(fetched)
}

#[tauri::command]
pub fn list_calendar_events(
    state: State<'_, DbState>,
    start_utc: String,
    end_utc: String,
) -> Result<Vec<CalendarEventRecord>, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::list_calendar_events(&conn, &start_utc, &end_utc).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn sync_calendars(state: State<'_, DbState>) -> Result<usize, String> {
    let db = Arc::clone(&state.0);
    sync_worker::sync_calendars_once(&db).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn create_calendar_event(
    state: State<'_, DbState>,
    account_id: i64,
    summary: String,
    description: String,
    location: String,
    start_utc: String,
    end_utc: String,
    all_day: bool,
) -> Result<CalendarEventRecord, String> {
    let account = {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::list_accounts(&conn)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|a| a.id == account_id)
            .ok_or_else(|| format!("Account {} not found", account_id))?
    };

    let imap_password = if account.provider == "imap" {
        pimalaya_client::load_imap_password(&account.email).ok()
    } else {
        None
    };
    let google_token = if account.provider == "gmail" {
        auth_oauth::ensure_valid_access_token()
            .await
            .ok()
            .map(|(_, t)| t)
    } else {
        None
    };

    let db = Arc::clone(&state.0);
    caldav::create_event_local_and_remote(
        &account,
        imap_password.as_deref(),
        google_token.as_deref(),
        &summary,
        &description,
        &location,
        &start_utc,
        &end_utc,
        all_day,
        &db,
    )
    .await
}

#[tauri::command]
pub fn delete_calendar_event(state: State<'_, DbState>, event_id: i64) -> Result<bool, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    let deleted = queries::delete_calendar_event(&conn, event_id).map_err(|e| e.to_string())?;
    Ok(deleted > 0)
}

#[tauri::command]
pub fn list_contacts(
    state: State<'_, DbState>,
    query: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<queries::ContactRecord>, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::list_contacts(&conn, query.as_deref(), limit.unwrap_or(200))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_contact(
    state: State<'_, DbState>,
    email: String,
    display_name: String,
    phone: String,
    organization: String,
) -> Result<queries::ContactRecord, String> {
    let trimmed = email.trim();
    if trimmed.is_empty() || !trimmed.contains('@') {
        return Err("Please enter a valid email address.".to_string());
    }
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::upsert_contact(
        &conn,
        None,
        trimmed,
        &display_name,
        &phone,
        &organization,
        "manual",
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_contact(state: State<'_, DbState>, contact_id: i64) -> Result<bool, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    let deleted = queries::delete_contact(&conn, contact_id).map_err(|e| e.to_string())?;
    Ok(deleted > 0)
}

#[tauri::command]
pub fn update_account_settings(
    state: State<'_, DbState>,
    account_id: i64,
    display_name: String,
    smtp_host: String,
    smtp_port: u16,
    caldav_url: String,
    signature: String,
) -> Result<bool, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    let updated = queries::update_account_settings(
        &conn,
        account_id,
        &display_name,
        &smtp_host,
        smtp_port,
        &caldav_url,
        &signature,
    )
    .map_err(|e| e.to_string())?;
    Ok(updated > 0)
}

#[tauri::command]
pub fn get_thread_messages(
    state: State<'_, DbState>,
    thread_id: String,
) -> Result<Vec<CachedMessage>, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::get_thread_messages(&conn, &thread_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_drafts(
    state: State<'_, DbState>,
    account_id: Option<i64>,
) -> Result<Vec<queries::DraftRecord>, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::list_drafts(&conn, account_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_draft(
    state: State<'_, DbState>,
    draft_id: Option<i64>,
    account_id: i64,
    to_addr: String,
    cc_addr: String,
    bcc_addr: String,
    subject: String,
    body_text: String,
    body_html: Option<String>,
) -> Result<i64, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::save_draft(
        &conn,
        draft_id,
        account_id,
        &to_addr,
        &cc_addr,
        &bcc_addr,
        &subject,
        &body_text,
        body_html.as_deref(),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_draft(state: State<'_, DbState>, draft_id: i64) -> Result<(), String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::delete_draft(&conn, draft_id).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn move_message_to_folder(
    app: AppHandle,
    state: State<'_, DbState>,
    message_id: i64,
    target_folder_id: i64,
) -> Result<(), String> {
    {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::move_message_to_folder(&conn, message_id, target_folder_id)
            .map_err(|e| e.to_string())?;
    }
    sync_worker::kick_sync_queue(app, Arc::clone(&state.0));
    Ok(())
}

async fn open_imap_session_for_account(acct: &AccountRecord) -> Result<pimalaya_client::ImapSession, String> {
    match acct.provider.as_str() {
        "imap" => {
            let password = pimalaya_client::load_imap_password(&acct.email).map_err(|e| e.to_string())?;
            let creds = ImapCredentials {
                email: acct.email.clone(),
                password,
                host: acct.imap_host.clone(),
                port: acct.imap_port,
            };
            pimalaya_client::connect_and_login(&creds).await.map_err(|e| e.to_string())
        }
        "gmail" => {
            let (email, access_token) = auth_oauth::ensure_valid_access_token().await.map_err(|e| e.to_string())?;
            let payload = auth_oauth::build_xoauth2_payload(&email, &access_token);
            pimalaya_client::connect_xoauth2(auth_oauth::GMAIL_IMAP_HOST, auth_oauth::GMAIL_IMAP_PORT, payload)
                .await
                .map_err(|e| e.to_string())
        }
        other => Err(format!("Unsupported provider: {}", other)),
    }
}

#[tauri::command]
pub async fn create_folder(
    state: State<'_, DbState>,
    account_id: i64,
    name: String,
) -> Result<i64, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Folder name cannot be empty.".into());
    }
    let acct = {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::list_accounts(&conn)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|a| a.id == account_id)
            .ok_or_else(|| "Account not found.".to_string())?
    };
    let mut session = open_imap_session_for_account(&acct).await?;
    let res = pimalaya_client::create_folder_on_session(&mut session, trimmed).await;
    let _ = session.logout().await;
    res.map_err(|e| e.to_string())?;

    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::upsert_folder(&conn, account_id, trimmed, "custom", None, 0)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn rename_folder(
    state: State<'_, DbState>,
    folder_id: i64,
    new_name: String,
) -> Result<(), String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err("Folder name cannot be empty.".into());
    }
    let (folder, acct) = {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        let folder = queries::get_folder_by_id(&conn, folder_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Folder not found.".to_string())?;
        let acct = queries::list_accounts(&conn)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|a| a.id == folder.account_id)
            .ok_or_else(|| "Account not found.".to_string())?;
        (folder, acct)
    };
    let mut session = open_imap_session_for_account(&acct).await?;
    let res = pimalaya_client::rename_folder_on_session(&mut session, &folder.name, trimmed).await;
    let _ = session.logout().await;
    res.map_err(|e| e.to_string())?;

    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::rename_folder_local(&conn, folder_id, trimmed).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn delete_folder(
    state: State<'_, DbState>,
    folder_id: i64,
) -> Result<(), String> {
    let (folder, acct) = {
        let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        let folder = queries::get_folder_by_id(&conn, folder_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "Folder not found.".to_string())?;
        if folder.role != "custom" {
            return Err("System folders cannot be deleted.".into());
        }
        let acct = queries::list_accounts(&conn)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|a| a.id == folder.account_id)
            .ok_or_else(|| "Account not found.".to_string())?;
        (folder, acct)
    };
    let mut session = open_imap_session_for_account(&acct).await?;
    let res = pimalaya_client::delete_folder_on_session(&mut session, &folder.name).await;
    let _ = session.logout().await;
    res.map_err(|e| e.to_string())?;

    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    queries::delete_folder_local(&conn, folder_id).map_err(|e| e.to_string())?;
    Ok(())
}
