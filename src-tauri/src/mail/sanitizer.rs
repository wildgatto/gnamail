use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ammonia::Builder;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SanitizedHtml {
    pub html: String,
    pub blocked_remote_images: bool,
}

/// Sanitize untrusted email HTML using `ammonia` with a strict allowlist.
/// - Strips `script`, `iframe`, `object`, `embed`, `form`, and all event handlers.
/// - Blocks remote `http://` / `https://` images and tracking pixels by default unless
///   `allow_remote_images` is true for the message.
pub fn sanitize_email_html(raw_html: &str, allow_remote_images: bool) -> SanitizedHtml {
    let blocked = Arc::new(AtomicBool::new(false));
    let blocked_cb = Arc::clone(&blocked);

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
        let raw = r#"<p>Hi</p><img src="https://tracker.example.com/pixel.png" alt="px">"#;

        let blocked = sanitize_email_html(raw, false);
        assert!(blocked.blocked_remote_images);
        assert!(!blocked.html.contains("tracker.example.com"));

        let allowed = sanitize_email_html(raw, true);
        assert!(!allowed.blocked_remote_images);
        assert!(allowed.html.contains("tracker.example.com"));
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
