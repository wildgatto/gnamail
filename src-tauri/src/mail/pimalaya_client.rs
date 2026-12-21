use keyring::Entry;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const KEYRING_SERVICE: &str = "gnamail.purelymail";
pub const KEYRING_USER_EMAIL: &str = "email";
pub const KEYRING_USER_PASSWORD: &str = "app_password";
pub const PURELYMAIL_IMAP_HOST: &str = "mail.purelymail.com";
pub const PURELYMAIL_IMAP_PORT: u16 = 993;

#[derive(Debug, Error)]
pub enum MailError {
    #[error("Keyring error: {0}")]
    Keyring(#[from] keyring::Error),
    #[error("IMAP error: {0}")]
    Imap(String),
}

#[derive(Debug, Clone)]
pub struct PurelymailCredentials {
    pub email: String,
    pub app_password: String,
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

/// Day 1 IMAP harness stub — ready to be wired to `email-lib` (Pimalaya) against
/// `mail.purelymail.com:993` once Purelymail app credentials are stored in GNOME Keyring.
pub async fn fetch_folders(_creds: &PurelymailCredentials) -> Result<Vec<FolderInfo>, MailError> {
    Err(MailError::Imap(format!(
        "IMAP transport not yet wired for {}:{} (credentials loaded from keyring)",
        PURELYMAIL_IMAP_HOST, PURELYMAIL_IMAP_PORT
    )))
}

pub async fn fetch_envelopes(
    _creds: &PurelymailCredentials,
    folder: &str,
    limit: usize,
) -> Result<Vec<EnvelopeSummary>, MailError> {
    Err(MailError::Imap(format!(
        "IMAP envelope fetch not yet wired for {}:{} (folder={}, limit={})",
        PURELYMAIL_IMAP_HOST, PURELYMAIL_IMAP_PORT, folder, limit
    )))
}
