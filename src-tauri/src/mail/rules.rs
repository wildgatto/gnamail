use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailRule {
    pub id: i64,
    pub name: String,
    /// `from` | `to` | `subject` | `body`
    pub field: String,
    pub pattern: String,
    /// `mark_read` | `flag` | `move` | `delete`
    pub action: String,
    pub target_folder_id: Option<i64>,
    pub enabled: bool,
}

pub struct RuleCandidate<'a> {
    pub from_addr: &'a str,
    pub to_addr: &'a str,
    pub subject: &'a str,
    pub body_text: &'a str,
}

/// Returns true if a single enabled rule matches the candidate message (case-insensitive substring).
pub fn rule_matches(rule: &MailRule, msg: &RuleCandidate<'_>) -> bool {
    if !rule.enabled {
        return false;
    }
    let pattern = rule.pattern.trim().to_ascii_lowercase();
    if pattern.is_empty() {
        return false;
    }
    let haystack = match rule.field.to_ascii_lowercase().as_str() {
        "from" => msg.from_addr,
        "to" => msg.to_addr,
        "subject" => msg.subject,
        "body" => msg.body_text,
        _ => return false,
    };
    haystack.to_ascii_lowercase().contains(&pattern)
}

/// Return all enabled rules that match the given message.
pub fn evaluate_rules<'a>(rules: &'a [MailRule], msg: &RuleCandidate<'_>) -> Vec<&'a MailRule> {
    rules.iter().filter(|r| rule_matches(r, msg)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_enabled_rules_case_insensitively() {
        let rules = vec![
            MailRule {
                id: 1,
                name: "Newsletters".into(),
                field: "from".into(),
                pattern: "newsletter@example.com".into(),
                action: "mark_read".into(),
                target_folder_id: None,
                enabled: true,
            },
            MailRule {
                id: 2,
                name: "Disabled rule".into(),
                field: "subject".into(),
                pattern: "invoice".into(),
                action: "flag".into(),
                target_folder_id: None,
                enabled: false,
            },
            MailRule {
                id: 3,
                name: "Urgent".into(),
                field: "subject".into(),
                pattern: "urgent".into(),
                action: "flag".into(),
                target_folder_id: None,
                enabled: true,
            },
        ];

        let msg = RuleCandidate {
            from_addr: "Daily Digest <Newsletter@Example.com>",
            to_addr: "me@example.com",
            subject: "URGENT: Invoice #123",
            body_text: "Hello",
        };
        let matched = evaluate_rules(&rules, &msg);
        assert_eq!(matched.len(), 2);
        assert_eq!(matched[0].id, 1);
        assert_eq!(matched[1].id, 3);
    }
}
