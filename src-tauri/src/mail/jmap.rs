use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const KEYRING_SERVICE: &str = "gnamail.jmap";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JmapSession {
    #[serde(rename = "apiUrl")]
    pub api_url: String,
    #[serde(rename = "primaryAccounts")]
    pub primary_accounts: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JmapMailbox {
    pub id: String,
    pub name: String,
    pub role: Option<String>,
    #[serde(rename = "unreadEmails")]
    pub unread_emails: Option<u64>,
    #[serde(rename = "totalEmails")]
    pub total_emails: Option<u64>,
}

/// Store a JMAP Bearer token in the OS keyring (`gnamail.jmap`).
pub fn save_jmap_token(account_email: &str, token: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, account_email)
        .map_err(|e| format!("Keyring error: {}", e))?;
    entry
        .set_password(token.trim())
        .map_err(|e| format!("Failed to store JMAP token in keyring: {}", e))
}

/// Load a JMAP Bearer token from the OS keyring.
pub fn load_jmap_token(account_email: &str) -> Result<String, String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, account_email)
        .map_err(|e| format!("Keyring error: {}", e))?;
    entry
        .get_password()
        .map_err(|e| format!("JMAP token not found in keyring: {}", e))
}

/// Build the JMAP `Mailbox/get` request payload.
pub fn build_mailbox_get_request(account_id: &str) -> Value {
    json!({
        "using": ["urn:ietf:params:jmap:core", "urn:ietf:params:jmap:mail"],
        "methodCalls": [
            ["Mailbox/get", { "accountId": account_id }, "mb0"]
        ]
    })
}

/// Build the JMAP `Email/query` + `Email/get` request payload for a mailbox.
pub fn build_email_query_request(account_id: &str, mailbox_id: &str, limit: usize) -> Value {
    json!({
        "using": ["urn:ietf:params:jmap:core", "urn:ietf:params:jmap:mail"],
        "methodCalls": [
            ["Email/query", {
                "accountId": account_id,
                "filter": { "inMailbox": mailbox_id },
                "sort": [{ "property": "receivedAt", "isAscending": false }],
                "limit": limit
            }, "q0"],
            ["Email/get", {
                "accountId": account_id,
                "#ids": { "resultOf": "q0", "name": "Email/query", "path": "/ids" },
                "properties": ["id", "threadId", "subject", "from", "to", "receivedAt", "preview", "keywords"]
            }, "g0"]
        ]
    })
}

/// Discover JMAP session endpoints from `https://<host>/.well-known/jmap`.
pub async fn discover_jmap_session(base_url: &str, bearer_token: &str) -> Result<JmapSession, String> {
    let url = format!("{}/.well-known/jmap", base_url.trim_end_matches('/'));
    let client = Client::new();
    let resp = client
        .get(&url)
        .bearer_auth(bearer_token)
        .send()
        .await
        .map_err(|e| format!("JMAP discovery failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("JMAP discovery returned HTTP {}", resp.status()));
    }
    resp.json::<JmapSession>()
        .await
        .map_err(|e| format!("Invalid JMAP session JSON: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_jmap_method_calls() {
        let mb = build_mailbox_get_request("acc1");
        assert_eq!(mb["methodCalls"][0][0], "Mailbox/get");
        assert_eq!(mb["methodCalls"][0][1]["accountId"], "acc1");

        let q = build_email_query_request("acc1", "mb1", 50);
        assert_eq!(q["methodCalls"][0][0], "Email/query");
        assert_eq!(q["methodCalls"][1][0], "Email/get");
        assert_eq!(q["methodCalls"][0][1]["limit"], 50);
    }
}
