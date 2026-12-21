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

pub const IMAP_KEYRING_SERVICE: &str = "gnamail.imap";

#[derive(Debug, Error)]
pub enum MailError {
    #[error("Keyring error: {0}")]
    Keyring(#[from] keyring::Error),
    #[error("IMAP error: {0}")]
    Imap(String),
}

#[derive(Clone)]
pub struct ImapCredentials {
    pub email: String,
    pub password: String,
    pub host: String,
    pub port: u16,
}

impl fmt::Debug for ImapCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImapCredentials")
            .field("email", &self.email)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("password", &"<redacted>")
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
    pub thread_id: Option<String>,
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

fn normalize_email_key(email: &str) -> String {
    email.trim().to_ascii_lowercase()
}

pub fn save_imap_password(email: &str, password: &str) -> Result<(), MailError> {
    let key = normalize_email_key(email);
    if key.is_empty() || password.is_empty() {
        return Err(MailError::Imap("Email and password are required.".to_string()));
    }
    Entry::new(IMAP_KEYRING_SERVICE, &key)?.set_password(password)?;
    Ok(())
}

pub fn load_imap_password(email: &str) -> Result<String, MailError> {
    let key = normalize_email_key(email);
    Ok(Entry::new(IMAP_KEYRING_SERVICE, &key)?.get_password()?)
}

pub fn delete_imap_password(email: &str) -> Result<(), MailError> {
    let key = normalize_email_key(email);
    match Entry::new(IMAP_KEYRING_SERVICE, &key)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(MailError::Keyring(e)),
    }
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

pub async fn connect_and_login(creds: &ImapCredentials) -> Result<ImapSession, MailError> {
    let tls_stream = connect_tls(&creds.host, creds.port).await?;
    let client = async_imap::Client::new(tls_stream);
    let session = client
        .login(&creds.email, &creds.password)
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

pub async fn fetch_folders(creds: &ImapCredentials) -> Result<Vec<FolderInfo>, MailError> {
    let mut session = connect_and_login(creds).await?;
    let res = fetch_folders_on_session(&mut session).await;
    let _ = session.logout().await;
    res
}

pub async fn fetch_envelopes(
    creds: &ImapCredentials,
    folder: &str,
    limit: usize,
) -> Result<Vec<EnvelopeSummary>, MailError> {
    let (_uidvalidity, envelopes) = fetch_envelopes_with_uidvalidity(creds, folder, limit).await?;
    Ok(envelopes)
}

pub async fn fetch_envelopes_with_uidvalidity(
    creds: &ImapCredentials,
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
    fetch_envelopes_page_on_session(session, folder, limit, 0).await
}

pub async fn fetch_envelopes_page_on_session(
    session: &mut ImapSession,
    folder: &str,
    limit: usize,
    offset: usize,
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

    let offset_u32 = u32::try_from(offset).unwrap_or(u32::MAX);
    if offset_u32 >= total {
        return Ok((uidvalidity, Vec::new()));
    }
    let end = total.saturating_sub(offset_u32);
    let limit_u32 = u32::try_from(limit).unwrap_or(u32::MAX);
    let start = end.saturating_sub(limit_u32 - 1).max(1);
    let range = format!("{}:{}", start, end);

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

            let (message_id, thread_id, subject, from_addr, to_addr, date_utc) =
                if let Some(header_bytes) = fetch.header() {
                    if let Some(msg) = parser.parse(header_bytes) {
                        let mid = msg.message_id().map(|s| s.to_string());
                        let subj = msg.subject().unwrap_or("(No Subject)").to_string();
                        let refs_str = msg
                            .references()
                            .as_text_list()
                            .map(|l| l.join(" "))
                            .or_else(|| msg.references().as_text().map(|s| s.to_string()));
                        let reply_str = msg
                            .in_reply_to()
                            .as_text_list()
                            .map(|l| l.join(" "))
                            .or_else(|| msg.in_reply_to().as_text().map(|s| s.to_string()));
                        let tid = Some(crate::mail::threading::compute_thread_id(
                            refs_str.as_deref(),
                            reply_str.as_deref(),
                            &subj,
                            mid.as_deref(),
                        ));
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
                        (mid, tid, subj, from, to, date)
                    } else {
                        (
                            None,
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
                thread_id,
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

pub fn sanitize_attachment_filename(name: &str) -> String {
    let base = name
        .replace('\0', "")
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    let cleaned = base.trim_start_matches('.').trim();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "attachment".to_string()
    } else {
        cleaned.to_string()
    }
}

pub fn resolve_cid_images(html: &str, inline_images: &[(String, String, Vec<u8>)]) -> String {
    use base64::Engine;
    let mut out = html.to_string();
    for (raw_cid, mime_type, bytes) in inline_images {
        let cid = raw_cid.trim().trim_matches(|c| c == '<' || c == '>');
        if cid.is_empty() {
            continue;
        }
        let lower_mime = mime_type.trim().to_ascii_lowercase();
        if !lower_mime.starts_with("image/") {
            continue;
        }
        let data_uri = format!(
            "data:{};base64,{}",
            lower_mime,
            base64::engine::general_purpose::STANDARD.encode(bytes)
        );
        let needle_lower = format!("cid:{}", cid);
        out = out.replace(&needle_lower, &data_uri);
        let needle_upper = format!("CID:{}", cid);
        out = out.replace(&needle_upper, &data_uri);
    }
    out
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
    let mut body_html = msg.body_html(0).map(|s| s.into_owned());
    let snippet = make_snippet(&body_text, 160);

    let mut inline_images: Vec<(String, String, Vec<u8>)> = Vec::new();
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
            let contents = att.contents();
            let size_bytes = contents.len() as u64;
            let content_id = att.content_id().map(|s| s.to_string());
            if let Some(cid) = &content_id {
                if mime_type.to_ascii_lowercase().starts_with("image/") {
                    inline_images.push((cid.clone(), mime_type.clone(), contents.to_vec()));
                }
            }
            AttachmentMeta {
                filename,
                mime_type,
                size_bytes,
                content_id,
            }
        })
        .collect();

    if let Some(html) = body_html.take() {
        body_html = Some(if inline_images.is_empty() {
            html
        } else {
            resolve_cid_images(&html, &inline_images)
        });
    }

    Ok(ParsedMessageBody {
        message_id,
        to_addr,
        body_text,
        body_html,
        snippet,
        attachments,
    })
}

pub async fn fetch_raw_message_on_session(
    session: &mut ImapSession,
    folder: &str,
    uid: u32,
) -> Result<Vec<u8>, MailError> {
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

    fetches
        .into_iter()
        .find_map(|f| f.body().map(|b| b.to_vec()))
        .ok_or_else(|| MailError::Imap(format!("Message body not found for UID {}", uid)))
}

pub async fn fetch_message_body_on_session(
    session: &mut ImapSession,
    folder: &str,
    uid: u32,
) -> Result<ParsedMessageBody, MailError> {
    let raw = fetch_raw_message_on_session(session, folder, uid).await?;
    parse_rfc5322_body(&raw)
}

pub async fn fetch_message_body(
    creds: &ImapCredentials,
    folder: &str,
    uid: u32,
) -> Result<ParsedMessageBody, MailError> {
    let mut session = connect_and_login(creds).await?;
    let res = fetch_message_body_on_session(&mut session, folder, uid).await;
    let _ = session.logout().await;
    res
}

pub async fn create_folder_on_session(
    session: &mut ImapSession,
    name: &str,
) -> Result<(), MailError> {
    session
        .create(name)
        .await
        .map_err(|e| MailError::Imap(format!("IMAP CREATE '{}' failed: {}", name, e)))
}

pub async fn rename_folder_on_session(
    session: &mut ImapSession,
    old_name: &str,
    new_name: &str,
) -> Result<(), MailError> {
    session
        .rename(old_name, new_name)
        .await
        .map_err(|e| MailError::Imap(format!("IMAP RENAME '{}' -> '{}' failed: {}", old_name, new_name, e)))
}

pub async fn delete_folder_on_session(
    session: &mut ImapSession,
    name: &str,
) -> Result<(), MailError> {
    session
        .delete(name)
        .await
        .map_err(|e| MailError::Imap(format!("IMAP DELETE '{}' failed: {}", name, e)))
}

pub async fn set_flags_on_session(
    session: &mut ImapSession,
    folder: &str,
    uid: u32,
    flag: &str,
    add: bool,
) -> Result<(), MailError> {
    session
        .select(folder)
        .await
        .map_err(|e| MailError::Imap(format!("IMAP SELECT '{}' failed: {}", folder, e)))?;

    let op = if add { "+FLAGS.SILENT" } else { "-FLAGS.SILENT" };
    let query = format!("{} ({})", op, flag);
    let uid_str = uid.to_string();
    let _: Vec<_> = session
        .uid_store(&uid_str, &query)
        .await
        .map_err(|e| MailError::Imap(format!("IMAP UID STORE {} failed: {}", uid, e)))?
        .try_collect()
        .await
        .map_err(|e| MailError::Imap(format!("IMAP UID STORE stream failed: {}", e)))?;

    Ok(())
}

pub async fn move_or_delete_on_session(
    session: &mut ImapSession,
    source_folder: &str,
    uid: u32,
    target_folder: Option<&str>,
) -> Result<(), MailError> {
    session
        .select(source_folder)
        .await
        .map_err(|e| MailError::Imap(format!("IMAP SELECT '{}' failed: {}", source_folder, e)))?;

    let uid_str = uid.to_string();
    if let Some(target) = target_folder {
        session
            .uid_copy(&uid_str, target)
            .await
            .map_err(|e| MailError::Imap(format!("IMAP UID COPY {} to '{}' failed: {}", uid, target, e)))?;
    }

    let _: Vec<_> = session
        .uid_store(&uid_str, "+FLAGS.SILENT (\\Deleted)")
        .await
        .map_err(|e| MailError::Imap(format!("IMAP UID STORE \\Deleted {} failed: {}", uid, e)))?
        .try_collect()
        .await
        .map_err(|e| MailError::Imap(format!("IMAP UID STORE stream failed: {}", e)))?;

    let _: Vec<_> = session
        .expunge()
        .await
        .map_err(|e| MailError::Imap(format!("IMAP EXPUNGE failed: {}", e)))?
        .try_collect()
        .await
        .map_err(|e| MailError::Imap(format!("IMAP EXPUNGE stream failed: {}", e)))?;

    Ok(())
}

pub async fn empty_folder_on_session(
    session: &mut ImapSession,
    folder: &str,
) -> Result<(), MailError> {
    let mailbox = session
        .select(folder)
        .await
        .map_err(|e| MailError::Imap(format!("IMAP SELECT '{}' failed: {}", folder, e)))?;

    if mailbox.exists == 0 {
        return Ok(());
    }

    let _: Vec<_> = session
        .store("1:*", "+FLAGS.SILENT (\\Deleted)")
        .await
        .map_err(|e| MailError::Imap(format!("IMAP STORE \\Deleted failed: {}", e)))?
        .try_collect()
        .await
        .map_err(|e| MailError::Imap(format!("IMAP STORE stream failed: {}", e)))?;

    let _: Vec<_> = session
        .expunge()
        .await
        .map_err(|e| MailError::Imap(format!("IMAP EXPUNGE failed: {}", e)))?
        .try_collect()
        .await
        .map_err(|e| MailError::Imap(format!("IMAP EXPUNGE stream failed: {}", e)))?;

    Ok(())
}

pub async fn append_message_on_session(
    session: &mut ImapSession,
    folder: &str,
    raw_bytes: &[u8],
) -> Result<(), MailError> {
    session
        .append(folder, Some("(\\Seen)"), None, raw_bytes)
        .await
        .map_err(|e| MailError::Imap(format!("IMAP APPEND to '{}' failed: {}", folder, e)))?;
    Ok(())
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

    #[test]
    fn sanitizes_attachment_filenames_against_traversal() {
        assert_eq!(sanitize_attachment_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_attachment_filename("..\\..\\evil.exe"), "evil.exe");
        assert_eq!(sanitize_attachment_filename(".."), "attachment");
        assert_eq!(sanitize_attachment_filename("/"), "attachment");
        assert_eq!(sanitize_attachment_filename("report 2026.pdf"), "report 2026.pdf");
    }

    #[test]
    fn resolves_inline_cid_images_to_data_uris() {
        let html = r#"<p>Logo: <img src="cid:logo1@example.com" alt="logo"></p>"#;
        let inline = vec![(
            "<logo1@example.com>".to_string(),
            "image/png".to_string(),
            vec![137, 80, 78, 71],
        )];
        let resolved = resolve_cid_images(html, &inline);
        assert!(resolved.contains("data:image/png;base64,iVBORw=="));
        assert!(!resolved.contains("cid:logo1@example.com"));
    }
}
