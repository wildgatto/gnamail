use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use keyring::Entry;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

pub const KEYRING_SERVICE_GMAIL: &str = "gnamail.gmail";
pub const KEYRING_KEY_EMAIL: &str = "email";
pub const KEYRING_KEY_TOKENS: &str = "tokens_json";
pub const KEYRING_KEY_OAUTH_CLIENT_ID: &str = "oauth_client_id";
pub const KEYRING_KEY_OAUTH_CLIENT_SECRET: &str = "oauth_client_secret";

pub const ENV_GOOGLE_CLIENT_ID: &str = "GNAMAIL_GOOGLE_CLIENT_ID";
pub const ENV_GOOGLE_CLIENT_SECRET: &str = "GNAMAIL_GOOGLE_CLIENT_SECRET";
pub const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub const GOOGLE_USERINFO_URL: &str = "https://openidconnect.googleapis.com/v1/userinfo";
pub const GMAIL_SCOPES: &str = "https://mail.google.com/ https://www.googleapis.com/auth/calendar.events email";
pub const GMAIL_IMAP_HOST: &str = "imap.gmail.com";
pub const GMAIL_IMAP_PORT: u16 = 993;
pub const TOKEN_EXPIRY_SKEW_SECS: i64 = 60;
pub const OAUTH_TIMEOUT_SECS: u64 = 180;

#[derive(Debug, Error)]
pub enum OAuthError {
    #[error("Missing Google OAuth client ID (set {ENV_GOOGLE_CLIENT_ID})")]
    MissingClientId,
    #[error("Keyring error: {0}")]
    Keyring(#[from] keyring::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("OAuth error: {0}")]
    Protocol(String),
}

#[derive(Clone)]
pub struct PkceChallenge {
    pub verifier: String,
    pub challenge: String,
}

impl fmt::Debug for PkceChallenge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PkceChallenge")
            .field("verifier", &"<redacted>")
            .field("challenge", &self.challenge)
            .finish()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GmailTokenSet {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at_unix: i64,
}

impl fmt::Debug for GmailTokenSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GmailTokenSet")
            .field("access_token", &"<redacted>")
            .field("refresh_token", &"<redacted>")
            .field("expires_at_unix", &self.expires_at_unix)
            .finish()
    }
}

impl GmailTokenSet {
    pub fn is_expired(&self, now_unix: i64, skew_secs: i64) -> bool {
        now_unix + skew_secs >= self.expires_at_unix
    }
}

#[derive(Deserialize)]
struct TokenEndpointResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    expires_in: i64,
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn save_oauth_config(
    client_id: &str,
    client_secret: Option<&str>,
) -> Result<(), OAuthError> {
    let trimmed_id = client_id.trim();
    if trimmed_id.is_empty() {
        return Err(OAuthError::MissingClientId);
    }
    Entry::new(KEYRING_SERVICE_GMAIL, KEYRING_KEY_OAUTH_CLIENT_ID)?.set_password(trimmed_id)?;
    let secret_entry = Entry::new(KEYRING_SERVICE_GMAIL, KEYRING_KEY_OAUTH_CLIENT_SECRET)?;
    match client_secret.map(str::trim).filter(|s| !s.is_empty()) {
        Some(secret) => secret_entry.set_password(secret)?,
        None => {
            let _ = secret_entry.delete_credential();
        }
    }
    Ok(())
}

pub fn load_client_id() -> Result<String, OAuthError> {
    if let Ok(entry) = Entry::new(KEYRING_SERVICE_GMAIL, KEYRING_KEY_OAUTH_CLIENT_ID) {
        if let Ok(val) = entry.get_password() {
            let trimmed = val.trim().to_string();
            if !trimmed.is_empty() {
                return Ok(trimmed);
            }
        }
    }
    if let Ok(val) = std::env::var(ENV_GOOGLE_CLIENT_ID) {
        let trimmed = val.trim().to_string();
        if !trimmed.is_empty() {
            return Ok(trimmed);
        }
    }
    if let Some(val) = option_env!("GNAMAIL_GOOGLE_CLIENT_ID") {
        let trimmed = val.trim().to_string();
        if !trimmed.is_empty() {
            return Ok(trimmed);
        }
    }
    Err(OAuthError::MissingClientId)
}

pub fn load_client_secret() -> Option<String> {
    if let Ok(entry) = Entry::new(KEYRING_SERVICE_GMAIL, KEYRING_KEY_OAUTH_CLIENT_SECRET) {
        if let Ok(val) = entry.get_password() {
            let trimmed = val.trim().to_string();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    if let Ok(val) = std::env::var(ENV_GOOGLE_CLIENT_SECRET) {
        let trimmed = val.trim().to_string();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    option_env!("GNAMAIL_GOOGLE_CLIENT_SECRET")
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

pub fn build_token_exchange_params<'a>(
    client_id: &'a str,
    client_secret: Option<&'a str>,
    code: &'a str,
    redirect_uri: &'a str,
    code_verifier: &'a str,
) -> Vec<(&'a str, &'a str)> {
    let mut params = vec![
        ("client_id", client_id),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("grant_type", "authorization_code"),
        ("code_verifier", code_verifier),
    ];
    if let Some(secret) = client_secret.filter(|s| !s.is_empty()) {
        params.push(("client_secret", secret));
    }
    params
}

pub fn build_refresh_params<'a>(
    client_id: &'a str,
    client_secret: Option<&'a str>,
    refresh_token: &'a str,
) -> Vec<(&'a str, &'a str)> {
    let mut params = vec![
        ("client_id", client_id),
        ("refresh_token", refresh_token),
        ("grant_type", "refresh_token"),
    ];
    if let Some(secret) = client_secret.filter(|s| !s.is_empty()) {
        params.push(("client_secret", secret));
    }
    params
}

pub fn generate_pkce() -> Result<PkceChallenge, OAuthError> {
    let mut verifier_bytes = [0u8; 32];
    getrandom::getrandom(&mut verifier_bytes)
        .map_err(|e| OAuthError::Protocol(format!("CSPRNG failed: {}", e)))?;
    let verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(digest);
    Ok(PkceChallenge {
        verifier,
        challenge,
    })
}

pub fn generate_state() -> Result<String, OAuthError> {
    let mut state_bytes = [0u8; 16];
    getrandom::getrandom(&mut state_bytes)
        .map_err(|e| OAuthError::Protocol(format!("CSPRNG failed: {}", e)))?;
    Ok(URL_SAFE_NO_PAD.encode(state_bytes))
}

pub fn build_auth_url(
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    code_challenge: &str,
) -> Result<String, OAuthError> {
    let mut url = Url::parse(GOOGLE_AUTH_URL)
        .map_err(|e| OAuthError::Protocol(format!("Invalid auth URL: {}", e)))?;
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", GMAIL_SCOPES)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("state", state)
        .append_pair("code_challenge", code_challenge)
        .append_pair("code_challenge_method", "S256");
    Ok(url.into())
}

/// Bind an ephemeral loopback listener on 127.0.0.1:0 and return it with its redirect URI.
pub async fn bind_loopback_listener() -> Result<(TcpListener, String), OAuthError> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{}", port);
    Ok((listener, redirect_uri))
}

/// Accept a single HTTP callback on the loopback listener within `timeout` and extract the OAuth `code`.
pub async fn listen_for_auth_code_with_timeout(
    listener: TcpListener,
    expected_state: &str,
    timeout: std::time::Duration,
) -> Result<String, OAuthError> {
    let (mut socket, _) = tokio::time::timeout(timeout, listener.accept())
        .await
        .map_err(|_| {
            OAuthError::Protocol(format!(
                "OAuth callback timed out after {} seconds",
                timeout.as_secs()
            ))
        })??;
    let mut buf = [0u8; 4096];
    let n = socket.read(&mut buf).await?;
    let req = String::from_utf8_lossy(&buf[..n]);

    let first_line = req.lines().next().unwrap_or_default();
    let path = first_line.split_whitespace().nth(1).unwrap_or("/");
    let parsed = Url::parse(&format!("http://127.0.0.1{}", path))
        .map_err(|e| OAuthError::Protocol(format!("Invalid callback URL: {}", e)))?;

    let mut code: Option<String> = None;
    let mut state: Option<String> = None;
    let mut error: Option<String> = None;

    for (k, v) in parsed.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => state = Some(v.into_owned()),
            "error" => error = Some(v.into_owned()),
            _ => {}
        }
    }

    let body = if error.is_some() || state.as_deref() != Some(expected_state) || code.is_none() {
        "<html><body><h3>GnáMail OAuth2 failed</h3><p>You may close this window.</p></body></html>"
    } else {
        "<html><body><h3>GnáMail connected!</h3><p>You may close this window and return to GnáMail.</p></body></html>"
    };

    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = socket.write_all(response.as_bytes()).await;
    let _ = socket.flush().await;

    if let Some(err) = error {
        return Err(OAuthError::Protocol(format!("Google returned error: {}", err)));
    }
    if state.as_deref() != Some(expected_state) {
        return Err(OAuthError::Protocol("OAuth state mismatch".to_string()));
    }
    code.ok_or_else(|| OAuthError::Protocol("Missing authorization code".to_string()))
}

/// Accept a single HTTP callback on the loopback listener with the default 180s timeout.
pub async fn listen_for_auth_code(
    listener: TcpListener,
    expected_state: &str,
) -> Result<String, OAuthError> {
    listen_for_auth_code_with_timeout(
        listener,
        expected_state,
        std::time::Duration::from_secs(OAUTH_TIMEOUT_SECS),
    )
    .await
}

pub async fn exchange_code_for_tokens(
    client_id: &str,
    code: &str,
    redirect_uri: &str,
    code_verifier: &str,
) -> Result<GmailTokenSet, OAuthError> {
    let client_secret = load_client_secret();
    let form = build_token_exchange_params(
        client_id,
        client_secret.as_deref(),
        code,
        redirect_uri,
        code_verifier,
    );
    let client = reqwest::Client::new();
    let resp = client.post(GOOGLE_TOKEN_URL).form(&form).send().await?;

    if !resp.status().is_success() {
        let status = resp.status();
        return Err(OAuthError::Protocol(format!(
            "Token exchange failed with HTTP {}",
            status
        )));
    }

    let body: TokenEndpointResponse = resp.json().await?;
    let refresh_token = body
        .refresh_token
        .ok_or_else(|| OAuthError::Protocol("Missing refresh_token in response".to_string()))?;

    Ok(GmailTokenSet {
        access_token: body.access_token,
        refresh_token,
        expires_at_unix: now_unix_secs() + body.expires_in,
    })
}

pub async fn refresh_access_token(
    client_id: &str,
    refresh_token: &str,
) -> Result<GmailTokenSet, OAuthError> {
    let client_secret = load_client_secret();
    let form = build_refresh_params(client_id, client_secret.as_deref(), refresh_token);
    let client = reqwest::Client::new();
    let resp = client.post(GOOGLE_TOKEN_URL).form(&form).send().await?;

    if !resp.status().is_success() {
        let status = resp.status();
        return Err(OAuthError::Protocol(format!(
            "Token refresh failed with HTTP {}",
            status
        )));
    }

    let body: TokenEndpointResponse = resp.json().await?;
    Ok(GmailTokenSet {
        access_token: body.access_token,
        refresh_token: body.refresh_token.unwrap_or_else(|| refresh_token.to_string()),
        expires_at_unix: now_unix_secs() + body.expires_in,
    })
}

#[derive(Deserialize)]
struct UserInfoResponse {
    email: String,
}

/// Fetch the authenticated user's email address from Google's OpenID Connect userinfo endpoint.
pub async fn fetch_google_email(access_token: &str) -> Result<String, OAuthError> {
    let client = reqwest::Client::new();
    let resp = client
        .get(GOOGLE_USERINFO_URL)
        .bearer_auth(access_token)
        .send()
        .await?;

    if !resp.status().is_success() {
        return Err(OAuthError::Protocol(format!(
            "Userinfo fetch failed with HTTP {}",
            resp.status()
        )));
    }
    let body: UserInfoResponse = resp.json().await?;
    Ok(body.email)
}

pub fn has_gmail_credentials() -> bool {
    load_gmail_email().is_ok() && load_gmail_tokens().is_ok()
}

pub fn store_gmail_tokens(email: &str, tokens: &GmailTokenSet) -> Result<(), OAuthError> {
    let json = serde_json::to_string(tokens)?;
    Entry::new(KEYRING_SERVICE_GMAIL, KEYRING_KEY_EMAIL)?.set_password(email)?;
    Entry::new(KEYRING_SERVICE_GMAIL, KEYRING_KEY_TOKENS)?.set_password(&json)?;
    Ok(())
}

pub fn load_gmail_email() -> Result<String, OAuthError> {
    Ok(Entry::new(KEYRING_SERVICE_GMAIL, KEYRING_KEY_EMAIL)?.get_password()?)
}

pub fn load_gmail_tokens() -> Result<GmailTokenSet, OAuthError> {
    let json = Entry::new(KEYRING_SERVICE_GMAIL, KEYRING_KEY_TOKENS)?.get_password()?;
    Ok(serde_json::from_str(&json)?)
}

/// Checks token expiry and automatically refreshes + persists in GNOME Keyring if expired.
pub async fn ensure_valid_access_token() -> Result<(String, String), OAuthError> {
    let email = load_gmail_email()?;
    let tokens = load_gmail_tokens()?;
    if !tokens.is_expired(now_unix_secs(), TOKEN_EXPIRY_SKEW_SECS) {
        return Ok((email, tokens.access_token));
    }

    let client_id = load_client_id()?;
    let refreshed = refresh_access_token(&client_id, &tokens.refresh_token).await?;
    store_gmail_tokens(&email, &refreshed)?;
    Ok((email, refreshed.access_token))
}

/// Build the raw SASL XOAUTH2 authentication string for Gmail IMAP/SMTP.
pub fn build_xoauth2_payload(email: &str, access_token: &str) -> String {
    format!("user={}\x01auth=Bearer {}\x01\x01", email, access_token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_challenge_is_sha256_url_safe() {
        let pkce = generate_pkce().expect("generate pkce");
        assert!(!pkce.verifier.is_empty());
        assert!(!pkce.challenge.is_empty());
        assert!(!pkce.challenge.contains('='));
        assert_ne!(pkce.verifier, pkce.challenge);
    }

    #[test]
    fn token_expiry_respects_skew() {
        let tokens = GmailTokenSet {
            access_token: "a".into(),
            refresh_token: "r".into(),
            expires_at_unix: 1000,
        };
        assert!(!tokens.is_expired(900, 60));
        assert!(tokens.is_expired(940, 60));
        assert!(tokens.is_expired(1000, 60));
    }

    #[test]
    fn xoauth2_payload_matches_rfc_format() {
        let payload = build_xoauth2_payload("user@gmail.com", "tok123");
        assert_eq!(payload, "user=user@gmail.com\x01auth=Bearer tok123\x01\x01");
    }

    #[test]
    fn optional_client_secret_included_only_when_present() {
        let without = build_token_exchange_params("cid", None, "c", "http://127.0.0.1:1", "v");
        assert!(!without.iter().any(|(k, _)| *k == "client_secret"));

        let with = build_token_exchange_params("cid", Some("sec"), "c", "http://127.0.0.1:1", "v");
        assert!(with.iter().any(|(k, v)| *k == "client_secret" && *v == "sec"));

        let refresh_without = build_refresh_params("cid", None, "rt");
        assert!(!refresh_without.iter().any(|(k, _)| *k == "client_secret"));

        let refresh_with = build_refresh_params("cid", Some("sec"), "rt");
        assert!(refresh_with
            .iter()
            .any(|(k, v)| *k == "client_secret" && *v == "sec"));
    }

    #[tokio::test]
    async fn loopback_listener_times_out_cleanly() {
        let (listener, _uri) = bind_loopback_listener().await.expect("bind loopback");
        let res = listen_for_auth_code_with_timeout(
            listener,
            "expected-state",
            std::time::Duration::from_millis(40),
        )
        .await;
        assert!(res.is_err());
        let msg = res.unwrap_err().to_string();
        assert!(msg.contains("timed out"), "unexpected error: {}", msg);
    }
}
