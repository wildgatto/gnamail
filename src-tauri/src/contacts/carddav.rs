use reqwest::Client;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VCardContact {
    pub fn_name: String,
    pub email: String,
    pub tel: String,
    pub org: String,
}

/// Parse one or more RFC 6350 vCard blocks into structured contacts.
/// Extracts `FN`, `EMAIL`, `TEL`, and `ORG`. Skips entries missing `EMAIL`.
pub fn parse_vcards(input: &str) -> Vec<VCardContact> {
    let mut contacts = Vec::new();
    let mut in_card = false;
    let mut fn_name = String::new();
    let mut email = String::new();
    let mut tel = String::new();
    let mut org = String::new();

    for raw_line in input.lines() {
        let line = raw_line.trim();
        let upper = line.to_ascii_uppercase();
        if upper == "BEGIN:VCARD" {
            in_card = true;
            fn_name.clear();
            email.clear();
            tel.clear();
            org.clear();
            continue;
        }
        if upper == "END:VCARD" {
            if in_card && !email.is_empty() {
                contacts.push(VCardContact {
                    fn_name: fn_name.trim().to_string(),
                    email: email.trim().to_string(),
                    tel: tel.trim().to_string(),
                    org: org.trim().to_string(),
                });
            }
            in_card = false;
            continue;
        }
        if !in_card {
            continue;
        }
        if let Some((prop, val)) = line.split_once(':') {
            let prop_name = prop
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_uppercase();
            match prop_name.as_str() {
                "FN" if fn_name.is_empty() => fn_name = val.trim().to_string(),
                "EMAIL" if email.is_empty() => email = val.trim().to_string(),
                "TEL" if tel.is_empty() => tel = val.trim().to_string(),
                "ORG" if org.is_empty() => {
                    org = val.split(';').next().unwrap_or("").trim().to_string()
                }
                _ => {}
            }
        }
    }

    contacts
}

/// Format a contact as a minimal RFC 6350 vCard 4.0 document for CardDAV `PUT`.
pub fn format_vcard(uid: &str, contact: &VCardContact) -> String {
    let mut lines = vec![
        "BEGIN:VCARD".to_string(),
        "VERSION:4.0".to_string(),
        format!("UID:{}", uid),
        format!(
            "FN:{}",
            if contact.fn_name.is_empty() {
                &contact.email
            } else {
                &contact.fn_name
            }
        ),
        format!("EMAIL:{}", contact.email),
    ];
    if !contact.tel.is_empty() {
        lines.push(format!("TEL:{}", contact.tel));
    }
    if !contact.org.is_empty() {
        lines.push(format!("ORG:{}", contact.org));
    }
    lines.push("END:VCARD".to_string());
    lines.join("\r\n")
}

/// Fetch vCards from a CardDAV addressbook URL using a `REPORT` query.
pub async fn fetch_carddav_contacts(
    carddav_url: &str,
    username: &str,
    password: &str,
) -> Result<Vec<VCardContact>, String> {
    let client = Client::new();
    let report_body = r#"<?xml version="1.0" encoding="utf-8" ?>
<C:addressbook-query xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:carddav">
  <D:prop>
    <D:getetag />
    <C:address-data />
  </D:prop>
</C:addressbook-query>"#;

    let resp = client
        .request(
            reqwest::Method::from_bytes(b"REPORT").map_err(|e| e.to_string())?,
            carddav_url,
        )
        .basic_auth(username, Some(password))
        .header("Depth", "1")
        .header("Content-Type", "application/xml; charset=utf-8")
        .body(report_body)
        .send()
        .await
        .map_err(|e| format!("CardDAV REPORT failed: {}", e))?;

    if !resp.status().is_success() && resp.status().as_u16() != 207 {
        return Err(format!("CardDAV server returned HTTP {}", resp.status()));
    }

    let xml = resp.text().await.map_err(|e| e.to_string())?;
    let unescaped = xml
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    Ok(parse_vcards(&unescaped))
}

/// Upload a single contact to a CardDAV addressbook via `PUT`.
pub async fn put_carddav_contact(
    carddav_url: &str,
    username: &str,
    password: &str,
    uid: &str,
    contact: &VCardContact,
) -> Result<(), String> {
    let base = carddav_url.trim_end_matches('/');
    let target = format!("{}/{}.vcf", base, uid);
    let body = format_vcard(uid, contact);
    let client = Client::new();
    let resp = client
        .put(&target)
        .basic_auth(username, Some(password))
        .header("Content-Type", "text/vcard; charset=utf-8")
        .body(body)
        .send()
        .await
        .map_err(|e| format!("CardDAV PUT failed: {}", e))?;

    if !resp.status().is_success() && resp.status().as_u16() != 201 && resp.status().as_u16() != 204 {
        return Err(format!("CardDAV PUT returned HTTP {}", resp.status()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rfc6350_vcard_fields() {
        let sample = "\
BEGIN:VCARD
VERSION:4.0
FN:Ada Lovelace
EMAIL;TYPE=work:ada@example.org
TEL;TYPE=cell:+1-555-0100
ORG:Analytical Engine;Research
END:VCARD
BEGIN:VCARD
VERSION:4.0
FN:No Email Person
END:VCARD
";
        let out = parse_vcards(sample);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].fn_name, "Ada Lovelace");
        assert_eq!(out[0].email, "ada@example.org");
        assert_eq!(out[0].tel, "+1-555-0100");
        assert_eq!(out[0].org, "Analytical Engine");
    }
}
