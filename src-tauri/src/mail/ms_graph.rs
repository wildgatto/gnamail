use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const KEYRING_SERVICE: &str = "gnamail.msgraph";
pub const GRAPH_BASE_URL: &str = "https://graph.microsoft.com/v1.0";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphMailFolder {
    pub id: String,
    #[serde(rename = "displayName")]
    pub display_name: String,
    #[serde(rename = "unreadItemCount")]
    pub unread_item_count: Option<u64>,
    #[serde(rename = "totalItemCount")]
    pub total_item_count: Option<u64>,
}

/// Save a Microsoft 365 Graph access token in the OS keyring (`gnamail.msgraph`).
pub fn save_msgraph_token(account_email: &str, token: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, account_email)
        .map_err(|e| format!("Keyring error: {}", e))?;
    entry
        .set_password(token.trim())
        .map_err(|e| format!("Failed to store Microsoft Graph token in keyring: {}", e))
}

/// Load a Microsoft 365 Graph access token from the OS keyring.
pub fn load_msgraph_token(account_email: &str) -> Result<String, String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, account_email)
        .map_err(|e| format!("Keyring error: {}", e))?;
    entry
        .get_password()
        .map_err(|e| format!("Microsoft Graph token not found in keyring: {}", e))
}

/// Fetch `/me/mailFolders` using a Bearer token.
pub async fn list_mail_folders(access_token: &str) -> Result<Vec<GraphMailFolder>, String> {
    let client = Client::new();
    let resp = client
        .get(format!("{}/me/mailFolders", GRAPH_BASE_URL))
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| format!("Graph list_mail_folders failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("Microsoft Graph returned HTTP {}", resp.status()));
    }
    let body: Value = resp.json().await.map_err(|e| e.to_string())?;
    let folders: Vec<GraphMailFolder> = body
        .get("value")
        .cloned()
        .ok_or_else(|| "Missing 'value' in Graph response".to_string())
        .and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()))?;
    Ok(folders)
}

/// Build the `/me/sendMail` JSON payload.
pub fn build_send_mail_payload(to: &str, subject: &str, body_text: &str) -> Value {
    json!({
        "message": {
            "subject": subject,
            "body": {
                "contentType": "Text",
                "content": body_text
            },
            "toRecipients": [
                { "emailAddress": { "address": to } }
            ]
        },
        "saveToSentItems": true
    })
}

/// Send an email via Microsoft Graph `/me/sendMail`.
pub async fn send_mail(
    access_token: &str,
    to: &str,
    subject: &str,
    body_text: &str,
) -> Result<(), String> {
    let client = Client::new();
    let payload = build_send_mail_payload(to, subject, body_text);
    let resp = client
        .post(format!("{}/me/sendMail", GRAPH_BASE_URL))
        .bearer_auth(access_token)
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("Graph sendMail failed: {}", e))?;
    if !resp.status().is_success() && resp.status().as_u16() != 202 {
        return Err(format!("Microsoft Graph sendMail returned HTTP {}", resp.status()));
    }
    Ok(())
}
