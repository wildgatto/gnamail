use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::db::fts::{self, SearchResult};
use crate::db::queries::{self, AttachmentRecord, CachedMessage, FolderRecord};
use crate::mail::auth_oauth;
use crate::mail::pimalaya_client::{self, EnvelopeSummary, FolderInfo};
use crate::mail::sanitizer;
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
pub async fn check_purelymail_credentials() -> Result<bool, String> {
    pimalaya_client::has_purelymail_credentials().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn save_purelymail_credentials(
    app: AppHandle,
    state: State<'_, DbState>,
    email: String,
    app_password: String,
) -> Result<(), String> {
    let trimmed_email = email.trim().to_string();
    if trimmed_email.is_empty() || app_password.is_empty() {
        return Err("Email and app password are required.".to_string());
    }
    let test_creds = pimalaya_client::PurelymailCredentials {
        email: trimmed_email.clone(),
        app_password: app_password.clone(),
    };
    let mut session = pimalaya_client::connect_and_login(&test_creds)
        .await
        .map_err(|e| format!("Login verification failed: {}", e))?;
    let _ = session.logout().await;

    pimalaya_client::save_purelymail_credentials(&trimmed_email, &app_password)
        .map_err(|e| e.to_string())?;
    let db = Arc::clone(&state.0);
    sync_worker::sync_once(&app, &db).await
}

#[tauri::command]
pub fn check_gmail_credentials() -> bool {
    auth_oauth::has_gmail_credentials()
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
pub async fn list_folders() -> Result<Vec<FolderInfo>, String> {
    let creds = pimalaya_client::load_purelymail_credentials().map_err(|e| e.to_string())?;
    pimalaya_client::fetch_folders(&creds)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_envelopes(
    folder: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<EnvelopeSummary>, String> {
    let creds = pimalaya_client::load_purelymail_credentials().map_err(|e| e.to_string())?;
    let target_folder = folder.unwrap_or_else(|| "INBOX".to_string());
    let target_limit = limit.unwrap_or(50);
    pimalaya_client::fetch_envelopes(&creds, &target_folder, target_limit)
        .await
        .map_err(|e| e.to_string())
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
            "purelymail" => {
                let creds =
                    pimalaya_client::load_purelymail_credentials().map_err(|e| e.to_string())?;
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
