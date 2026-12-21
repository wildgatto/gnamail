use crate::mail::pimalaya_client::{self, EnvelopeSummary, FolderInfo};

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
pub async fn list_envelopes(folder: Option<String>, limit: Option<usize>) -> Result<Vec<EnvelopeSummary>, String> {
    let creds = pimalaya_client::load_purelymail_credentials().map_err(|e| e.to_string())?;
    let target_folder = folder.unwrap_or_else(|| "INBOX".to_string());
    let target_limit = limit.unwrap_or(50);
    pimalaya_client::fetch_envelopes(&creds, &target_folder, target_limit)
        .await
        .map_err(|e| e.to_string())
}
