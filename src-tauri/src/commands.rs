use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use tauri::State;

use crate::db::fts::{self, SearchResult};
use crate::db::queries::{self, CachedMessage};
use crate::mail::pimalaya_client::{self, EnvelopeSummary, FolderInfo};

pub struct DbState(pub Arc<Mutex<Connection>>);

#[tauri::command]
pub async fn check_purelymail_credentials() -> Result<bool, String> {
    pimalaya_client::has_purelymail_credentials().map_err(|e| e.to_string())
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
pub fn search_messages(
    state: State<'_, DbState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<SearchResult>, String> {
    let conn = state.0.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    fts::search_messages(&conn, &query, limit.unwrap_or(50)).map_err(|e| e.to_string())
}
