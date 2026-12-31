//! "Write like me" voice sampler: selects and summarizes the user's own recent
//! sent emails into a bounded, prompt-injection-resistant style block.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use crate::mail::ai_actions::{message_plain_body, strip_invisible_unicode};
use crate::mail::db::MailDb;
use crate::mail::quoted;
use crate::mail::types::EmailAddress;

const MAX_SENT_FETCH: u32 = 150;
const MIN_VOICE_EXAMPLES: usize = 3;
const MAX_SAME_RECIPIENT: usize = 5;
const MAX_TOTAL_EXAMPLES: usize = 10;
const MAX_EXAMPLE_CHARS: usize = 900;
const MAX_TOTAL_CHARS: usize = 6_000;
const TOP_OWN_WORDS_LIMIT: usize = 150;

/// Sampled voice profile derived from the user's own local sent messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceSample {
    pub count: usize,
    pub examples_block: String,
    pub habits_block: String,
    pub always_greets: bool,
}

struct SentCandidate {
    body: String,
    to_emails: HashSet<String>,
}

/// Samples up to 10 cleaned sent-mail examples and computes quantitative style
/// habits. Returns `None` if fewer than 3 usable examples survive filtering.
pub fn sample_voice(
    db: &MailDb,
    account_id: &str,
    to_recipients: &[String],
    own_words: &str,
    received_text: &str,
    include_length_habits: bool,
) -> Option<VoiceSample> {
    let identities = db.list_identities(account_id).ok().unwrap_or_default();
    let mut own_emails: HashSet<String> = identities
        .iter()
        .map(|i| i.email.trim().to_ascii_lowercase())
        .filter(|e| !e.is_empty())
        .collect();
    if own_emails.is_empty() {
        if let Ok(Some(acc)) = db.get_account(account_id) {
            let email = acc.email.trim().to_ascii_lowercase();
            if !email.is_empty() {
                own_emails.insert(email);
            }
        }
    }

    let mut known_signatures: Vec<String> = identities
        .iter()
        .map(|i| i.text_signature.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if let Ok(settings) = db.get_settings() {
        for sig in settings.signatures {
            let trimmed = sig.body.trim();
            if !trimmed.is_empty() && !known_signatures.iter().any(|k| k == trimmed) {
                known_signatures.push(trimmed.to_string());
            }
        }
    }

    let excluded_mailboxes: HashSet<String> = db
        .list_mailboxes(account_id)
        .ok()
        .unwrap_or_default()
        .into_iter()
        .filter(|mb| {
            mb.role.as_deref().is_some_and(|r| {
                r.eq_ignore_ascii_case("trash")
                    || r.eq_ignore_ascii_case("junk")
                    || r.eq_ignore_ascii_case("drafts")
            })
        })
        .map(|mb| mb.id)
        .collect();

    let messages = db
        .list_recent_sent_messages(account_id, MAX_SENT_FETCH)
        .ok()?;

    let mut raw_candidates: Vec<(String, HashSet<String>)> = Vec::new();
    for msg in messages {
        if msg.is_draft || msg.is_junk {
            continue;
        }
        if msg
            .mailbox_ids
            .iter()
            .any(|id| excluded_mailboxes.contains(id))
        {
            continue;
        }
        if !own_emails.is_empty() && !sender_matches_own(&msg.from, &own_emails) {
            continue;
        }

        let plain = message_plain_body(&msg);
        if quoted::is_forward(&plain) {
            continue;
        }

        let step1 = quoted::strip_quoted_history(&plain);
        let step2 = quoted::strip_signatures(&step1, &known_signatures);
        let step3 = strip_invisible_unicode(&step2);
        let step4 = quoted::mask_urls_and_emails(&step3);
        let cleaned = step4.trim().to_string();
        if cleaned.is_empty() {
            continue;
        }

        let to_set: HashSet<String> = msg
            .to
            .iter()
            .map(|a| a.email.trim().to_ascii_lowercase())
            .filter(|e| !e.is_empty())
            .collect();
        raw_candidates.push((cleaned, to_set));
    }

    let mut bodies: Vec<String> = raw_candidates.iter().map(|(b, _)| b.clone()).collect();
    quoted::strip_repeated_footers(&mut bodies);

    let mut seen_bodies: HashSet<String> = HashSet::new();
    let mut candidates: Vec<SentCandidate> = Vec::new();
    for (body, (_, to_emails)) in bodies.into_iter().zip(raw_candidates) {
        let trimmed = body.trim().to_string();
        if word_count(&trimmed) < 2 {
            continue;
        }
        if !seen_bodies.insert(trimmed.clone()) {
            continue;
        }
        candidates.push(SentCandidate {
            body: trimmed,
            to_emails,
        });
    }

    if candidates.len() < MIN_VOICE_EXAMPLES {
        return None;
    }

    let target_recipients: HashSet<String> = to_recipients
        .iter()
        .map(|r| r.trim().to_ascii_lowercase())
        .filter(|r| !r.is_empty())
        .collect();

    let mut same: Vec<SentCandidate> = Vec::new();
    let mut others: Vec<SentCandidate> = Vec::new();
    for cand in candidates {
        let matches_recipient = !target_recipients.is_empty()
            && cand
                .to_emails
                .iter()
                .any(|addr| target_recipients.contains(addr));
        if matches_recipient {
            same.push(cand);
        } else {
            others.push(cand);
        }
    }

    let query_words = build_in_their_language(&same, &others, own_words, received_text);

    // Rank `others` by overlap with `query_words` (stable: preserves recency on ties).
    let mut scored_others: Vec<(usize, usize, SentCandidate)> = others
        .into_iter()
        .enumerate()
        .map(|(idx, cand)| {
            let score = overlap_score(&cand.body, &query_words);
            (score, idx, cand)
        })
        .collect();
    scored_others.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let mut selected: Vec<String> = Vec::with_capacity(MAX_TOTAL_EXAMPLES);
    let mut total_chars = 0usize;

    let mut push_bounded = |body: &str| {
        if selected.len() >= MAX_TOTAL_EXAMPLES {
            return;
        }
        let truncated = truncate_chars(body, MAX_EXAMPLE_CHARS);
        let len = truncated.chars().count();
        if total_chars + len > MAX_TOTAL_CHARS {
            let remaining = MAX_TOTAL_CHARS.saturating_sub(total_chars);
            if remaining < 40 {
                return;
            }
            let clipped = truncate_chars(&truncated, remaining);
            total_chars += clipped.chars().count();
            selected.push(clipped);
            return;
        }
        total_chars += len;
        selected.push(truncated);
    };

    for cand in same.into_iter().take(MAX_SAME_RECIPIENT) {
        push_bounded(&cand.body);
    }
    for (_, _, cand) in scored_others {
        push_bounded(&cand.body);
    }

    if selected.len() < MIN_VOICE_EXAMPLES {
        return None;
    }

    let mut examples_block = String::new();
    for (idx, body) in selected.iter().enumerate() {
        if idx > 0 {
            examples_block.push_str("\n\n");
        }
        let _ = write!(examples_block, "Example {}:\n{}", idx + 1, body);
    }

    let (habits_block, always_greets) = compute_habits(&selected, include_length_habits);

    Some(VoiceSample {
        count: selected.len(),
        examples_block,
        habits_block,
        always_greets,
    })
}

fn sender_matches_own(from: &[EmailAddress], own_emails: &HashSet<String>) -> bool {
    from.iter()
        .any(|addr| own_emails.contains(&addr.email.trim().to_ascii_lowercase()))
}

fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

fn tokenize_words(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 2)
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Builds the prompt-injection-resistant vocabulary: top 150 words appearing in
/// `>= 2` of the user's own sent emails, intersected with `received_text`,
/// unioned with `own_words`.
fn build_in_their_language(
    same: &[SentCandidate],
    others: &[SentCandidate],
    own_words: &str,
    received_text: &str,
) -> HashSet<String> {
    let mut doc_freq: HashMap<String, usize> = HashMap::new();
    for cand in same.iter().chain(others.iter()) {
        for word in tokenize_words(&cand.body) {
            *doc_freq.entry(word).or_insert(0) += 1;
        }
    }

    let mut frequent: Vec<(String, usize)> = doc_freq
        .into_iter()
        .filter(|(_, count)| *count >= 2)
        .collect();
    frequent.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    frequent.truncate(TOP_OWN_WORDS_LIMIT);

    let own_vocab: HashSet<String> = frequent.into_iter().map(|(w, _)| w).collect();
    let received_vocab = tokenize_words(received_text);

    let mut result: HashSet<String> = own_vocab.intersection(&received_vocab).cloned().collect();
    result.extend(tokenize_words(own_words));
    result
}

fn overlap_score(body: &str, query_words: &HashSet<String>) -> usize {
    if query_words.is_empty() {
        return 0;
    }
    tokenize_words(body).intersection(query_words).count()
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    const ELLIPSIS: &str = " […]";
    let keep = max_chars.saturating_sub(ELLIPSIS.chars().count());
    let prefix: String = text.chars().take(keep).collect();
    format!("{}{}", prefix.trim_end(), ELLIPSIS)
}

fn detect_greeting(body: &str) -> Option<String> {
    let first = body.lines().find(|l| !l.trim().is_empty())?.trim();
    if first.chars().count() > 40 {
        return None;
    }
    let lower = first.to_ascii_lowercase();
    let starts_greeting = [
        "hi",
        "hey",
        "hello",
        "dear",
        "good morning",
        "good afternoon",
        "good evening",
        "yo",
        "morning",
        "greetings",
    ]
    .iter()
    .any(|prefix| {
        lower == *prefix
            || lower.starts_with(&format!("{prefix} "))
            || lower.starts_with(&format!("{prefix},"))
            || lower.starts_with(&format!("{prefix}!"))
    });
    if starts_greeting {
        Some(first.to_string())
    } else {
        None
    }
}

fn detect_signoff(body: &str) -> Option<String> {
    let non_empty: Vec<&str> = body
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if non_empty.len() < 2 {
        return None;
    }
    // Check last line or second-to-last line (when followed by sender's name).
    for candidate in non_empty.iter().rev().take(2) {
        if candidate.chars().count() > 40 {
            continue;
        }
        let lower = candidate
            .trim_end_matches([',', '!', '.'])
            .to_ascii_lowercase();
        let matches_signoff = matches!(
            lower.as_str(),
            "best"
                | "best regards"
                | "kind regards"
                | "warm regards"
                | "regards"
                | "thanks"
                | "thank you"
                | "many thanks"
                | "cheers"
                | "sincerely"
                | "warmly"
                | "all the best"
                | "talk soon"
                | "take care"
                | "yours"
        );
        if matches_signoff {
            return Some((*candidate).to_string());
        }
    }
    None
}

fn compute_habits(examples: &[String], include_length_habits: bool) -> (String, bool) {
    let mut lines: Vec<String> = Vec::new();

    if include_length_habits {
        let mut counts: Vec<usize> = examples.iter().map(|b| word_count(b)).collect();
        counts.sort_unstable();
        let n = counts.len();
        let q1 = counts[n / 4];
        let q3 = counts[((3 * n) / 4).min(n - 1)];
        let max_w = *counts.last().unwrap_or(&0);
        lines.push(format!(
            "- Typical email length: {q1}–{q3} words (longest observed: {max_w} words)."
        ));
    }

    let lowercase_starts = examples
        .iter()
        .filter(|b| {
            b.chars()
                .find(|c| c.is_alphabetic())
                .is_some_and(char::is_lowercase)
        })
        .count();
    if lowercase_starts * 10 >= examples.len() * 3 {
        lines.push(format!(
            "- Frequently starts messages in lowercase ({lowercase_starts}/{} examples).",
            examples.len()
        ));
    }

    let mut greetings: BTreeSet<String> = BTreeSet::new();
    let mut no_greeting_count = 0usize;
    for ex in examples {
        if let Some(g) = detect_greeting(ex) {
            greetings.insert(g);
        } else {
            no_greeting_count += 1;
        }
    }
    let always_greets = no_greeting_count == 0 && !greetings.is_empty();
    if !greetings.is_empty() || no_greeting_count > 0 {
        let list: Vec<&str> = greetings.iter().map(String::as_str).collect();
        if list.is_empty() {
            lines.push(format!(
                "- Greetings: none used ({no_greeting_count}/{} examples start directly).",
                examples.len()
            ));
        } else {
            lines.push(format!(
                "- Greetings observed: {} ({no_greeting_count}/{} examples omit a greeting).",
                list.join(", "),
                examples.len()
            ));
        }
    }

    let mut signoffs: BTreeSet<String> = BTreeSet::new();
    let mut no_signoff_count = 0usize;
    for ex in examples {
        if let Some(s) = detect_signoff(ex) {
            signoffs.insert(s);
        } else {
            no_signoff_count += 1;
        }
    }
    if !signoffs.is_empty() || no_signoff_count > 0 {
        let list: Vec<&str> = signoffs.iter().map(String::as_str).collect();
        if list.is_empty() {
            lines.push(format!(
                "- Sign-offs: none used ({no_signoff_count}/{} examples end without a sign-off).",
                examples.len()
            ));
        } else {
            lines.push(format!(
                "- Sign-offs observed: {} ({no_signoff_count}/{} examples omit a sign-off).",
                list.join(", "),
                examples.len()
            ));
        }
    }

    if examples.iter().all(|b| !b.contains('!')) {
        lines.push("- Punctuation: avoids exclamation marks (0 examples use '!').".to_string());
    }

    (lines.join("\n"), always_greets)
}
