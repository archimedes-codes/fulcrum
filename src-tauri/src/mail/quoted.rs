//! Quote, forward, signature, repeated-footer, and PII-token stripping for
//! clean "Write like me" voice sampling and prompt hygiene.

use std::collections::HashMap;

/// Returns `true` when `text` looks like a forwarded message rather than
/// original prose written by the sender.
pub fn is_forward(text: &str) -> bool {
    let normalized = text.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.lines().collect();

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("---------- forwarded message ---------")
            || lower.contains("-----original message-----")
            || lower.starts_with("begin forwarded message:")
        {
            return true;
        }
        if lower.starts_with("from:") && has_outlook_header_block(&lines[idx..]) {
            return true;
        }
    }
    false
}

/// Checks whether `slice` starting at a `From:` line is followed within the
/// next 5 lines by at least 2 of `Sent:`, `Date:`, `To:`, `Subject:`.
fn has_outlook_header_block(slice: &[&str]) -> bool {
    let mut header_hits = 0usize;
    for line in slice.iter().skip(1).take(5) {
        let lower = line.trim().to_ascii_lowercase();
        if lower.starts_with("sent:")
            || lower.starts_with("date:")
            || lower.starts_with("to:")
            || lower.starts_with("subject:")
        {
            header_hits += 1;
        }
    }
    header_hits >= 2
}

fn is_reply_attribution(lines: &[&str], idx: usize) -> bool {
    let trimmed = lines[idx].trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("-----original message-----")
        || lower.contains("---------- forwarded message ---------")
        || lower.starts_with("begin forwarded message:")
    {
        return true;
    }
    if lower.starts_with("from:") && has_outlook_header_block(&lines[idx..]) {
        return true;
    }
    // Single-line "On ... wrote:"
    if lower.starts_with("on ") && lower.ends_with("wrote:") {
        return true;
    }
    // Two-line wrapped "On <date>, <name>\n<email> wrote:"
    if lower.starts_with("on ") {
        if let Some(next) = lines.get(idx + 1) {
            if next.trim().to_ascii_lowercase().ends_with("wrote:") {
                return true;
            }
        }
    }
    false
}

/// Truncates at reply-attribution headers and removes `>`-quoted lines.
pub fn strip_quoted_history(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    let mut kept = Vec::with_capacity(lines.len());

    for (idx, line) in lines.iter().enumerate() {
        if is_reply_attribution(&lines, idx) {
            break;
        }
        if line.trim_start().starts_with('>') {
            continue;
        }
        kept.push(*line);
    }

    kept.join("\n").trim().to_string()
}

/// Truncates at standard `-- ` / `--` signature delimiters and trims any
/// matching configured account signatures from the end of `text`.
pub fn strip_signatures(text: &str, known_signatures: &[String]) -> String {
    let normalized = text.replace("\r\n", "\n");
    let mut kept_lines = Vec::new();
    for line in normalized.lines() {
        if line == "-- " || line.trim() == "--" {
            break;
        }
        kept_lines.push(line);
    }

    let mut out = kept_lines.join("\n").trim_end().to_string();

    for sig in known_signatures {
        let cleaned_sig = sig.replace("\r\n", "\n");
        let sig_trimmed = cleaned_sig.trim();
        if sig_trimmed.is_empty() {
            continue;
        }
        if let Some(prefix) = out.strip_suffix(sig_trimmed) {
            out = prefix.trim_end().to_string();
        }
    }

    out.trim().to_string()
}

fn looks_like_footer(paragraph: &str) -> bool {
    let lower = paragraph.to_ascii_lowercase();
    paragraph.chars().any(|c| c.is_ascii_digit())
        || paragraph.contains('@')
        || lower.contains("www.")
        || lower.contains("[link]")
        || lower.contains("[email]")
        || lower.contains("iphone")
        || lower.contains("ipad")
        || lower.contains("android")
        || lower.contains("outlook")
}

/// If the final `\n\n`-separated paragraph appears identically in `>= 3` sent
/// bodies and looks like a footer/device/contact block, strips it from every
/// matching body.
pub fn strip_repeated_footers(bodies: &mut [String]) {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for body in bodies.iter() {
        let trimmed = body.trim();
        if let Some((_, last)) = trimmed.rsplit_once("\n\n") {
            let para = last.trim();
            if !para.is_empty() {
                *counts.entry(para.to_string()).or_insert(0) += 1;
            }
        }
    }

    for body in bodies.iter_mut() {
        let trimmed = body.trim();
        if let Some((prefix, last)) = trimmed.rsplit_once("\n\n") {
            let para = last.trim();
            if counts.get(para).copied().unwrap_or(0) >= 3 && looks_like_footer(para) {
                *body = prefix.trim().to_string();
            }
        }
    }
}

fn is_url_token(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("www.")
}

fn is_email_token(token: &str) -> bool {
    let Some((local, domain)) = token.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
}

/// Replaces `http://`/`https://`/`www.` tokens with `[link]` and email
/// addresses with `[email]`, preserving surrounding whitespace and punctuation.
pub fn mask_urls_and_emails(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;

    while !rest.is_empty() {
        if let Some(ws_end) = rest.find(|c: char| !c.is_whitespace()) {
            if ws_end > 0 {
                out.push_str(&rest[..ws_end]);
                rest = &rest[ws_end..];
                continue;
            }
        } else {
            out.push_str(rest);
            break;
        }

        let tok_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let token = &rest[..tok_end];
        rest = &rest[tok_end..];

        let leading_trim = |c: char| matches!(c, '(' | '[' | '<' | '"' | '\'');
        let trailing_trim = |c: char| {
            matches!(
                c,
                ')' | ']' | '>' | '"' | '\'' | '.' | ',' | ';' | ':' | '!' | '?'
            )
        };

        let core_start = token
            .find(|c: char| !leading_trim(c))
            .unwrap_or(token.len());
        let core_end = token
            .rfind(|c: char| !trailing_trim(c))
            .map(|i| i + token[i..].chars().next().map_or(0, char::len_utf8))
            .unwrap_or(core_start);

        if core_start < core_end {
            let prefix = &token[..core_start];
            let core = &token[core_start..core_end];
            let suffix = &token[core_end..];

            if is_url_token(core) {
                out.push_str(prefix);
                out.push_str("[link]");
                out.push_str(suffix);
                continue;
            }
            if is_email_token(core) {
                out.push_str(prefix);
                out.push_str("[email]");
                out.push_str(suffix);
                continue;
            }
        }
        out.push_str(token);
    }

    out
}
