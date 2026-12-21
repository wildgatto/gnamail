use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use ammonia::Builder;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SanitizedHtml {
    pub html: String,
    pub blocked_remote_images: bool,
    pub blocked_trackers: usize,
}

fn is_tracker_url(url_lower: &str) -> bool {
    const TRACKER_PATTERNS: &[&str] = &[
        "open.gif",
        "pixel.gif",
        "pixel.png",
        "track.gif",
        "track.png",
        "beacon.gif",
        "beacon.png",
        "/wf/open",
        "/track/open",
        "list-manage.com/track/open",
        "mailchimp.com/track/open",
        "sendgrid.net/wf/open",
        "hubspot.com/e2t/o/",
    ];
    TRACKER_PATTERNS.iter().any(|p| url_lower.contains(p))
}

/// Sanitize untrusted email HTML using `ammonia` with a strict allowlist.
/// - Strips `script`, `iframe`, `object`, `embed`, `form`, and all event handlers.
/// - Always strips common tracking pixels and increments `blocked_trackers`.
/// - Blocks remote `http://` / `https://` images by default unless
///   `allow_remote_images` is true for the message.
pub fn sanitize_email_html(raw_html: &str, allow_remote_images: bool) -> SanitizedHtml {
    let blocked = Arc::new(AtomicBool::new(false));
    let blocked_cb = Arc::clone(&blocked);
    let trackers = Arc::new(AtomicUsize::new(0));
    let trackers_cb = Arc::clone(&trackers);

    let mut clean_content_tags = HashSet::new();
    clean_content_tags.insert("script");
    clean_content_tags.insert("style");
    clean_content_tags.insert("iframe");
    clean_content_tags.insert("object");
    clean_content_tags.insert("embed");
    clean_content_tags.insert("form");

    let mut url_schemes = HashSet::new();
    url_schemes.insert("http");
    url_schemes.insert("https");
    url_schemes.insert("mailto");
    url_schemes.insert("data");

    let mut builder = Builder::default();
    builder
        .clean_content_tags(clean_content_tags)
        .url_schemes(url_schemes)
        .link_rel(Some("noopener noreferrer"))
        .set_tag_attribute_value("a", "target", "_blank")
        .attribute_filter(move |element, attribute, value| {
            if element == "img" && attribute == "src" {
                let lower = value.trim().to_ascii_lowercase();
                if lower.starts_with("data:") {
                    let is_safe_raster_image = lower.starts_with("data:image/png;")
                        || lower.starts_with("data:image/jpeg;")
                        || lower.starts_with("data:image/jpg;")
                        || lower.starts_with("data:image/gif;")
                        || lower.starts_with("data:image/webp;")
                        || lower.starts_with("data:image/bmp;");
                    return if is_safe_raster_image {
                        Some(value.into())
                    } else {
                        None
                    };
                }
                let is_remote = lower.starts_with("http://") || lower.starts_with("https://");
                if is_remote && is_tracker_url(&lower) {
                    trackers_cb.fetch_add(1, Ordering::Relaxed);
                    return None;
                }
                if is_remote && !allow_remote_images {
                    blocked_cb.store(true, Ordering::Relaxed);
                    return None;
                }
            }
            if element == "a" && attribute == "href" {
                let lower = value.trim().to_ascii_lowercase();
                if lower.starts_with("data:") {
                    return None;
                }
            }
            Some(value.into())
        });

    let html = builder.clean(raw_html).to_string();
    SanitizedHtml {
        html,
        blocked_remote_images: blocked.load(Ordering::Relaxed),
        blocked_trackers: trackers.load(Ordering::Relaxed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_dangerous_tags_and_handlers() {
        let raw = r#"<p onclick="alert(1)">Hello</p><script>evil()</script><iframe src="https://x.test"></iframe><form action="/steal"></form>"#;
        let out = sanitize_email_html(raw, false);
        assert!(out.html.contains("<p>Hello</p>"));
        assert!(!out.html.contains("onclick"));
        assert!(!out.html.contains("<script"));
        assert!(!out.html.contains("<iframe"));
        assert!(!out.html.contains("<form"));
    }

    #[test]
    fn blocks_remote_images_by_default_and_allows_when_flagged() {
        let raw = r#"<p>Hi</p><img src="https://cdn.example.com/photo.jpg" alt="photo">"#;

        let blocked = sanitize_email_html(raw, false);
        assert!(blocked.blocked_remote_images);
        assert!(!blocked.html.contains("cdn.example.com"));

        let allowed = sanitize_email_html(raw, true);
        assert!(!allowed.blocked_remote_images);
        assert!(allowed.html.contains("cdn.example.com"));
    }

    #[test]
    fn strips_tracking_pixels_even_when_remote_images_allowed() {
        let raw = r#"<p>Hi</p><img src="https://tracker.example.com/pixel.png" width="1" height="1"><img src="https://cdn.example.com/banner.png">"#;
        let out = sanitize_email_html(raw, true);
        assert_eq!(out.blocked_trackers, 1);
        assert!(!out.html.contains("tracker.example.com/pixel.png"));
        assert!(out.html.contains("cdn.example.com/banner.png"));
    }

    #[test]
    fn allows_safe_inline_data_images_and_blocks_svg_data_uris() {
        let raw = r#"<img src="data:image/png;base64,iVBORw=="><img src="data:image/svg+xml;base64,PHN2Zz4="><a href="https://example.com">link</a>"#;
        let out = sanitize_email_html(raw, false);
        assert!(!out.blocked_remote_images);
        assert!(out.html.contains("data:image/png;base64,iVBORw=="));
        assert!(!out.html.contains("svg+xml"));
        assert!(out.html.contains(r#"target="_blank""#));
        assert!(out.html.contains(r#"rel="noopener noreferrer""#));
    }
}
