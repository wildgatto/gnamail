use std::fmt;
use std::sync::Arc;

use async_imap::types::Flag;
use futures_util::TryStreamExt;
use keyring::Entry;
use mail_parser::MessageParser;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, RootCertStore};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

pub const KEYRING_SERVICE: &str = "gnamail.purelymail";
pub const KEYRING_USER_EMAIL: &str = "email";
pub const KEYRING_USER_PASSWORD: &str = "app_password";
pub const PURELYMAIL_IMAP_HOST: &str = "imap.purelymail.com";
pub const PURELYMAIL_IMAP_PORT: u16 = 993;

#[derive(Debug, Error)]
pub enum MailError {
    #[error("Keyring error: {0}")]
    Keyring(#[from] keyring::Error),
    #[error("IMAP error: {0}")]
    Imap(String),
}

#[derive(Clone)]
pub struct PurelymailCredentials {
    pub email: String,
    pub app_password: String,
}

impl fmt::Debug for PurelymailCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PurelymailCredentials")
            .field("email", &self.email)
            .field("app_password", &"<redacted>")
            .finish()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderInfo {
    pub name: String,
    pub role: String,
    pub unread_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvelopeSummary {
    pub uid: u32,
    pub subject: String,
    pub from_addr: String,
    pub date_utc: String,
    pub is_read: bool,
}

pub fn has_purelymail_credentials() -> Result<bool, MailError> {
    let email_entry = Entry::new(KEYRING_SERVICE, KEYRING_USER_EMAIL)?;
    let pass_entry = Entry::new(KEYRING_SERVICE, KEYRING_USER_PASSWORD)?;
    Ok(email_entry.get_password().is_ok() && pass_entry.get_password().is_ok())
}

pub fn load_purelymail_credentials() -> Result<PurelymailCredentials, MailError> {
    let email = Entry::new(KEYRING_SERVICE, KEYRING_USER_EMAIL)?.get_password()?;
    let app_password = Entry::new(KEYRING_SERVICE, KEYRING_USER_PASSWORD)?.get_password()?;
    Ok(PurelymailCredentials {
        email,
        app_password,
    })
}

async fn connect_and_login(
    creds: &PurelymailCredentials,
) -> Result<async_imap::Session<tokio_rustls::client::TlsStream<TcpStream>>, MailError> {
    let mut root_store = RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    let tls_config = ClientConfig::builder()
        .with_root_certificates(root_store)
        .with_no_client_auth();
    let connector = TlsConnector::from(Arc::new(tls_config));

    let addr = format!("{}:{}", PURELYMAIL_IMAP_HOST, PURELYMAIL_IMAP_PORT);
    let tcp = TcpStream::connect(&addr)
        .await
        .map_err(|e| MailError::Imap(format!("TCP connect to {} failed: {}", addr, e)))?;

    let server_name = ServerName::try_from(PURELYMAIL_IMAP_HOST)
        .map_err(|e| MailError::Imap(format!("Invalid TLS server name: {}", e)))?;

    let tls_stream = connector
        .connect(server_name, tcp)
        .await
        .map_err(|e| MailError::Imap(format!("TLS handshake failed: {}", e)))?;

    let client = async_imap::Client::new(tls_stream);
    let session = client
        .login(&creds.email, &creds.app_password)
        .await
        .map_err(|(e, _)| MailError::Imap(format!("IMAP login failed: {}", e)))?;

    Ok(session)
}

fn infer_folder_role(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "inbox" => "inbox",
        "sent" | "sent items" | "sent messages" => "sent",
        "drafts" => "drafts",
        "trash" | "deleted" | "deleted items" => "trash",
        "junk" | "spam" => "spam",
        "archive" | "all mail" => "archive",
        _ => "custom",
    }
    .to_string()
}

pub async fn fetch_folders(creds: &PurelymailCredentials) -> Result<Vec<FolderInfo>, MailError> {
    let mut session = connect_and_login(creds).await?;

    let names: Vec<_> = session
        .list(None, Some("*"))
        .await
        .map_err(|e| MailError::Imap(format!("IMAP LIST failed: {}", e)))?
        .try_collect()
        .await
        .map_err(|e| MailError::Imap(format!("IMAP LIST stream failed: {}", e)))?;

    let folders = names
        .into_iter()
        .map(|m| {
            let name = m.name().to_string();
            let role = infer_folder_role(&name);
            FolderInfo {
                name,
                role,
                unread_count: 0,
            }
        })
        .collect();

    let _ = session.logout().await;
    Ok(folders)
}

pub async fn fetch_envelopes(
    creds: &PurelymailCredentials,
    folder: &str,
    limit: usize,
) -> Result<Vec<EnvelopeSummary>, MailError> {
    let (_uidvalidity, envelopes) = fetch_envelopes_with_uidvalidity(creds, folder, limit).await?;
    Ok(envelopes)
}

pub async fn fetch_envelopes_with_uidvalidity(
    creds: &PurelymailCredentials,
    folder: &str,
    limit: usize,
) -> Result<(Option<u32>, Vec<EnvelopeSummary>), MailError> {
    let mut session = connect_and_login(creds).await?;

    let mailbox = session
        .select(folder)
        .await
        .map_err(|e| MailError::Imap(format!("IMAP SELECT '{}' failed: {}", folder, e)))?;

    let uidvalidity = mailbox.uid_validity;
    let total = mailbox.exists;
    if total == 0 || limit == 0 {
        let _ = session.logout().await;
        return Ok((uidvalidity, Vec::new()));
    }

    let limit_u32 = u32::try_from(limit).unwrap_or(u32::MAX);
    let start = total.saturating_sub(limit_u32 - 1).max(1);
    let range = format!("{}:{}", start, total);

    let fetches: Vec<_> = session
        .fetch(&range, "(UID FLAGS RFC822.HEADER)")
        .await
        .map_err(|e| MailError::Imap(format!("IMAP FETCH failed: {}", e)))?
        .try_collect()
        .await
        .map_err(|e| MailError::Imap(format!("IMAP FETCH stream failed: {}", e)))?;

    let parser = MessageParser::default();
    let mut envelopes: Vec<EnvelopeSummary> = fetches
        .into_iter()
        .filter_map(|fetch| {
            let uid = fetch.uid?;
            let is_read = fetch.flags().any(|f| matches!(f, Flag::Seen));

            let (subject, from_addr, date_utc) = if let Some(header_bytes) = fetch.header() {
                if let Some(msg) = parser.parse(header_bytes) {
                    let subj = msg.subject().unwrap_or("(No Subject)").to_string();
                    let from = msg
                        .from()
                        .and_then(|addr| addr.first())
                        .map(|a| match (a.name(), a.address()) {
                            (Some(n), Some(e)) if !n.is_empty() => format!("{} <{}>", n, e),
                            (_, Some(e)) => e.to_string(),
                            (Some(n), None) => n.to_string(),
                            _ => "(Unknown)".to_string(),
                        })
                        .unwrap_or_else(|| "(Unknown)".to_string());
                    let date = msg
                        .date()
                        .map(|d| d.to_rfc3339())
                        .unwrap_or_default();
                    (subj, from, date)
                } else {
                    ("(Unparseable)".to_string(), "(Unknown)".to_string(), String::new())
                }
            } else {
                ("(No Header)".to_string(), "(Unknown)".to_string(), String::new())
            };

            Some(EnvelopeSummary {
                uid,
                subject,
                from_addr,
                date_utc,
                is_read,
            })
        })
        .collect();

    // Newest first (highest UID first)
    envelopes.sort_by(|a, b| b.uid.cmp(&a.uid));

    let _ = session.logout().await;
    Ok((uidvalidity, envelopes))
}
