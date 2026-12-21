/// Normalize a subject line by repeatedly stripping `Re:`, `Fwd:`, `Fw:`, and extra whitespace,
/// then lowercasing.
pub fn normalize_subject(subject: &str) -> String {
    let mut s = subject.trim().to_string();
    loop {
        let lower = s.to_ascii_lowercase();
        let stripped = if lower.starts_with("re:") {
            Some(s[3..].trim_start().to_string())
        } else if lower.starts_with("fwd:") {
            Some(s[4..].trim_start().to_string())
        } else if lower.starts_with("fw:") {
            Some(s[3..].trim_start().to_string())
        } else {
            None
        };
        match stripped {
            Some(next) => s = next,
            None => break,
        }
    }
    s.to_ascii_lowercase()
}

/// Extract the first Message-ID token from a `References` or `In-Reply-To` header value.
pub fn extract_root_message_id(header_value: &str) -> Option<String> {
    let trimmed = header_value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let (Some(start), Some(end)) = (trimmed.find('<'), trimmed.find('>')) {
        if end > start + 1 {
            return Some(trimmed[start + 1..end].trim().to_string());
        }
    }
    trimmed
        .split_whitespace()
        .next()
        .map(|s| s.trim_matches(|c| c == '<' || c == '>').to_string())
        .filter(|s| !s.is_empty())
}

/// Compute a stable `thread_id` for a message from its headers and subject.
/// Priority:
/// 1. Root ID in `References`
/// 2. ID in `In-Reply-To`
/// 3. Normalized lowercase subject (with `Re:` / `Fwd:` / `Fw:` stripped)
/// 4. Own `Message-ID` fallback
pub fn compute_thread_id(
    references: Option<&str>,
    in_reply_to: Option<&str>,
    subject: &str,
    own_message_id: Option<&str>,
) -> String {
    if let Some(refs) = references {
        if let Some(root) = extract_root_message_id(refs) {
            return format!("ref:{}", root);
        }
    }
    if let Some(reply) = in_reply_to {
        if let Some(root) = extract_root_message_id(reply) {
            return format!("ref:{}", root);
        }
    }
    let norm = normalize_subject(subject);
    if !norm.is_empty() {
        return format!("subj:{}", norm);
    }
    if let Some(mid) = own_message_id {
        if let Some(root) = extract_root_message_id(mid) {
            return format!("ref:{}", root);
        }
    }
    "subj:(no subject)".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_re_and_fwd_prefixes() {
        assert_eq!(normalize_subject("Re: Fwd: Re: Hello World"), "hello world");
        assert_eq!(normalize_subject("FW:   Project Update  "), "project update");
    }

    #[test]
    fn prefers_references_root_id() {
        let tid = compute_thread_id(
            Some("<root@example.com> <mid@example.com>"),
            Some("<mid@example.com>"),
            "Re: Changed Subject",
            Some("<leaf@example.com>"),
        );
        assert_eq!(tid, "ref:root@example.com");
    }

    #[test]
    fn falls_back_to_in_reply_to_then_subject() {
        assert_eq!(
            compute_thread_id(None, Some("<orig@example.com>"), "Re: Hi", None),
            "ref:orig@example.com"
        );
        assert_eq!(
            compute_thread_id(None, None, "Re: Fwd: Weekly Sync", None),
            "subj:weekly sync"
        );
    }
}
