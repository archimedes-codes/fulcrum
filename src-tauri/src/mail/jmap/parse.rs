//! JSON → domain DTO parsing for JMAP `Mailbox`, `Identity`, and `Email`.

use chrono::DateTime;
use serde_json::{json, Value};

use crate::mail::error::MailError;
use crate::mail::types::{EmailAddress, MailAttachment, MailIdentity, Mailbox, RawMailMessage};

const HDR_AUTH: &str = "header:Authentication-Results:asText";
/// The URLs form, NOT Text — and this is a correctness constraint, not a style
/// choice. RFC 8621 §4.1.2.2 allows the Text form only for Subject, Comments,
/// Keywords, List-Id, and any header NOT defined in RFC 5322 or RFC 2369;
/// `List-Unsubscribe` IS defined in RFC 2369 §3.2, so `:asText` is a FORBIDDEN
/// form, and §4.2 requires the server to reject the entire `Email/get` with
/// `invalidArguments`. Requesting it once broke every mail sync against a
/// spec-conformant server (Fastmail), which is why the form is named here and the
/// rule is asserted by `email_properties_requests_no_header_form_the_spec_forbids`.
/// §4.1.2.7 lists `List-Unsubscribe` under the URLs form, whose type is
/// `String[]|null` — hence [`url_list`] at the read site.
const HDR_UNSUB: &str = "header:List-Unsubscribe:asURLs";
const HDR_LIST_ID: &str = "header:List-Id:asText";
const HDR_PRECEDENCE: &str = "header:Precedence:asText";
const HDR_AUTO: &str = "header:Auto-Submitted:asText";

/// `properties` for a full `Email/get`.
pub fn email_properties() -> Value {
    json!([
        "id",
        "threadId",
        "mailboxIds",
        "keywords",
        "from",
        "to",
        "cc",
        "bcc",
        "replyTo",
        "subject",
        "receivedAt",
        "sentAt",
        "preview",
        "messageId",
        "inReplyTo",
        "references",
        "bodyValues",
        "textBody",
        "htmlBody",
        "attachments",
        HDR_AUTH,
        HDR_UNSUB,
        HDR_LIST_ID,
        HDR_PRECEDENCE,
        HDR_AUTO
    ])
}

fn s(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

fn parse_ms(v: &Value) -> Option<i64> {
    v.as_str()
        .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
        .map(|d| d.timestamp_millis())
}

fn addrs(v: &Value) -> Vec<EmailAddress> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    Some(EmailAddress {
                        name: s(&x["name"]).filter(|n| !n.is_empty()),
                        email: s(&x["email"])?,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().filter_map(s).collect())
        .unwrap_or_default()
}

/// A JMAP URLs-form header (`String[]|null`, RFC 8621 §4.1.2.7) joined into the
/// single `String` the mail schema stores.
///
/// `null` and an EMPTY array both become `None`: an absent header must not be
/// indistinguishable from a present-but-empty one, because
/// `classify::has_non_empty_header` treats any value as "this is list mail" and
/// an empty string would misclassify every message that lacks the header.
///
/// Joining with ", " is lossless enough for both consumers: the classifier tests
/// only presence, and the detail view shows the user every unsubscribe target.
fn url_list(v: &Value) -> Option<String> {
    let joined = strings(v).join(", ");
    (!joined.is_empty()).then_some(joined)
}

fn keyword(v: &Value, k: &str) -> bool {
    v["keywords"][k].as_bool().unwrap_or(false)
}

/// Concatenate the `bodyValues` of the parts whose type is `want`.
fn body(v: &Value, parts: &str, want: &str) -> Option<String> {
    let mut out = String::new();
    let mut any = false;
    for p in v[parts].as_array()? {
        if !p["type"]
            .as_str()
            .is_some_and(|t| t.eq_ignore_ascii_case(want))
        {
            continue;
        }
        if let Some(t) = p["partId"]
            .as_str()
            .and_then(|id| v["bodyValues"][id]["value"].as_str())
        {
            out.push_str(t);
            any = true;
        }
    }
    any.then_some(out)
}

pub fn parse_mailbox(v: &Value, account_id: &str) -> Option<Mailbox> {
    let n = |k: &str| v[k].as_u64().unwrap_or(0);
    Some(Mailbox {
        id: s(&v["id"])?,
        account_id: account_id.to_string(),
        name: s(&v["name"]).unwrap_or_default(),
        parent_id: s(&v["parentId"]),
        role: s(&v["role"]),
        sort_order: v["sortOrder"].as_i64().unwrap_or(0),
        total_emails: n("totalEmails"),
        unread_emails: n("unreadEmails"),
        total_threads: n("totalThreads"),
        unread_threads: n("unreadThreads"),
    })
}

pub fn parse_identity(v: &Value, account_id: &str) -> Option<MailIdentity> {
    Some(MailIdentity {
        id: s(&v["id"])?,
        account_id: account_id.to_string(),
        name: s(&v["name"]).unwrap_or_default(),
        email: s(&v["email"])?,
        reply_to: addrs(&v["replyTo"]),
        text_signature: s(&v["textSignature"]).unwrap_or_default(),
        html_signature: s(&v["htmlSignature"]).unwrap_or_default(),
        may_delete: v["mayDelete"].as_bool().unwrap_or(false),
    })
}

pub fn parse_email(v: &Value) -> Result<RawMailMessage, MailError> {
    let bad = |f: &str| MailError::Protocol(format!("email lacks {f}"));
    let attachments = v["attachments"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    Some(MailAttachment {
                        blob_id: s(&p["blobId"])?,
                        part_id: s(&p["partId"]),
                        name: s(&p["name"]),
                        mime_type: s(&p["type"])
                            .unwrap_or_else(|| "application/octet-stream".into()),
                        size: p["size"].as_u64().unwrap_or(0),
                        cid: s(&p["cid"]),
                        is_inline: p["disposition"].as_str() == Some("inline"),
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let has_calendar_part = ["textBody", "htmlBody", "attachments"].iter().any(|k| {
        v[*k].as_array().is_some_and(|a| {
            a.iter().any(|p| {
                p["type"]
                    .as_str()
                    .is_some_and(|t| t.eq_ignore_ascii_case("text/calendar"))
            })
        })
    });
    Ok(RawMailMessage {
        id: s(&v["id"]).ok_or_else(|| bad("id"))?,
        thread_id: s(&v["threadId"]).ok_or_else(|| bad("threadId"))?,
        mailbox_ids: v["mailboxIds"]
            .as_object()
            .map(|m| {
                m.iter()
                    .filter(|(_, val)| val.as_bool().unwrap_or(false))
                    .map(|(k, _)| k.clone())
                    .collect()
            })
            .unwrap_or_default(),
        from: addrs(&v["from"]),
        to: addrs(&v["to"]),
        cc: addrs(&v["cc"]),
        bcc: addrs(&v["bcc"]),
        reply_to: addrs(&v["replyTo"]),
        subject: s(&v["subject"]).unwrap_or_default(),
        received_at: parse_ms(&v["receivedAt"]).ok_or_else(|| bad("receivedAt"))?,
        sent_at: parse_ms(&v["sentAt"]),
        preview: s(&v["preview"]).unwrap_or_default(),
        text_body: body(v, "textBody", "text/plain"),
        html_body_raw: body(v, "htmlBody", "text/html"),
        is_seen: keyword(v, "$seen"),
        is_flagged: keyword(v, "$flagged"),
        is_draft: keyword(v, "$draft"),
        is_junk: keyword(v, "$junk"),
        auth_results_header: s(&v[HDR_AUTH]),
        list_unsubscribe: url_list(&v[HDR_UNSUB]),
        list_id: s(&v[HDR_LIST_ID]),
        precedence: s(&v[HDR_PRECEDENCE]),
        auto_submitted: s(&v[HDR_AUTO]),
        message_id: strings(&v["messageId"]).into_iter().next(),
        in_reply_to: strings(&v["inReplyTo"]),
        references: strings(&v["references"]),
        has_calendar_part,
        attachments,
    })
}

pub fn parse_emails(list: &Value) -> Result<Vec<RawMailMessage>, MailError> {
    list.as_array()
        .map(|a| a.iter().map(parse_email).collect())
        .unwrap_or(Ok(vec![]))
}

/// `[(threadId, [emailId…])]` from a `Thread/get` `list`.
pub fn parse_threads(list: &Value) -> Vec<(String, Vec<String>)> {
    list.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|t| Some((s(&t["id"])?, strings(&t["emailIds"]))))
                .collect()
        })
        .unwrap_or_default()
}

pub fn string_list(v: &Value) -> Vec<String> {
    strings(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `properties` list naming a header form the server forbids does not
    /// degrade that one property — RFC 8621 §4.2: "Attempting to fetch a form
    /// that is forbidden … MUST result in the method call being rejected with an
    /// `invalidArguments` error." The whole `Email/get` fails, so one bad property
    /// string silently breaks every mail sync.
    ///
    /// §4.1.2.2 restricts the Text form to Subject, Comments, Keywords, List-Id,
    /// and any header NOT defined in RFC 5322 or RFC 2369. `List-Unsubscribe` IS
    /// defined in RFC 2369 §3.2, so its only legal parsed form is URLs
    /// (§4.1.2.7, which lists it by name). This guard is the whole reason that
    /// constraint is written down here rather than discovered in production.
    #[test]
    fn email_properties_requests_no_header_form_the_spec_forbids() {
        let props: Vec<String> = email_properties()
            .as_array()
            .expect("properties is an array")
            .iter()
            .map(|v| v.as_str().expect("strings").to_string())
            .collect();

        for p in &props {
            let lower = p.to_ascii_lowercase();
            if !lower.starts_with("header:") {
                continue;
            }
            let name = lower
                .trim_start_matches("header:")
                .split(':')
                .next()
                .unwrap_or("")
                .to_string();
            let is_text = lower.ends_with(":astext");
            let text_allowed = matches!(
                name.as_str(),
                "subject" | "comments" | "keywords" | "list-id"
            ) || matches!(
                name.as_str(),
                // Defined in RFC 8601 / RFC 3834 — NOT RFC 5322 or RFC 2369, so
                // the Text form is legal for these.
                "authentication-results" | "auto-submitted" | "precedence"
            );
            assert!(
                !is_text || text_allowed,
                "`{p}` uses the Text form on a header the spec forbids it for \
                 (RFC 8621 §4.1.2.2); the server rejects the whole Email/get \
                 with invalidArguments"
            );
        }

        assert!(
            props.contains(&"header:List-Unsubscribe:asURLs".to_string()),
            "List-Unsubscribe must be fetched in the URLs form, which §4.1.2.7 \
             lists it under: {props:?}"
        );
    }

    /// The consequence of the form change: `:asURLs` is typed `String[]|null`,
    /// not `String|null`. Reading it with the plain string helper yields `None`
    /// for every mailing-list message, which silently disables the bulk-mail
    /// classifier — so the parse must join the array.
    #[test]
    fn parse_email_reads_list_unsubscribe_from_the_urls_array() {
        let mut mail = json!({
            "id": "e1", "threadId": "t1", "mailboxIds": {"inbox": true},
            "keywords": {}, "receivedAt": "2024-01-02T03:04:05Z",
            "header:List-Unsubscribe:asURLs": [
                "mailto:unsub@example.com", "https://example.com/unsub"
            ],
        });
        let parsed = parse_email(&mail).expect("parses");
        assert_eq!(
            parsed.list_unsubscribe.as_deref(),
            Some("mailto:unsub@example.com, https://example.com/unsub"),
            "both URLs must survive; the classifier only tests presence, and the \
             detail view shows the user every unsubscribe target"
        );

        // A null (the spec's "no such header" shape) must stay None, not become
        // an empty string that would classify every ordinary message as bulk.
        mail["header:List-Unsubscribe:asURLs"] = Value::Null;
        assert_eq!(
            parse_email(&mail).expect("parses").list_unsubscribe,
            None,
            "a null URLs form must parse to None"
        );

        mail["header:List-Unsubscribe:asURLs"] = json!([]);
        assert_eq!(
            parse_email(&mail).expect("parses").list_unsubscribe,
            None,
            "an empty URL list must not read as an unsubscribe header"
        );
    }

    /// The `$junk` keyword is read off the wire by exact key, so the CASING is
    /// load-bearing. The IANA `imap-jmap-keywords` registry capitalises it
    /// `$Junk`, but RFC 8621 §4.1.1 requires servers to return keywords
    /// lowercase, and JSON object keys are case sensitive — so "correcting"
    /// this spelling to the registry's would silently make every message parse
    /// as not-junk, forever. Do not fix the casing. The WRITE side carries the
    /// matching note at `MailMutation::Junk`'s `let (set_kw, clear_kw)` binding
    /// in `jmap/mutate.rs` — the two comments point at each other.
    #[test]
    fn parse_email_reads_the_junk_keyword_lowercase_as_the_wire_sends_it() {
        let mut mail = json!({
            "id": "e1", "threadId": "t1", "mailboxIds": {"inbox": true},
            "keywords": {"$junk": true}, "receivedAt": "2024-01-02T03:04:05Z",
        });
        assert!(
            parse_email(&mail).expect("parses").is_junk,
            "`$junk` in `keywords` must read as junk: RFC 8621 §4.1.1 has the \
             server return keywords lowercase, and JSON keys are case sensitive"
        );

        // The negative half: a message carrying some OTHER keyword is not junk.
        // Without it, a hardcoded `true` — or a key that matches nothing —
        // would pass and this pin would prove nothing.
        mail["keywords"] = json!({"$seen": true});
        assert!(
            !parse_email(&mail).expect("parses").is_junk,
            "a `$seen`-only message must not read as junk"
        );
    }
}
