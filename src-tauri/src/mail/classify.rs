//! Deterministic Smart Inbox classification and RFC 8601 `Authentication-Results` parsing.

use serde::{Deserialize, Serialize};

use crate::mail::smart_views::ClassificationRule;
use crate::mail::types::{AuthHeaderResult, RawMailMessage, SmartCategory};

const AUTOMATED_LOCAL_PARTS: &[&str] = &[
    "noreply",
    "no-reply",
    "no_reply",
    "donotreply",
    "do-not-reply",
    "notifications",
    "alerts",
    "billing",
    "receipts",
    "orders",
    "invoice",
    "security",
    "support",
    "mailer-daemon",
];

/// Persisted header/part classification signals stored in `mail_messages.headers_json`
/// so local rules and heuristic upgrades can re-evaluate existing mail offline
/// without refetching from JMAP.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassificationSignals {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub precedence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_submitted: Option<String>,
    #[serde(default)]
    pub has_calendar_part: bool,
}

impl ClassificationSignals {
    pub fn from_raw(raw: &RawMailMessage) -> Self {
        Self {
            list_id: raw.list_id.clone(),
            precedence: raw.precedence.clone(),
            auto_submitted: raw.auto_submitted.clone(),
            has_calendar_part: raw.has_calendar_part,
        }
    }

    pub fn to_headers(&self, list_unsubscribe: Option<&str>) -> Vec<(String, String)> {
        let mut headers = Vec::new();
        if let Some(v) = list_unsubscribe.filter(|s| !s.trim().is_empty()) {
            headers.push(("List-Unsubscribe".to_string(), v.to_string()));
        }
        if let Some(v) = self.list_id.as_deref().filter(|s| !s.trim().is_empty()) {
            headers.push(("List-Id".to_string(), v.to_string()));
        }
        if let Some(v) = self.precedence.as_deref().filter(|s| !s.trim().is_empty()) {
            headers.push(("Precedence".to_string(), v.to_string()));
        }
        if let Some(v) = self
            .auto_submitted
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            headers.push(("Auto-Submitted".to_string(), v.to_string()));
        }
        headers
    }
}

/// Deterministically assigns an incoming email to a Smart Inbox category using
/// RFC headers, calendar part presence, and sender local-part heuristics.
///
/// Precedence:
/// 1. `Invitations` (`has_calendar_part` or `Content-Type: text/calendar`)
/// 2. `Notifications` (`Auto-Submitted != no`, `Precedence: bulk|list|junk`,
///    or automated local-parts like `noreply@`, `billing@`, `alerts@`) —
///    evaluated BEFORE `List-Unsubscribe` so transactional SaaS alerts with an
///    unsubscribe header are not misfiled as Newsletters.
/// 3. `Newsletters` (`List-Unsubscribe` or `List-Id`)
/// 4. `People` (direct human mail fallback)
pub fn classify_smart_category(
    from_email: &str,
    headers: &[(String, String)],
    has_calendar_part: bool,
) -> SmartCategory {
    if has_calendar_part || has_calendar_content_type(headers) {
        return SmartCategory::Invitations;
    }

    if is_bulk_precedence(headers) || is_auto_submitted(headers) || is_automated_sender(from_email)
    {
        return SmartCategory::Notifications;
    }

    if has_non_empty_header(headers, "list-unsubscribe") || has_non_empty_header(headers, "list-id")
    {
        return SmartCategory::Newsletters;
    }

    SmartCategory::People
}

fn rule_specificity(match_type: &str) -> u8 {
    match match_type {
        "sender_email" => 4,
        "list_id" => 3,
        "sender_domain" => 2,
        "subject_contains" | "query" => 1,
        _ => 0,
    }
}

fn rule_source_priority(source: &str) -> u8 {
    match source {
        "user" => 3,
        "agent_approved" => 2,
        "learned_once" => 1,
        _ => 0,
    }
}

fn rule_matches(
    rule: &ClassificationRule,
    from_lower: &str,
    from_domain: &str,
    subject_lower: &str,
    list_id_lower: Option<&str>,
) -> bool {
    if !rule.enabled {
        return false;
    }
    let needle = rule.match_value.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return false;
    }
    match rule.match_type.as_str() {
        "sender_email" => !from_lower.is_empty() && from_lower == needle,
        "sender_domain" => {
            let norm = needle
                .strip_prefix("*@")
                .or_else(|| needle.strip_prefix('@'))
                .unwrap_or(&needle);
            !from_domain.is_empty() && from_domain == norm
        }
        "list_id" => list_id_lower.is_some_and(|lid| lid.contains(&needle)),
        "subject_contains" => subject_lower.contains(&needle),
        _ => false,
    }
}

/// Evaluates Layer 1 learned/user rules first (ordered by specificity, then
/// source priority, then newest `created_at_ms`), falling back to Layer 2
/// deterministic heuristics (`classify_smart_category`).
///
/// Returns `(category, matched_rule_id)`.
pub fn classify_with_rules(
    from_email: &str,
    subject: &str,
    headers: &[(String, String)],
    has_calendar_part: bool,
    rules: &[ClassificationRule],
) -> (SmartCategory, Option<String>) {
    let from_lower = from_email.trim().to_ascii_lowercase();
    let from_domain = from_lower.rsplit_once('@').map(|(_, d)| d).unwrap_or("");
    let subject_lower = subject.to_ascii_lowercase();
    let list_id_lower = headers
        .iter()
        .find(|(name, val)| name.eq_ignore_ascii_case("list-id") && !val.trim().is_empty())
        .map(|(_, val)| val.trim().to_ascii_lowercase());

    let best = rules
        .iter()
        .filter(|r| {
            rule_matches(
                r,
                &from_lower,
                from_domain,
                &subject_lower,
                list_id_lower.as_deref(),
            )
        })
        .max_by(|a, b| {
            rule_specificity(&a.match_type)
                .cmp(&rule_specificity(&b.match_type))
                .then_with(|| rule_source_priority(&a.source).cmp(&rule_source_priority(&b.source)))
                .then_with(|| a.created_at_ms.cmp(&b.created_at_ms))
                .then_with(|| b.id.cmp(&a.id))
        });

    if let Some(rule) = best {
        return (rule.target_category, Some(rule.id.clone()));
    }

    (
        classify_smart_category(from_email, headers, has_calendar_part),
        None,
    )
}

/// Parses `spf=`, `dkim=`, and `dmarc=` verdicts from an RFC 8601
/// `Authentication-Results` header value.
pub fn parse_auth_results(header_value: Option<&str>) -> AuthHeaderResult {
    let Some(raw_str) = header_value else {
        return AuthHeaderResult {
            spf: None,
            dkim: None,
            dmarc: None,
            raw: None,
        };
    };

    let mut spf: Option<String> = None;
    let mut dkim: Option<String> = None;
    let mut dmarc: Option<String> = None;

    let stripped = strip_rfc_comments_and_quotes(raw_str);
    // RFC 8601: the first `;`-delimited segment is `authserv-id`; every
    // subsequent `resinfo` segment begins with `<method>=<verdict>`.
    for segment in stripped.split(';').skip(1) {
        let trimmed = segment.trim();
        let Some((lhs, rhs)) = trimmed.split_once('=') else {
            continue;
        };
        let method_part = lhs.trim();
        if method_part.is_empty() || method_part.chars().any(char::is_whitespace) {
            continue;
        }
        let method_lower = method_part
            .split('/')
            .next()
            .unwrap_or(method_part)
            .to_ascii_lowercase();
        let Some(first_val) = rhs.split_whitespace().next() else {
            continue;
        };
        let verdict = first_val
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
            .to_ascii_lowercase();
        if verdict.is_empty() {
            continue;
        }
        match method_lower.as_str() {
            "spf" => merge_verdict(&mut spf, verdict),
            "dkim" => merge_verdict(&mut dkim, verdict),
            "dmarc" => merge_verdict(&mut dmarc, verdict),
            _ => {}
        }
    }

    AuthHeaderResult {
        spf,
        dkim,
        dmarc,
        raw: Some(raw_str.to_string()),
    }
}

fn has_calendar_content_type(headers: &[(String, String)]) -> bool {
    headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("content-type")
            && value.to_ascii_lowercase().contains("text/calendar")
    })
}

fn has_non_empty_header(headers: &[(String, String)], target: &str) -> bool {
    headers
        .iter()
        .any(|(name, value)| name.eq_ignore_ascii_case(target) && !value.trim().is_empty())
}

fn is_bulk_precedence(headers: &[(String, String)]) -> bool {
    headers.iter().any(|(name, value)| {
        if !name.eq_ignore_ascii_case("precedence") {
            return false;
        }
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "bulk" | "list" | "junk"
        )
    })
}

fn is_auto_submitted(headers: &[(String, String)]) -> bool {
    headers.iter().any(|(name, value)| {
        if !name.eq_ignore_ascii_case("auto-submitted") {
            return false;
        }
        let v = value.trim().to_ascii_lowercase();
        !v.is_empty() && v != "no"
    })
}

fn is_automated_sender(from_email: &str) -> bool {
    let trimmed = from_email.trim();
    let local = trimmed
        .split('@')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if local.is_empty() {
        return false;
    }
    let base = local.split('+').next().unwrap_or(&local);
    AUTOMATED_LOCAL_PARTS.iter().any(|pattern| {
        base == *pattern
            || base.starts_with(&format!("{pattern}-"))
            || base.starts_with(&format!("{pattern}."))
            || base.starts_with(&format!("{pattern}_"))
    })
}

/// Removes balanced RFC 5322 / RFC 8601 `(...)` comments and `"..."` quoted
/// strings, replacing them with spaces so quoted reasons (e.g.
/// `reason="check dmarc=pass; spf=pass"`) cannot spoof verdicts or split segments.
fn strip_rfc_comments_and_quotes(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut depth: u32 = 0;
    let mut in_quote = false;
    let mut escaped = false;

    for ch in input.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if depth > 0 {
            match ch {
                '\\' => escaped = true,
                '(' => depth = depth.saturating_add(1),
                ')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        out.push(' ');
                    }
                }
                _ => {}
            }
            continue;
        }
        if in_quote {
            match ch {
                '\\' => escaped = true,
                '"' => {
                    in_quote = false;
                    out.push(' ');
                }
                _ => {}
            }
            continue;
        }
        match ch {
            '(' => {
                depth = 1;
                out.push(' ');
            }
            '"' => {
                in_quote = true;
                out.push(' ');
            }
            _ => out.push(ch),
        }
    }
    out
}

fn merge_verdict(slot: &mut Option<String>, candidate: String) {
    match slot {
        None => *slot = Some(candidate),
        Some(existing) if existing != "pass" && candidate == "pass" => {
            *slot = Some(candidate);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_part_or_content_type_classifies_as_invitations() {
        assert_eq!(
            classify_smart_category("alice@example.com", &[], true),
            SmartCategory::Invitations
        );
        assert_eq!(
            classify_smart_category(
                "calendar@example.com",
                &[(
                    "Content-Type".into(),
                    "text/calendar; charset=utf-8; method=REQUEST".into(),
                )],
                false
            ),
            SmartCategory::Invitations
        );
        // Invitations takes precedence over List-Unsubscribe / noreply.
        assert_eq!(
            classify_smart_category(
                "noreply@calendar.example.com",
                &[(
                    "List-Unsubscribe".into(),
                    "<mailto:unsub@example.com>".into()
                )],
                true
            ),
            SmartCategory::Invitations
        );
    }

    #[test]
    fn list_headers_classify_as_newsletters() {
        assert_eq!(
            classify_smart_category(
                "editor@digest.dev",
                &[(
                    "List-Unsubscribe".into(),
                    "<https://digest.dev/unsub>".into()
                )],
                false
            ),
            SmartCategory::Newsletters
        );
        assert_eq!(
            classify_smart_category(
                "updates@rust-lang.org",
                &[("list-id".into(), "<this-week-in-rust.rust-lang.org>".into())],
                false
            ),
            SmartCategory::Newsletters
        );
    }

    #[test]
    fn bulk_auto_submitted_and_noreply_classify_as_notifications() {
        assert_eq!(
            classify_smart_category(
                "builds@ci.example.com",
                &[("Precedence".into(), "bulk".into())],
                false
            ),
            SmartCategory::Notifications
        );
        assert_eq!(
            classify_smart_category(
                "alerts@example.com",
                &[("Auto-Submitted".into(), "auto-generated".into())],
                false
            ),
            SmartCategory::Notifications
        );
        // Auto-Submitted: no does NOT force Notifications.
        assert_eq!(
            classify_smart_category(
                "alice@example.com",
                &[("Auto-Submitted".into(), "no".into())],
                false
            ),
            SmartCategory::People
        );
        for addr in [
            "noreply@github.com",
            "No-Reply@stripe.com",
            "notifications@github.com",
            "notifications+123@github.com",
            "mailer-daemon@fastmail.com",
            "donotreply@bank.example.com",
        ] {
            assert_eq!(
                classify_smart_category(addr, &[], false),
                SmartCategory::Notifications,
                "expected Notifications for {addr}"
            );
        }
    }

    #[test]
    fn regular_person_mail_classifies_as_people() {
        assert_eq!(
            classify_smart_category(
                "daniel@archimedes.codes",
                &[("X-Mailer".into(), "Fastmail".into())],
                false
            ),
            SmartCategory::People
        );
    }

    #[test]
    fn parse_auth_results_extracts_spf_dkim_dmarc_verdicts() {
        let raw = "mx.fastmail.com;\n\
            dkim=pass (2048-bit rsa key sha256) header.d=example.com header.s=fm1;\n\
            spf=pass (mx.fastmail.com: domain of alice@example.com) smtp.mailfrom=alice@example.com;\n\
            dmarc=pass (p=reject) header.from=example.com";
        let parsed = parse_auth_results(Some(raw));
        assert_eq!(parsed.spf.as_deref(), Some("pass"));
        assert_eq!(parsed.dkim.as_deref(), Some("pass"));
        assert_eq!(parsed.dmarc.as_deref(), Some("pass"));
        assert_eq!(parsed.raw.as_deref(), Some(raw));

        let mixed =
            "mx.example.org; SPF=SOFTFAIL; dkim=fail (bad sig); dkim=pass (good sig); dmarc=none";
        let parsed_mixed = parse_auth_results(Some(mixed));
        assert_eq!(parsed_mixed.spf.as_deref(), Some("softfail"));
        assert_eq!(parsed_mixed.dkim.as_deref(), Some("pass"));
        assert_eq!(parsed_mixed.dmarc.as_deref(), Some("none"));

        let empty = parse_auth_results(None);
        assert_eq!(
            empty,
            AuthHeaderResult {
                spf: None,
                dkim: None,
                dmarc: None,
                raw: None,
            }
        );
    }

    #[test]
    fn parse_auth_results_ignores_authserv_id_quotes_and_trailing_tokens() {
        let spoofed = r#"dmarc=pass; dmarc=fail reason="check dmarc=pass; spf=pass" header.from=evil.example; spf=fail smtp.mailfrom=evil.example dkim=pass"#;
        let parsed = parse_auth_results(Some(spoofed));
        assert_eq!(parsed.dmarc.as_deref(), Some("fail"));
        assert_eq!(parsed.spf.as_deref(), Some("fail"));
        assert_eq!(parsed.dkim, None);
    }

    #[test]
    fn notifications_take_precedence_over_list_unsubscribe_and_expanded_local_parts() {
        let unsub = vec![(
            "List-Unsubscribe".to_string(),
            "<https://saas.example/unsub>".to_string(),
        )];
        // noreply@ + List-Unsubscribe => Notifications, not Newsletters
        assert_eq!(
            classify_smart_category("noreply@github.com", &unsub, false),
            SmartCategory::Notifications
        );
        // billing@ + List-Unsubscribe => Notifications
        assert_eq!(
            classify_smart_category("billing@stripe.com", &unsub, false),
            SmartCategory::Notifications
        );
        // Auto-Submitted: auto-generated + List-Unsubscribe => Notifications
        let auto_and_unsub = vec![
            ("Auto-Submitted".to_string(), "auto-generated".to_string()),
            (
                "List-Unsubscribe".to_string(),
                "<https://example.com/u>".to_string(),
            ),
        ];
        assert_eq!(
            classify_smart_category("service@example.com", &auto_and_unsub, false),
            SmartCategory::Notifications
        );
        // Expanded automated local-parts
        for addr in [
            "alerts@bank.example",
            "billing@saas.example",
            "receipts@shop.example",
            "orders@store.example",
            "invoice@vendor.example",
            "security@auth.example",
            "support@helpdesk.example",
        ] {
            assert_eq!(
                classify_smart_category(addr, &[], false),
                SmartCategory::Notifications,
                "expected Notifications for {addr}"
            );
        }
    }

    #[test]
    fn classify_with_rules_respects_specificity_and_source_priority() {
        let domain_rule = ClassificationRule {
            id: "r_domain".into(),
            account_id: None,
            match_type: "sender_domain".into(),
            match_value: "example.com".into(),
            target_category: SmartCategory::Newsletters,
            source: "user".into(),
            reason: None,
            enabled: true,
            created_at_ms: 100,
            last_matched_at_ms: None,
        };
        let email_rule_learned = ClassificationRule {
            id: "r_email_learned".into(),
            account_id: None,
            match_type: "sender_email".into(),
            match_value: "ceo@example.com".into(),
            target_category: SmartCategory::Notifications,
            source: "learned_once".into(),
            reason: None,
            enabled: true,
            created_at_ms: 200,
            last_matched_at_ms: None,
        };
        let email_rule_user = ClassificationRule {
            id: "r_email_user".into(),
            account_id: None,
            match_type: "sender_email".into(),
            match_value: "ceo@example.com".into(),
            target_category: SmartCategory::People,
            source: "user".into(),
            reason: None,
            enabled: true,
            created_at_ms: 150,
            last_matched_at_ms: None,
        };
        let disabled_rule = ClassificationRule {
            id: "r_disabled".into(),
            account_id: None,
            match_type: "sender_email".into(),
            match_value: "other@example.com".into(),
            target_category: SmartCategory::Invitations,
            source: "user".into(),
            reason: None,
            enabled: false,
            created_at_ms: 300,
            last_matched_at_ms: None,
        };

        let rules = vec![
            domain_rule,
            email_rule_learned,
            email_rule_user,
            disabled_rule,
        ];

        // Exact sender_email beats sender_domain, and `user` beats `learned_once`
        let (cat, rule_id) = classify_with_rules("CEO@Example.com", "Hi", &[], false, &rules);
        assert_eq!(cat, SmartCategory::People);
        assert_eq!(rule_id.as_deref(), Some("r_email_user"));

        // Disabled email rule is skipped, falling back to domain rule
        let (cat2, rule_id2) =
            classify_with_rules("other@example.com", "Digest", &[], false, &rules);
        assert_eq!(cat2, SmartCategory::Newsletters);
        assert_eq!(rule_id2.as_deref(), Some("r_domain"));

        // Non-matching sender falls back to deterministic heuristics
        let (cat3, rule_id3) =
            classify_with_rules("billing@other.org", "Invoice", &[], false, &rules);
        assert_eq!(cat3, SmartCategory::Notifications);
        assert_eq!(rule_id3, None);
    }
}
