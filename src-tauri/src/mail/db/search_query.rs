//! Structured mail search query parser for local SQLite FTS5 + `mail_threads` filtering.
//!
//! Supports:
//! - `from:<term>` / `from:"quoted name"` → FTS5 `sender:` column
//! - `subject:<term>` / `subject:"quoted phrase"` → FTS5 `subject:` column
//! - `in:<mailbox_or_label>` / `in:"School Messages"` → mailbox/label name or role filter
//! - `has:attachment` / `has:attachments` → `mail_threads.has_attachments = 1`
//! - `is:unread` / `is:read` → `mail_threads.unread_count > 0` / `= 0`
//! - `is:starred` / `is:flagged` → `mail_threads.is_flagged = 1`
//! - `after:<date>` / `before:<date>` → `2026`, `2026-03-15`, or `March 2026` / `Mar 2026`
//! - `-word` → exclusion (`NOT` in FTS5)
//! - `a OR b` → disjunction (`OR` in FTS5)

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedMailQuery {
    /// Positive FTS5 `MATCH` expression (including `NOT <neg>` when positive terms exist).
    pub fts_match: Option<String>,
    /// Standalone negated FTS5 `MATCH` expression used when there are NO positive FTS terms
    /// (e.g. `is:unread -newsletter`).
    pub fts_exclude: Option<String>,
    /// Mailbox or label names / roles requested via `in:...` (lowercased).
    pub in_mailboxes: Vec<String>,
    pub has_attachment: bool,
    /// `Some(true)` for `is:unread`, `Some(false)` for `is:read`.
    pub is_unread: Option<bool>,
    pub is_starred: bool,
    /// Inclusive lower bound on `mail_threads.last_received_at` (UTC ms).
    pub after_ms: Option<i64>,
    /// Exclusive upper bound on `mail_threads.last_received_at` (UTC ms).
    pub before_ms: Option<i64>,
}

impl ParsedMailQuery {
    /// Returns `true` when the query contains neither FTS clauses nor any structured filter.
    pub fn is_empty(&self) -> bool {
        self.fts_match.is_none()
            && self.fts_exclude.is_none()
            && self.in_mailboxes.is_empty()
            && !self.has_attachment
            && self.is_unread.is_none()
            && !self.is_starred
            && self.after_ms.is_none()
            && self.before_ms.is_none()
    }
}

#[derive(Debug, Clone)]
enum RawToken {
    Word(String),
    Quoted(String),
}

fn tokenize(raw: &str) -> Vec<RawToken> {
    let mut tokens = Vec::new();
    let mut chars = raw.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        if ch == '"' {
            chars.next();
            let mut buf = String::new();
            for c in chars.by_ref() {
                if c == '"' {
                    break;
                }
                if !c.is_control() {
                    buf.push(c);
                }
            }
            if !buf.trim().is_empty() {
                tokens.push(RawToken::Quoted(buf));
            }
            continue;
        }
        // Read word; if a prefix like `from:"Alice Smith"` contains a quote,
        // attach the quoted tail to the same word token.
        let mut buf = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() {
                break;
            }
            if c == '"' {
                chars.next();
                for qc in chars.by_ref() {
                    if qc == '"' {
                        break;
                    }
                    if !qc.is_control() {
                        buf.push(qc);
                    }
                }
                break;
            }
            if !c.is_control() {
                buf.push(c);
            }
            chars.next();
        }
        if !buf.is_empty() {
            tokens.push(RawToken::Word(buf));
        }
    }
    tokens
}

fn sanitize_fts_atom(s: &str) -> Option<String> {
    let cleaned: String = s.chars().filter(|c| *c != '"' && !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn format_fts_term(column: Option<&str>, value: &str) -> Option<String> {
    let atom = sanitize_fts_atom(value)?;
    let quoted = format!("\"{atom}\"*");
    match column {
        Some(col) => Some(format!("{col}:{quoted}")),
        None => Some(quoted),
    }
}

fn parse_month_name(s: &str) -> Option<u32> {
    match s.to_ascii_lowercase().as_str() {
        "jan" | "january" => Some(1),
        "feb" | "february" => Some(2),
        "mar" | "march" => Some(3),
        "apr" | "april" => Some(4),
        "may" => Some(5),
        "jun" | "june" => Some(6),
        "jul" | "july" => Some(7),
        "aug" | "august" => Some(8),
        "sep" | "sept" | "september" => Some(9),
        "oct" | "october" => Some(10),
        "nov" | "november" => Some(11),
        "dec" | "december" => Some(12),
        _ => None,
    }
}

/// Howard Hinnant's civil-from/to-days algorithm (UTC midnight epoch ms).
fn ymd_to_utc_ms(year: i32, month: u32, day: u32) -> Option<i64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = i64::from(year) - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400_000)
}

/// Parses `YYYY`, `YYYY-MM-DD`, `YYYY-MM`, or `Month YYYY` into UTC midnight epoch ms.
fn parse_date_ms(spec: &str) -> Option<i64> {
    let trimmed = spec.trim();
    if trimmed.len() == 4 && trimmed.chars().all(|c| c.is_ascii_digit()) {
        let year: i32 = trimmed.parse().ok()?;
        return ymd_to_utc_ms(year, 1, 1);
    }
    let dash_parts: Vec<&str> = trimmed.split('-').collect();
    if dash_parts.len() == 3 {
        let year: i32 = dash_parts[0].parse().ok()?;
        let month: u32 = dash_parts[1].parse().ok()?;
        let day: u32 = dash_parts[2].parse().ok()?;
        return ymd_to_utc_ms(year, month, day);
    }
    if dash_parts.len() == 2 {
        let year: i32 = dash_parts[0].parse().ok()?;
        let month: u32 = dash_parts[1].parse().ok()?;
        return ymd_to_utc_ms(year, month, 1);
    }
    let space_parts: Vec<&str> = trimmed.split_whitespace().collect();
    if space_parts.len() == 2 {
        if let (Some(month), Ok(year)) = (
            parse_month_name(space_parts[0]),
            space_parts[1].parse::<i32>(),
        ) {
            return ymd_to_utc_ms(year, month, 1);
        }
    }
    None
}

pub fn parse_mail_query(raw: &str) -> ParsedMailQuery {
    let tokens = tokenize(raw);
    let mut parsed = ParsedMailQuery::default();

    // Positive FTS expression pieces: either an atom or "OR".
    let mut pos_parts: Vec<String> = Vec::new();
    let mut neg_terms: Vec<String> = Vec::new();
    let mut pending_or = false;

    let mut idx = 0;
    while idx < tokens.len() {
        let tok = &tokens[idx];
        idx += 1;

        match tok {
            RawToken::Quoted(phrase) => {
                if let Some(term) = format_fts_term(None, phrase) {
                    if pending_or && !pos_parts.is_empty() {
                        pos_parts.push("OR".to_string());
                    }
                    pending_or = false;
                    pos_parts.push(term);
                }
            }
            RawToken::Word(word) => {
                if word == "OR" {
                    if !pos_parts.is_empty() {
                        pending_or = true;
                    }
                    continue;
                }

                // Negated term: `-word`, `-from:alice`, `-subject:promo`
                if let Some(rest) = word.strip_prefix('-') {
                    if rest.is_empty() {
                        continue;
                    }
                    if let Some((prefix, val)) = rest.split_once(':') {
                        let col = match prefix.to_ascii_lowercase().as_str() {
                            "from" => Some("sender"),
                            "subject" => Some("subject"),
                            _ => None,
                        };
                        if let Some(col) = col {
                            if let Some(t) = format_fts_term(Some(col), val) {
                                neg_terms.push(t);
                            }
                            continue;
                        }
                    }
                    if let Some(t) = format_fts_term(None, rest) {
                        neg_terms.push(t);
                    }
                    continue;
                }

                // Structured `key:value` operators
                if let Some((key, val)) = word.split_once(':') {
                    let key_lower = key.to_ascii_lowercase();
                    match key_lower.as_str() {
                        "from" => {
                            if let Some(t) = format_fts_term(Some("sender"), val) {
                                if pending_or && !pos_parts.is_empty() {
                                    pos_parts.push("OR".to_string());
                                }
                                pending_or = false;
                                pos_parts.push(t);
                            }
                            continue;
                        }
                        "subject" => {
                            if let Some(t) = format_fts_term(Some("subject"), val) {
                                if pending_or && !pos_parts.is_empty() {
                                    pos_parts.push("OR".to_string());
                                }
                                pending_or = false;
                                pos_parts.push(t);
                            }
                            continue;
                        }
                        "in" => {
                            let target = val.trim().to_ascii_lowercase();
                            if !target.is_empty() {
                                parsed.in_mailboxes.push(target);
                            }
                            continue;
                        }
                        "has" => {
                            match val.to_ascii_lowercase().as_str() {
                                "attachment" | "attachments" => {
                                    parsed.has_attachment = true;
                                }
                                _ => {}
                            }
                            continue;
                        }
                        "is" => {
                            match val.to_ascii_lowercase().as_str() {
                                "unread" => parsed.is_unread = Some(true),
                                "read" => parsed.is_unread = Some(false),
                                "starred" | "flagged" => parsed.is_starred = true,
                                _ => {}
                            }
                            continue;
                        }
                        "after" | "before" => {
                            // Support unquoted `after:March 2026` by peeking next 4-digit year.
                            let mut date_str = val.to_string();
                            if parse_month_name(&date_str).is_some() {
                                if let Some(RawToken::Word(next)) = tokens.get(idx) {
                                    if next.len() == 4 && next.chars().all(|c| c.is_ascii_digit()) {
                                        date_str = format!("{date_str} {next}");
                                        idx += 1;
                                    }
                                }
                            }
                            if let Some(ms) = parse_date_ms(&date_str) {
                                if key_lower == "after" {
                                    parsed.after_ms = Some(ms);
                                } else {
                                    parsed.before_ms = Some(ms);
                                }
                            }
                            continue;
                        }
                        _ => {}
                    }
                }

                if let Some(term) = format_fts_term(None, word) {
                    if pending_or && !pos_parts.is_empty() {
                        pos_parts.push("OR".to_string());
                    }
                    pending_or = false;
                    pos_parts.push(term);
                }
            }
        }
    }

    if !pos_parts.is_empty() {
        let mut expr = pos_parts.join(" ");
        for neg in &neg_terms {
            expr.push_str(" NOT ");
            expr.push_str(neg);
        }
        parsed.fts_match = Some(expr);
    } else if !neg_terms.is_empty() {
        parsed.fts_exclude = Some(neg_terms.join(" OR "));
    }

    parsed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_and_boolean_terms() {
        let q = parse_mail_query("invoice OR receipt -spam");
        assert_eq!(
            q.fts_match.as_deref(),
            Some("\"invoice\"* OR \"receipt\"* NOT \"spam\"*")
        );
    }

    #[test]
    fn parses_column_and_structured_operators() {
        let q = parse_mail_query(
            r#"from:"Alice Smith" subject:roadmap in:"School Messages" has:attachment is:unread is:starred after:2026-03-15"#,
        );
        assert_eq!(
            q.fts_match.as_deref(),
            Some(r#"sender:"Alice Smith"* subject:"roadmap"*"#)
        );
        assert_eq!(q.in_mailboxes, vec!["school messages"]);
        assert!(q.has_attachment);
        assert_eq!(q.is_unread, Some(true));
        assert!(q.is_starred);
        assert_eq!(q.after_ms, ymd_to_utc_ms(2026, 3, 15));
    }

    #[test]
    fn parses_unquoted_month_year_and_year_only_dates() {
        let q1 = parse_mail_query("after:March 2026");
        assert_eq!(q1.after_ms, ymd_to_utc_ms(2026, 3, 1));
        assert!(q1.fts_match.is_none());

        let q2 = parse_mail_query("after:2026 before:2027");
        assert_eq!(q2.after_ms, ymd_to_utc_ms(2026, 1, 1));
        assert_eq!(q2.before_ms, ymd_to_utc_ms(2027, 1, 1));
    }

    #[test]
    fn preserves_plain_hyphenated_words_and_control_char_stripping() {
        let q = parse_mail_query("quasar\0-token");
        assert_eq!(q.fts_match.as_deref(), Some("\"quasar-token\"*"));
    }

    #[test]
    fn empty_and_whitespace_return_empty() {
        assert!(parse_mail_query("   ").is_empty());
    }
}
