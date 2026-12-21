use std::fmt;
use std::sync::Arc;

use async_imap::types::{Flag, NameAttribute};
use futures_util::TryStreamExt;
use keyring::Entry;
use mail_parser::{MessageParser, MimeHeaders};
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
    pub message_id: Option<String>,
    pub subject: String,
    pub from_addr: String,
    pub to_addr: String,
    pub date_utc: String,
    pub is_read: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentMeta {
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub content_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedMessageBody {
    pub message_id: Option<String>,
    pub to_addr: String,
    pub body_text: String,
    pub body_html: Option<String>,
    pub snippet: String,
    pub attachments: Vec<AttachmentMeta>,
}

pub type ImapSession = async_imap::Session<tokio_rustls::client::TlsStream<TcpStream>>;

pub fn has_purelymail_credentials() -> Result<bool, MailError> {
    let email_entry = Entry::new(KEYRING_SERVICE, KEYRING_USER_EMAIL)?;
    let pass_entry = Entry::new(KEYRING_SERVICE, KEYRING_USER_PASSWORD)?;
    Ok(email_entry.get_password().is_ok() && pass_entry.get_password().is_ok())
}

pub fn save_purelymail_credentials(email: &str, app_password: &str) -> Result<(), MailError> {
    let trimmed_email = email.trim();
    if trimmed_email.is_empty() || app_password.is_empty() {
        return Err(MailError::Imap(
            "Email and app password are required.".to_string(),
        ));
    }
    Entry::new(KEYRING_SERVICE, KEYRING_USER_EMAIL)?.set_password(trimmed_email)?;
    Entry::new(KEYRING_SERVICE, KEYRING_USER_PASSWORD)?.set_password(app_password)?;
    Ok(())
}

pub fn load_purelymail_credentials() -> Result<PurelymailCredentials, MailError> {
    let email = Entry::new(KEYRING_SERVICE, KEYRING_USER_EMAIL)?.get_password()?;
    let app_password = Entry::new(KEYRING_SERVICE, KEYRING_USER_PASSWORD)?.get_password()?;
    Ok(PurelymailCredentials {
        email,
        app_password,
    })
}

struct XOAuth2Authenticator(String);

impl async_imap::Authenticator for XOAuth2Authenticator {
    type Response = String;
    fn process(&mut self, _challenge: &[u8]) -> Self::Response {
        self.0.clone()
    }
}

async fn connect_tls(host: &str, port: u16) -> Result<tokio_rustls::client::TlsStream<TcpStream>, MailError> {
    let mut root_store = RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    let tls_config = ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| MailError::Imap(format!("TLS config error: {}", e)))?
    .with_root_certificates(root_store)
    .with_no_client_auth();
    let connector = TlsConnector::from(Arc::new(tls_config));

    let addr = format!("{}:{}", host, port);
    let tcp = TcpStream::connect(&addr)
        .await
        .map_err(|e| MailError::Imap(format!("TCP connect to {} failed: {}", addr, e)))?;

    let server_name = ServerName::try_from(host.to_string())
        .map_err(|e| MailError::Imap(format!("Invalid TLS server name: {}", e)))?;

    connector
        .connect(server_name, tcp)
        .await
        .map_err(|e| MailError::Imap(format!("TLS handshake failed: {}", e)))
}

pub async fn connect_and_login(
    creds: &PurelymailCredentials,
) -> Result<ImapSession, MailError> {
    let tls_stream = connect_tls(PURELYMAIL_IMAP_HOST, PURELYMAIL_IMAP_PORT).await?;
    let client = async_imap::Client::new(tls_stream);
    let session = client
        .login(&creds.email, &creds.app_password)
        .await
        .map_err(|(e, _)| MailError::Imap(format!("IMAP login failed: {}", e)))?;

    Ok(session)
}

pub async fn connect_xoauth2(
    host: &str,
    port: u16,
    xoauth2_payload: String,
) -> Result<ImapSession, MailError> {
    let tls_stream = connect_tls(host, port).await?;
    let client = async_imap::Client::new(tls_stream);
    let auth = XOAuth2Authenticator(xoauth2_payload);
    let session = client
        .authenticate("XOAUTH2", auth)
        .await
        .map_err(|(e, _)| MailError::Imap(format!("IMAP XOAUTH2 login failed: {}", e)))?;

    Ok(session)
}

fn infer_folder_role(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "inbox" => "inbox",
        "sent" | "sent items" | "sent messages" | "[gmail]/sent mail" => "sent",
        "drafts" | "[gmail]/drafts" => "drafts",
        "trash" | "deleted" | "deleted items" | "[gmail]/trash" => "trash",
        "junk" | "spam" | "[gmail]/spam" => "spam",
        "archive" | "all mail" | "[gmail]/all mail" => "archive",
        _ => "custom",
    }
    .to_string()
}

pub async fn fetch_folders_on_session(session: &mut ImapSession) -> Result<Vec<FolderInfo>, MailError> {
    let names: Vec<_> = session
        .list(None, Some("*"))
        .await
        .map_err(|e| MailError::Imap(format!("IMAP LIST failed: {}", e)))?
        .try_collect()
        .await
        .map_err(|e| MailError::Imap(format!("IMAP LIST stream failed: {}", e)))?;

    let folders = names
        .into_iter()
        .filter(|m| !m.attributes().iter().any(|a| matches!(a, NameAttribute::NoSelect)))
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

    Ok(folders)
}

pub async fn fetch_folders(creds: &PurelymailCredentials) -> Result<Vec<FolderInfo>, MailError> {
    let mut session = connect_and_login(creds).await?;
    let res = fetch_folders_on_session(&mut session).await;
    let _ = session.logout().await;
    res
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
    let res = fetch_envelopes_on_session(&mut session, folder, limit).await;
    let _ = session.logout().await;
    res
}

pub async fn fetch_envelopes_on_session(
    session: &mut ImapSession,
    folder: &str,
    limit: usize,
) -> Result<(Option<u32>, Vec<EnvelopeSummary>), MailError> {
    let mailbox = session
        .select(folder)
        .await
        .map_err(|e| MailError::Imap(format!("IMAP SELECT '{}' failed: {}", folder, e)))?;

    let uidvalidity = mailbox.uid_validity;
    let total = mailbox.exists;
    if total == 0 || limit == 0 {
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

            let (message_id, subject, from_addr, to_addr, date_utc) =
                if let Some(header_bytes) = fetch.header() {
                    if let Some(msg) = parser.parse(header_bytes) {
                        let mid = msg.message_id().map(|s| s.to_string());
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
                        let to = msg
                            .to()
                            .and_then(|addr| addr.first())
                            .map(|a| match (a.name(), a.address()) {
                                (Some(n), Some(e)) if !n.is_empty() => format!("{} <{}>", n, e),
                                (_, Some(e)) => e.to_string(),
                                (Some(n), None) => n.to_string(),
                                _ => String::new(),
                            })
                            .unwrap_or_default();
                        let date = msg.date().map(|d| d.to_rfc3339()).unwrap_or_default();
                        (mid, subj, from, to, date)
                    } else {
                        (
                            None,
                            "(Unparseable)".to_string(),
                            "(Unknown)".to_string(),
                            String::new(),
                            String::new(),
                        )
                    }
                } else {
                    (
                        None,
                        "(No Header)".to_string(),
                        "(Unknown)".to_string(),
                        String::new(),
                        String::new(),
                    )
                };

            Some(EnvelopeSummary {
                uid,
                message_id,
                subject,
                from_addr,
                to_addr,
                date_utc,
                is_read,
            })
        })
        .collect();

    // Newest first (highest UID first)
    envelopes.sort_by(|a, b| b.uid.cmp(&a.uid));

    Ok((uidvalidity, envelopes))
}

fn make_snippet(text: &str, max_chars: usize) -> String {
    let normalized: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = normalized.chars();
    let snippet: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{}…", snippet)
    } else {
        snippet
    }
}

pub fn parse_rfc5322_body(raw: &[u8]) -> Result<ParsedMessageBody, MailError> {
    let msg = MessageParser::default()
        .parse(raw)
        .ok_or_else(|| MailError::Imap("Failed to parse RFC 5322 message".to_string()))?;

    let message_id = msg.message_id().map(|s| s.to_string());
    let to_addr = msg
        .to()
        .and_then(|addr| addr.first())
        .map(|a| match (a.name(), a.address()) {
            (Some(n), Some(e)) if !n.is_empty() => format!("{} <{}>", n, e),
            (_, Some(e)) => e.to_string(),
            (Some(n), None) => n.to_string(),
            _ => String::new(),
        })
        .unwrap_or_default();

    let body_text = msg.body_text(0).map(|s| s.into_owned()).unwrap_or_default();
    let body_html = msg.body_html(0).map(|s| s.into_owned());
    let snippet = make_snippet(&body_text, 160);

    let attachments = msg
        .attachments()
        .map(|att| {
            let filename = att
                .attachment_name()
                .unwrap_or("attachment")
                .to_string();
            let mime_type = att
                .content_type()
                .map(|ct| match ct.subtype() {
                    Some(sub) => format!("{}/{}", ct.ctype(), sub),
                    None => ct.ctype().to_string(),
                })
                .unwrap_or_else(|| "application/octet-stream".to_string());
            let size_bytes = att.contents().len() as u64;
            let content_id = att.content_id().map(|s| s.to_string());
            AttachmentMeta {
                filename,
                mime_type,
                size_bytes,
                content_id,
            }
        })
        .collect();

    Ok(ParsedMessageBody {
        message_id,
        to_addr,
        body_text,
        body_html,
        snippet,
        attachments,
    })
}

pub async fn fetch_message_body_on_session(
    session: &mut ImapSession,
    folder: &str,
    uid: u32,
) -> Result<ParsedMessageBody, MailError> {
    session
        .select(folder)
        .await
        .map_err(|e| MailError::Imap(format!("IMAP SELECT '{}' failed: {}", folder, e)))?;

    let uid_str = uid.to_string();
    let fetches: Vec<_> = session
        .uid_fetch(&uid_str, "BODY.PEEK[]")
        .await
        .map_err(|e| MailError::Imap(format!("IMAP UID FETCH {} failed: {}", uid, e)))?
        .try_collect()
        .await
        .map_err(|e| MailError::Imap(format!("IMAP UID FETCH stream failed: {}", e)))?;

    let raw = fetches
        .into_iter()
        .find_map(|f| f.body().map(|b| b.to_vec()))
        .ok_or_else(|| MailError::Imap(format!("Message body not found for UID {}", uid)))?;

    parse_rfc5322_body(&raw)
}

pub async fn fetch_message_body(
    creds: &PurelymailCredentials,
    folder: &str,
    uid: u32,
) -> Result<ParsedMessageBody, MailError> {
    let mut session = connect_and_login(creds).await?;
    let res = fetch_message_body_on_session(&mut session, folder, uid).await;
    let _ = session.logout().await;
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multipart_alternative_and_attachment_metadata() {
        let raw = concat!(
            "From: Alice <alice@example.com>\r\n",
            "To: Bob <bob@example.com>\r\n",
            "Message-ID: <test-123@example.com>\r\n",
            "Subject: Multipart Test\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: multipart/mixed; boundary=\"MIX\"\r\n",
            "\r\n",
            "--MIX\r\n",
            "Content-Type: multipart/alternative; boundary=\"ALT\"\r\n",
            "\r\n",
            "--ALT\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "\r\n",
            "Hello   plain   world!\r\n",
            "--ALT\r\n",
            "Content-Type: text/html; charset=utf-8\r\n",
            "\r\n",
            "<p>Hello <b>HTML</b> world!</p>\r\n",
            "--ALT--\r\n",
            "--MIX\r\n",
            "Content-Type: text/plain; name=\"notes.txt\"\r\n",
            "Content-Disposition: attachment; filename=\"notes.txt\"\r\n",
            "\r\n",
            "attachment contents\r\n",
            "--MIX--\r\n"
        );

        let parsed = parse_rfc5322_body(raw.as_bytes()).expect("parse mime");
        assert_eq!(parsed.message_id.as_deref(), Some("test-123@example.com"));
        assert!(parsed.body_text.contains("Hello   plain   world!"));
        assert_eq!(parsed.snippet, "Hello plain world!");
        assert!(parsed.body_html.as_deref().unwrap().contains("<b>HTML</b>"));
        assert_eq!(parsed.attachments.len(), 1);
        assert_eq!(parsed.attachments[0].filename, "notes.txt");
        assert_eq!(parsed.attachments[0].mime_type, "text/plain");
        assert!(parsed.attachments[0].size_bytes > 0);
    }

    #[test]
    fn infers_gmail_folder_roles() {
        assert_eq!(infer_folder_role("INBOX"), "inbox");
        assert_eq!(infer_folder_role("[Gmail]/Sent Mail"), "sent");
        assert_eq!(infer_folder_role("[Gmail]/Drafts"), "drafts");
        assert_eq!(infer_folder_role("[Gmail]/Trash"), "trash");
        assert_eq!(infer_folder_role("[Gmail]/Spam"), "spam");
        assert_eq!(infer_folder_role("[Gmail]/All Mail"), "archive");
        assert_eq!(infer_folder_role("Projects"), "custom");
    }
}
