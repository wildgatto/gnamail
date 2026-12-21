use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::{Credentials, Mechanism};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use serde::{Deserialize, Serialize};

use crate::db::queries::AccountRecord;

pub const GMAIL_SMTP_HOST: &str = "smtp.gmail.com";
pub const GMAIL_SMTP_PORT: u16 = 465;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutgoingAttachment {
    pub filename: String,
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftMessage {
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub body_text: String,
    pub body_html: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Option<String>,
    pub attachments: Vec<OutgoingAttachment>,
}

pub enum SmtpAuth {
    Password { username: String, password: String },
    Xoauth2 { email: String, access_token: String },
}

/// Derive the default SMTP host and port from provider and IMAP host.
pub fn derive_default_smtp(provider: &str, imap_host: &str) -> (String, u16) {
    if provider == "gmail" {
        return (GMAIL_SMTP_HOST.to_string(), GMAIL_SMTP_PORT);
    }
    let trimmed = imap_host.trim();
    if let Some(rest) = trimmed.strip_prefix("imap.") {
        (format!("smtp.{}", rest), 465)
    } else if let Some(rest) = trimmed.strip_prefix("IMAP.") {
        (format!("smtp.{}", rest), 465)
    } else {
        (trimmed.to_string(), 465)
    }
}

fn parse_mailbox(raw: &str) -> Result<Mailbox, String> {
    let trimmed = raw.trim();
    trimmed
        .parse::<Mailbox>()
        .map_err(|e| format!("Invalid email address '{}': {}", trimmed, e))
}

/// Build an RFC 5322 `lettre::Message` from a draft.
pub fn build_message(
    from_email: &str,
    from_name: &str,
    draft: &DraftMessage,
) -> Result<Message, String> {
    let from_mb: Mailbox = if from_name.trim().is_empty() {
        parse_mailbox(from_email)?
    } else {
        Mailbox::new(
            Some(from_name.trim().to_string()),
            from_email
                .trim()
                .parse()
                .map_err(|e| format!("Invalid sender email '{}': {}", from_email, e))?,
        )
    };

    let mut builder = Message::builder()
        .from(from_mb)
        .subject(draft.subject.clone());

    let mut has_recipient = false;
    for addr in &draft.to {
        let trimmed = addr.trim();
        if !trimmed.is_empty() {
            builder = builder.to(parse_mailbox(trimmed)?);
            has_recipient = true;
        }
    }
    for addr in &draft.cc {
        let trimmed = addr.trim();
        if !trimmed.is_empty() {
            builder = builder.cc(parse_mailbox(trimmed)?);
            has_recipient = true;
        }
    }
    for addr in &draft.bcc {
        let trimmed = addr.trim();
        if !trimmed.is_empty() {
            builder = builder.bcc(parse_mailbox(trimmed)?);
            has_recipient = true;
        }
    }

    if !has_recipient {
        return Err("At least one recipient (To, CC, or BCC) is required.".to_string());
    }

    if let Some(ref reply_id) = draft.in_reply_to {
        let trimmed = reply_id.trim();
        if !trimmed.is_empty() {
            builder = builder.in_reply_to(trimmed.to_string());
        }
    }
    if let Some(ref refs) = draft.references {
        let trimmed = refs.trim();
        if !trimmed.is_empty() {
            builder = builder.references(trimmed.to_string());
        }
    }

    let sanitized_html = draft
        .body_html
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|raw| crate::mail::sanitizer::sanitize_email_html(raw, true).html);

    let message = match (sanitized_html, draft.attachments.is_empty()) {
        (None, true) => builder
            .header(ContentType::TEXT_PLAIN)
            .body(draft.body_text.clone())
            .map_err(|e| format!("Failed to build message: {}", e))?,
        (None, false) => {
            let mut multipart = MultiPart::mixed().singlepart(
                SinglePart::builder()
                    .header(ContentType::TEXT_PLAIN)
                    .body(draft.body_text.clone()),
            );
            for att in &draft.attachments {
                let ct = ContentType::parse(&att.mime_type)
                    .unwrap_or_else(|_| ContentType::parse("application/octet-stream").unwrap());
                let part = Attachment::new(att.filename.clone()).body(att.bytes.clone(), ct);
                multipart = multipart.singlepart(part);
            }
            builder
                .multipart(multipart)
                .map_err(|e| format!("Failed to build multipart message: {}", e))?
        }
        (Some(html), true) => {
            let alt = MultiPart::alternative()
                .singlepart(
                    SinglePart::builder()
                        .header(ContentType::TEXT_PLAIN)
                        .body(draft.body_text.clone()),
                )
                .singlepart(
                    SinglePart::builder()
                        .header(ContentType::TEXT_HTML)
                        .body(html),
                );
            builder
                .multipart(alt)
                .map_err(|e| format!("Failed to build multipart alternative message: {}", e))?
        }
        (Some(html), false) => {
            let alt = MultiPart::alternative()
                .singlepart(
                    SinglePart::builder()
                        .header(ContentType::TEXT_PLAIN)
                        .body(draft.body_text.clone()),
                )
                .singlepart(
                    SinglePart::builder()
                        .header(ContentType::TEXT_HTML)
                        .body(html),
                );
            let mut multipart = MultiPart::mixed().multipart(alt);
            for att in &draft.attachments {
                let ct = ContentType::parse(&att.mime_type)
                    .unwrap_or_else(|_| ContentType::parse("application/octet-stream").unwrap());
                let part = Attachment::new(att.filename.clone()).body(att.bytes.clone(), ct);
                multipart = multipart.singlepart(part);
            }
            builder
                .multipart(multipart)
                .map_err(|e| format!("Failed to build multipart mixed+alternative message: {}", e))?
        }
    };

    Ok(message)
}

/// Send an email via SMTP using implicit TLS (465) or STARTTLS (587 / other).
/// Returns the formatted RFC 5322 message bytes so callers can `IMAP APPEND` to `Sent`.
pub async fn send_email(
    account: &AccountRecord,
    auth: SmtpAuth,
    draft: &DraftMessage,
) -> Result<Vec<u8>, String> {
    let message = build_message(&account.email, &account.display_name, draft)?;
    let formatted_bytes = message.formatted();

    let (smtp_host, smtp_port) = if account.smtp_host.trim().is_empty() {
        derive_default_smtp(&account.provider, &account.imap_host)
    } else {
        (account.smtp_host.clone(), account.smtp_port)
    };

    let (credentials, mechanisms) = match auth {
        SmtpAuth::Password { username, password } => (
            Credentials::new(username, password),
            vec![Mechanism::Plain, Mechanism::Login],
        ),
        SmtpAuth::Xoauth2 {
            email,
            access_token,
        } => (
            Credentials::new(email, access_token),
            vec![Mechanism::Xoauth2],
        ),
    };

    let builder = if smtp_port == 465 {
        AsyncSmtpTransport::<Tokio1Executor>::relay(&smtp_host)
            .map_err(|e| format!("SMTP relay error for {}:{}: {}", smtp_host, smtp_port, e))?
    } else {
        AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&smtp_host)
            .map_err(|e| format!("SMTP STARTTLS error for {}:{}: {}", smtp_host, smtp_port, e))?
    };

    let mailer = builder
        .port(smtp_port)
        .credentials(credentials)
        .authentication(mechanisms)
        .build();

    mailer
        .send(message)
        .await
        .map_err(|e| format!("SMTP send failed: {}", e))?;

    Ok(formatted_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_default_smtp_hosts() {
        assert_eq!(
            derive_default_smtp("gmail", "imap.gmail.com"),
            ("smtp.gmail.com".to_string(), 465)
        );
        assert_eq!(
            derive_default_smtp("imap", "imap.purelymail.com"),
            ("smtp.purelymail.com".to_string(), 465)
        );
        assert_eq!(
            derive_default_smtp("imap", "mail.example.com"),
            ("mail.example.com".to_string(), 465)
        );
    }

    #[test]
    fn builds_message_with_recipients_reply_header_and_attachment() {
        let draft = DraftMessage {
            to: vec!["alice@example.com".to_string()],
            cc: vec!["bob@example.com".to_string()],
            bcc: vec!["secret@example.com".to_string()],
            subject: "Re: Hello".to_string(),
            body_text: "Testing body".to_string(),
            body_html: None,
            in_reply_to: Some("<orig-1@example.com>".to_string()),
            references: Some("<orig-1@example.com>".to_string()),
            attachments: vec![OutgoingAttachment {
                filename: "hello.txt".to_string(),
                mime_type: "text/plain".to_string(),
                bytes: b"file contents".to_vec(),
            }],
        };

        let msg = build_message("me@example.com", "Greg", &draft).expect("build message");
        let raw = String::from_utf8(msg.formatted()).expect("utf8");
        assert!(raw.contains("To: alice@example.com"));
        assert!(raw.contains("Cc: bob@example.com"));
        assert!(raw.contains("Subject: Re: Hello"));
        assert!(raw.contains("In-Reply-To: <orig-1@example.com>"));
        assert!(raw.contains("filename=\"hello.txt\""));
        assert!(raw.contains("Testing body"));
    }

    #[test]
    fn builds_multipart_alternative_html_message_and_sanitizes() {
        let draft = DraftMessage {
            to: vec!["alice@example.com".to_string()],
            cc: vec![],
            bcc: vec![],
            subject: "HTML Test".to_string(),
            body_text: "Hello bold".to_string(),
            body_html: Some("<p>Hello <b>bold</b><script>alert(1)</script></p>".to_string()),
            in_reply_to: None,
            references: None,
            attachments: vec![],
        };
        let msg = build_message("me@example.com", "Greg", &draft).expect("build html message");
        let raw = String::from_utf8(msg.formatted()).expect("utf8");
        assert!(raw.contains("multipart/alternative"));
        assert!(raw.contains("Hello bold"));
        assert!(raw.contains("<b>bold</b>"));
        assert!(!raw.contains("<script>"));
    }

    #[test]
    fn rejects_message_without_recipients() {
        let draft = DraftMessage {
            to: vec![],
            cc: vec![],
            bcc: vec![],
            subject: "No recipient".to_string(),
            body_text: "Hi".to_string(),
            body_html: None,
            in_reply_to: None,
            references: None,
            attachments: vec![],
        };
        assert!(build_message("me@example.com", "", &draft).is_err());
    }
}
