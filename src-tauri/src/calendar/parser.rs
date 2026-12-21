use icalendar::{Calendar, CalendarComponent, CalendarDateTime, Component, DatePerhapsTime, EventLike};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedCalendarEvent {
    pub uid: String,
    pub summary: String,
    pub description: String,
    pub location: String,
    pub start_utc: String,
    pub end_utc: String,
    pub all_day: bool,
    pub rrule: Option<String>,
}

fn format_date_perhaps_time(dt: &DatePerhapsTime, is_end: bool) -> (String, bool) {
    match dt {
        DatePerhapsTime::Date(d) => {
            let suffix = if is_end { "T23:59:59Z" } else { "T00:00:00Z" };
            (format!("{}{}", d.format("%Y-%m-%d"), suffix), true)
        }
        DatePerhapsTime::DateTime(cdt) => match cdt {
            CalendarDateTime::Floating(ndt) => (format!("{}Z", ndt.format("%Y-%m-%dT%H:%M:%S")), false),
            CalendarDateTime::Utc(udt) => (udt.format("%Y-%m-%dT%H:%M:%SZ").to_string(), false),
            CalendarDateTime::WithTimezone { date_time, .. } => {
                (format!("{}Z", date_time.format("%Y-%m-%dT%H:%M:%S")), false)
            }
        },
    }
}

/// Parse an RFC 5545 iCalendar payload and return all `VEVENT` entries.
pub fn parse_ics_events(ics_text: &str) -> Result<Vec<ParsedCalendarEvent>, String> {
    let calendar: Calendar = ics_text
        .parse()
        .map_err(|e| format!("Failed to parse iCalendar data: {}", e))?;

    let mut events = Vec::new();
    for component in &calendar.components {
        if let CalendarComponent::Event(ev) = component {
            let uid = match ev.get_uid() {
                Some(u) if !u.trim().is_empty() => u.trim().to_string(),
                _ => continue,
            };
            let (start_utc, all_day) = match ev.get_start() {
                Some(s) => format_date_perhaps_time(&s, false),
                None => continue,
            };
            let end_utc = match ev.get_end() {
                Some(e) => format_date_perhaps_time(&e, true).0,
                None => start_utc.clone(),
            };
            let summary = ev.get_summary().unwrap_or_default().to_string();
            let description = ev.get_description().unwrap_or_default().to_string();
            let location = ev.get_location().unwrap_or_default().to_string();
            let rrule = ev.property_value("RRULE").map(|s| s.to_string());

            events.push(ParsedCalendarEvent {
                uid,
                summary,
                description,
                location,
                start_utc,
                end_utc,
                all_day,
                rrule,
            });
        }
    }

    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_timed_all_day_and_rrule_vevents() {
        let ics = "\
BEGIN:VCALENDAR\r\n\
VERSION:2.0\r\n\
PRODID:-//GnaMail//Test//EN\r\n\
BEGIN:VEVENT\r\n\
UID:timed-1@gnamail\r\n\
DTSTART:20261221T090000Z\r\n\
DTEND:20261221T100000Z\r\n\
SUMMARY:Design Review\r\n\
DESCRIPTION:Discuss calendar UI\r\n\
LOCATION:Online\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:allday-1@gnamail\r\n\
DTSTART;VALUE=DATE:20261225\r\n\
DTEND;VALUE=DATE:20261225\r\n\
SUMMARY:Holiday\r\n\
END:VEVENT\r\n\
BEGIN:VEVENT\r\n\
UID:rrule-1@gnamail\r\n\
DTSTART:20261222T140000Z\r\n\
DTEND:20261222T143000Z\r\n\
SUMMARY:Weekly Sync\r\n\
RRULE:FREQ=WEEKLY;COUNT=4\r\n\
END:VEVENT\r\n\
END:VCALENDAR\r\n";

        let events = parse_ics_events(ics).expect("parse ics");
        assert_eq!(events.len(), 3);

        assert_eq!(events[0].uid, "timed-1@gnamail");
        assert_eq!(events[0].summary, "Design Review");
        assert_eq!(events[0].description, "Discuss calendar UI");
        assert_eq!(events[0].location, "Online");
        assert_eq!(events[0].start_utc, "2026-12-21T09:00:00Z");
        assert_eq!(events[0].end_utc, "2026-12-21T10:00:00Z");
        assert!(!events[0].all_day);
        assert_eq!(events[0].rrule, None);

        assert_eq!(events[1].uid, "allday-1@gnamail");
        assert_eq!(events[1].summary, "Holiday");
        assert_eq!(events[1].start_utc, "2026-12-25T00:00:00Z");
        assert_eq!(events[1].end_utc, "2026-12-25T23:59:59Z");
        assert!(events[1].all_day);

        assert_eq!(events[2].uid, "rrule-1@gnamail");
        assert_eq!(events[2].summary, "Weekly Sync");
        assert_eq!(events[2].rrule.as_deref(), Some("FREQ=WEEKLY;COUNT=4"));
        assert!(!events[2].all_day);
    }
}
