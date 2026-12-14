//! Shared source-text scanning helpers for structural lints across the
//! workspace (`production_region`, `production_boundary`, `strip_comments`,
//! `needle`).

/// One surviving line of a production region (1-based line number + text).
pub struct SourceLine {
    pub line: usize,
    pub text: String,
}

/// Assemble a forbidden identifier at runtime so the scanner file itself never
/// carries the literal needle in its source text.
pub fn needle(first: char, rest: &str) -> String {
    let mut s = String::with_capacity(first.len_utf8() + rest.len());
    s.push(first);
    s.push_str(rest);
    s
}

/// Strip `//` line comments and `/* ... */` block comments across the whole
/// file (without truncating at `#[cfg(test)]`).
pub fn strip_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let mut block_depth = 0usize;
    while let Some(c) = chars.next() {
        if block_depth > 0 {
            if c == '/' && chars.peek() == Some(&'*') {
                chars.next();
                block_depth += 1;
            } else if c == '*' && chars.peek() == Some(&'/') {
                chars.next();
                block_depth -= 1;
            } else if c == '\n' {
                out.push('\n');
            }
            continue;
        }
        if c == '/' && chars.peek() == Some(&'/') {
            for next in chars.by_ref() {
                if next == '\n' {
                    out.push('\n');
                    break;
                }
            }
            continue;
        }
        if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            block_depth = 1;
            continue;
        }
        out.push(c);
    }
    out
}

/// Whether a trimmed line is comment text ignored by [`production_region`].
pub fn is_comment(trimmed: &str) -> bool {
    ["//", "///", "//!", "/*", "*", "*/"]
        .iter()
        .any(|prefix| trimmed.starts_with(prefix))
}

/// Line index where the production region ends (first item-position
/// `#[cfg(test)]`), or `None` when the file has no test module.
pub fn production_boundary(lines: &[&str]) -> Option<usize> {
    lines.iter().position(|l| {
        let trimmed = l.trim();
        trimmed.starts_with("#[cfg(test)]") && !is_comment(trimmed)
    })
}

/// The production region of one source file: every non-comment code line before
/// [`production_boundary`]. Returns empty for `**/tests.rs` and `**/tests/**`.
pub fn production_region(path: &std::path::Path) -> Vec<SourceLine> {
    let norm = path.to_string_lossy().replace('\\', "/");
    if norm.ends_with("/tests.rs") || norm == "tests.rs" || norm.contains("/tests/") {
        return Vec::new();
    }
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("census cannot read {}: {e}", path.display()));
    let lines: Vec<&str> = text.lines().collect();
    let end = production_boundary(&lines).unwrap_or(lines.len());
    let mut region = Vec::new();
    for (idx, raw) in lines[..end].iter().enumerate() {
        if is_comment(raw.trim()) {
            continue;
        }
        region.push(SourceLine {
            line: idx + 1,
            text: raw.to_string(),
        });
    }
    region
}
