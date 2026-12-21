use std::process::{Command, Stdio};
use std::io::Write;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PgpStatus {
    pub available: bool,
    pub version: Option<String>,
}

/// Detect whether the system `gpg` CLI is available.
pub fn detect_gpg() -> PgpStatus {
    match Command::new("gpg").arg("--version").output() {
        Ok(out) if out.status.success() => {
            let first_line = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .map(|s| s.trim().to_string());
            PgpStatus {
                available: true,
                version: first_line,
            }
        }
        _ => PgpStatus {
            available: false,
            version: None,
        },
    }
}

/// Check whether a message body looks like a PGP-signed or PGP-encrypted block.
pub fn contains_pgp_armor(body: &str) -> (&'static str, bool) {
    if body.contains("-----BEGIN PGP MESSAGE-----") {
        ("encrypted", true)
    } else if body.contains("-----BEGIN PGP SIGNED MESSAGE-----") {
        ("signed", true)
    } else {
        ("none", false)
    }
}

/// Decrypt an ASCII-armored PGP message via system `gpg`.
pub fn decrypt_pgp_message(armored: &str) -> Result<String, String> {
    if !detect_gpg().available {
        return Err("gpg CLI is not installed on this system.".into());
    }
    let mut child = Command::new("gpg")
        .args(["--batch", "--quiet", "--decrypt"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn gpg: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(armored.as_bytes())
            .map_err(|e| format!("Failed to write to gpg stdin: {}", e))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("gpg decrypt failed: {}", e))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("gpg decrypt error: {}", err.trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Verify an inline PGP-signed message via system `gpg`.
pub fn verify_pgp_message(armored: &str) -> Result<String, String> {
    if !detect_gpg().available {
        return Err("gpg CLI is not installed on this system.".into());
    }
    let mut child = Command::new("gpg")
        .args(["--batch", "--verify"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn gpg: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(armored.as_bytes())
            .map_err(|e| format!("Failed to write to gpg stdin: {}", e))?;
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("gpg verify failed: {}", e))?;
    let info = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(if info.is_empty() {
            "Good PGP signature".into()
        } else {
            info
        })
    } else {
        Err(if info.is_empty() {
            "Invalid or untrusted PGP signature".into()
        } else {
            info
        })
    }
}
