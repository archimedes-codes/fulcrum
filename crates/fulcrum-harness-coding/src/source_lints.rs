//! Source-text structural lints colocated with `fulcrum-harness-coding`'s own
//! files (`interactive/mod.rs`'s `sudo_run_flow` denial/ran flag accounting).

use fulcrum_harness_core::lint_scan::production_region;

fn crate_src(relative: &str) -> std::path::PathBuf {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join(relative);
    assert!(
        path.is_file(),
        "{} is not a file in fulcrum-harness-coding",
        path.display()
    );
    path
}

fn function_body(path: &std::path::Path, signature: &str) -> Vec<(usize, String)> {
    let region = production_region(path);
    let start_idx = region
        .iter()
        .position(|l| l.text.contains(signature))
        .unwrap_or_else(|| panic!("no `{signature}` in {}", path.display()));
    let mut depth: i32 = 0;
    let mut opened = false;
    let mut body = Vec::new();
    for line in &region[start_idx..] {
        for ch in line.text.chars() {
            if ch == '{' {
                depth += 1;
                opened = true;
            } else if ch == '}' {
                depth -= 1;
            }
        }
        body.push((line.line, line.text.clone()));
        if opened && depth == 0 {
            break;
        }
    }
    assert!(
        opened && depth == 0,
        "unbalanced braces reading `{signature}` in {}",
        path.display()
    );
    body
}

#[test]
fn every_denial_and_ran_marking_site_in_sudo_run_flow_is_accounted() {
    let flow = function_body(
        &crate_src("interactive/mod.rs"),
        "pub async fn sudo_run_flow(",
    );
    let flow_refused: Vec<usize> = flow
        .iter()
        .filter(|(_, l)| l.trim() == "true,")
        .map(|(n, _)| *n)
        .collect();
    assert_eq!(
        flow_refused.len(),
        2,
        "expected exactly 2 refusals marked in `sudo_run_flow` (the declined confirm + \
         the cancelled password entry), found {flow_refused:?}",
    );
    let flow_not_refused: Vec<usize> = flow
        .iter()
        .filter(|(_, l)| l.trim() == "false," || l.contains("(result, false)"))
        .map(|(n, _)| *n)
        .collect();
    assert!(
        !flow_not_refused.is_empty(),
        "`sudo_run_flow` must also mark what is NOT a person's refusal"
    );
    let flow_ran: Vec<usize> = flow
        .iter()
        .filter(|(_, l)| l.contains("(result, false, true)"))
        .map(|(n, _)| *n)
        .collect();
    assert_eq!(
        flow_ran.len(),
        1,
        "expected exactly 1 `ran` marking in `sudo_run_flow`, found {flow_ran:?}",
    );
    let flow_not_ran: Vec<usize> = flow
        .iter()
        .filter(|(_, l)| l.trim() == "false,")
        .map(|(n, _)| *n)
        .collect();
    assert_eq!(
        flow_not_ran.len(),
        4,
        "expected exactly 4 `false,` flag answers in `sudo_run_flow`, found {flow_not_ran:?}",
    );
}

#[test]
fn coding_harness_never_names_the_desktops_settings_document() {
    let token = fulcrum_harness_core::lint_scan::needle('\u{53}', "ettings");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("harness");
    let mut scanned = 0usize;
    let mut offenders = Vec::new();
    for entry in std::fs::read_dir(&root).expect("read_dir") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let region = production_region(&path);
        if region.is_empty() {
            continue;
        }
        scanned += 1;
        for source in &region {
            if source
                .text
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|tok| tok == token)
            {
                offenders.push(format!(
                    "{}:{}: {}",
                    path.display(),
                    source.line,
                    source.text.trim()
                ));
            }
        }
    }
    assert!(
        scanned >= 2,
        "vacuous coding harness scan: only {scanned} files"
    );
    assert!(
        offenders.is_empty(),
        "coding harness names desktop Settings at {offenders:?}"
    );
}
