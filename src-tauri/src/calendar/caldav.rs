use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::{Client, Method};
use rusqlite::Connection;
use serde::Deserialize;

use crate::calendar::parser::parse_ics_events;
use crate::db::queries::{self, AccountRecord, CalendarEventRecord};

const GOOGLE_CALENDAR_EVENTS_URL: &str =
    "https://www.googleapis.com/calendar/v3/calendars/primary/events";

#[derive(Debug, Deserialize)]
struct GoogleEventsList {
    #[serde(default)]
    items: Vec<GoogleEventItem>,
}

#[derive(Debug, Deserialize)]
struct GoogleEventItem {
    id: String,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    location: Option<String>,
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    start: Option<GoogleEventTime>,
    #[serde(default)]
    end: Option<GoogleEventTime>,
}

#[derive(Debug, Deserialize)]
struct GoogleEventTime {
    #[serde(rename = "dateTime")]
    date_time: Option<String>,
    date: Option<String>,
}

fn unix_to_rfc3339(secs: i64) -> String {
    // Simple UTC conversion without adding chrono as a dependency.
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;

    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, m, d, hour, minute, second
    )
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Extract `<cal:calendar-data>` (or `<calendar-data>`) inner text blocks from a CalDAV XML response.
fn extract_calendar_data_blocks(xml: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut remaining = xml;
    while let Some(start_idx) = remaining.find("calendar-data") {
        let after_tag = &remaining[start_idx..];
        let Some(gt_offset) = after_tag.find('>') else {
            break;
        };
        let content_start = &after_tag[gt_offset + 1..];
        let Some(end_offset) = content_start.find("</") else {
            break;
        };
        let raw = content_start[..end_offset].trim();
        let unescaped = raw
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
            .replace("&quot;", "\"");
        if unescaped.contains("BEGIN:VCALENDAR") {
            blocks.push(unescaped);
        }
        remaining = &content_start[end_offset..];
    }
    blocks
}

/// Sync a CalDAV account into SQLite `calendar_events`.
/// Gracefully returns `Ok(0)` when `caldav_url` is empty.
pub async fn sync_caldav_account(
    account: &AccountRecord,
    password: &str,
    db: &Arc<Mutex<Connection>>,
) -> Result<usize, String> {
    let base_url = account.caldav_url.trim();
    if base_url.is_empty() {
        return Ok(0);
    }

    let client = Client::new();
    let propfind_method = Method::from_bytes(b"PROPFIND").map_err(|e| e.to_string())?;
    let report_method = Method::from_bytes(b"REPORT").map_err(|e| e.to_string())?;

    // Optional discovery ping (best-effort; some servers require PROPFIND before REPORT).
    let _ = client
        .request(propfind_method, base_url)
        .basic_auth(&account.email, Some(password))
        .header("Depth", "1")
        .header("Content-Type", "application/xml; charset=utf-8")
        .body(
            r#"<?xml version="1.0" encoding="utf-8" ?>
<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
  <d:prop><d:resourcetype/><d:displayname/></d:prop>
</d:propfind>"#,
        )
        .send()
        .await;

    let report_body = r#"<?xml version="1.0" encoding="utf-8" ?>
<c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav">
  <d:prop>
    <d:getetag/>
    <c:calendar-data/>
  </d:prop>
  <c:filter>
    <c:comp-filter name="VCALENDAR">
      <c:comp-filter name="VEVENT"/>
    </c:comp-filter>
  </c:filter>
</c:calendar-query>"#;

    let resp = client
        .request(report_method, base_url)
        .basic_auth(&account.email, Some(password))
        .header("Depth", "1")
        .header("Content-Type", "application/xml; charset=utf-8")
        .body(report_body)
        .send()
        .await
        .map_err(|e| format!("CalDAV REPORT failed: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("CalDAV server returned HTTP {}", resp.status()));
    }

    let xml = resp.text().await.map_err(|e| e.to_string())?;
    let blocks = extract_calendar_data_blocks(&xml);
    let mut synced = 0usize;

    let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    for ics in blocks {
        if let Ok(events) = parse_ics_events(&ics) {
            for ev in events {
                if queries::upsert_calendar_event(
                    &conn,
                    account.id,
                    &ev.uid,
                    "primary",
                    &ev.summary,
                    &ev.description,
                    &ev.location,
                    &ev.start_utc,
                    &ev.end_utc,
                    ev.all_day,
                    ev.rrule.as_deref(),
                    None,
                )
                .is_ok()
                {
                    synced += 1;
                }
            }
        }
    }

    Ok(synced)
}

/// Sync Google Calendar primary events within a ±90 day window.
pub async fn sync_google_calendar(
    account_id: i64,
    access_token: &str,
    db: &Arc<Mutex<Connection>>,
) -> Result<usize, String> {
    let now = now_unix();
    let window_secs = 90 * 86_400;
    let time_min = unix_to_rfc3339(now - window_secs);
    let time_max = unix_to_rfc3339(now + window_secs);

    let client = Client::new();
    let resp = client
        .get(GOOGLE_CALENDAR_EVENTS_URL)
        .bearer_auth(access_token)
        .query(&[
            ("timeMin", time_min.as_str()),
            ("timeMax", time_max.as_str()),
            ("singleEvents", "true"),
            ("orderBy", "startTime"),
            ("maxResults", "250"),
        ])
        .send()
        .await
        .map_err(|e| format!("Google Calendar request failed: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Google Calendar API returned HTTP {}",
            resp.status()
        ));
    }

    let list: GoogleEventsList = resp.json().await.map_err(|e| e.to_string())?;
    let mut synced = 0usize;

    let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
    for item in list.items {
        let Some(start) = item.start else { continue };
        let (start_utc, all_day) = if let Some(dt) = start.date_time {
            (dt, false)
        } else if let Some(d) = start.date {
            (format!("{}T00:00:00Z", d), true)
        } else {
            continue;
        };

        let end_utc = if let Some(end) = item.end {
            if let Some(dt) = end.date_time {
                dt
            } else if let Some(d) = end.date {
                format!("{}T23:59:59Z", d)
            } else {
                start_utc.clone()
            }
        } else {
            start_utc.clone()
        };

        if queries::upsert_calendar_event(
            &conn,
            account_id,
            &item.id,
            "primary",
            item.summary.as_deref().unwrap_or("(No title)"),
            item.description.as_deref().unwrap_or(""),
            item.location.as_deref().unwrap_or(""),
            &start_utc,
            &end_utc,
            all_day,
            None,
            item.etag.as_deref(),
        )
        .is_ok()
        {
            synced += 1;
        }
    }

    Ok(synced)
}

/// Create a calendar event locally in SQLite and push it to Google Calendar or CalDAV when configured.
#[allow(clippy::too_many_arguments)]
pub async fn create_event_local_and_remote(
    account: &AccountRecord,
    imap_password: Option<&str>,
    google_access_token: Option<&str>,
    summary: &str,
    description: &str,
    location: &str,
    start_utc: &str,
    end_utc: &str,
    all_day: bool,
    db: &Arc<Mutex<Connection>>,
) -> Result<CalendarEventRecord, String> {
    let mut uid = format!("gnamail-{}@local", now_unix());
    let mut etag: Option<String> = None;

    // Best-effort remote push. For Google Calendar, use the server-assigned `id`
    // as `uid` before inserting locally so subsequent syncs don't create duplicates.
    if account.provider == "gmail" {
        if let Some(token) = google_access_token {
            let start_obj = if all_day {
                serde_json::json!({ "date": &start_utc[..start_utc.len().min(10)] })
            } else {
                serde_json::json!({ "dateTime": start_utc })
            };
            let end_obj = if all_day {
                serde_json::json!({ "date": &end_utc[..end_utc.len().min(10)] })
            } else {
                serde_json::json!({ "dateTime": end_utc })
            };
            let payload = serde_json::json!({
                "summary": summary,
                "description": description,
                "location": location,
                "start": start_obj,
                "end": end_obj,
            });
            if let Ok(resp) = Client::new()
                .post(GOOGLE_CALENDAR_EVENTS_URL)
                .bearer_auth(token)
                .json(&payload)
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(body) = resp.json::<serde_json::Value>().await {
                        if let Some(remote_id) = body.get("id").and_then(|v| v.as_str()) {
                            if !remote_id.is_empty() {
                                uid = remote_id.to_string();
                            }
                        }
                        if let Some(remote_etag) = body.get("etag").and_then(|v| v.as_str()) {
                            etag = Some(remote_etag.to_string());
                        }
                    }
                }
            }
        }
    }

    let id = {
        let conn = db.lock().map_err(|e| format!("DB lock poisoned: {}", e))?;
        queries::upsert_calendar_event(
            &conn,
            account.id,
            &uid,
            "primary",
            summary,
            description,
            location,
            start_utc,
            end_utc,
            all_day,
            None,
            etag.as_deref(),
        )
        .map_err(|e| e.to_string())?
    };

    if account.provider != "gmail" && !account.caldav_url.trim().is_empty() {
        if let Some(password) = imap_password {
            let base = account.caldav_url.trim().trim_end_matches('/');
            let event_url = format!("{}/{}.ics", base, uid);
            let ics = format!(
                "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//GnaMail//EN\r\nBEGIN:VEVENT\r\nUID:{}\r\nSUMMARY:{}\r\nDESCRIPTION:{}\r\nLOCATION:{}\r\nDTSTART:{}\r\nDTEND:{}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
                uid,
                summary,
                description,
                location,
                start_utc.replace(['-', ':'], ""),
                end_utc.replace(['-', ':'], "")
            );
            let _ = Client::new()
                .put(&event_url)
                .basic_auth(&account.email, Some(password))
                .header("Content-Type", "text/calendar; charset=utf-8")
                .body(ics)
                .send()
                .await;
        }
    }

    Ok(CalendarEventRecord {
        id,
        account_id: account.id,
        uid,
        calendar_id: "primary".to_string(),
        summary: summary.to_string(),
        description: description.to_string(),
        location: location.to_string(),
        start_utc: start_utc.to_string(),
        end_utc: end_utc.to_string(),
        all_day,
        rrule: None,
        etag,
    })
}
