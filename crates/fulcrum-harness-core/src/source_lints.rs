//! Source-text structural lints colocated with `fulcrum-harness-core`'s own
//! files (`provider_auth/{gcloud,oidc}.rs`, `oauth_callback.rs`, and `harness/`).

use crate::lint_scan::{needle, production_region, strip_comments, SourceLine};

fn manifest_dir() -> &'static std::path::Path {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn crate_src(relative: &str) -> std::path::PathBuf {
    let path = manifest_dir().join("src").join(relative);
    assert!(
        path.is_file(),
        "{} is not a file in fulcrum-harness-core",
        path.display()
    );
    path
}

fn gcloud_region() -> Vec<SourceLine> {
    production_region(&crate_src("provider_auth/gcloud.rs"))
}

fn needles_hit(line: &SourceLine, needles: &[&str]) -> bool {
    needles.iter().any(|n| line.text.contains(n))
}

#[test]
fn gcloud_rs_never_spawns_a_subprocess() {
    let spawn = needle('\u{43}', "ommand::new(");
    let proc_cmd = needle('\u{70}', "rocess::Command");
    let tokio_proc = needle('\u{74}', "okio::process");
    let needles: [&str; 3] = [spawn.as_str(), proc_cmd.as_str(), tokio_proc.as_str()];
    let region = gcloud_region();
    assert!(
        region.len() > 100,
        "vacuous scan: {} lines of gcloud.rs",
        region.len()
    );
    let hits: Vec<String> = region
        .iter()
        .filter(|line| needles_hit(line, &needles))
        .map(|line| format!("gcloud.rs:{}: {}", line.line, line.text.trim()))
        .collect();
    assert!(
        hits.is_empty(),
        "the ADC flow must never spawn a subprocess:\n{}",
        hits.join("\n")
    );
}

#[test]
fn gcloud_rs_never_calls_store() {
    const NEEDLES: [&str; 3] = ["store_credential", "store::save", "store::"];
    let region = gcloud_region();
    assert!(
        region.len() > 100,
        "vacuous scan: {} lines of gcloud.rs",
        region.len()
    );
    let hits: Vec<String> = region
        .iter()
        .filter(|line| needles_hit(line, &NEEDLES))
        .map(|line| format!("gcloud.rs:{}: {}", line.line, line.text.trim()))
        .collect();
    assert!(
        hits.is_empty(),
        "the ADC flow must never write the credential store:\n{}",
        hits.join("\n")
    );
}

#[test]
fn oidc_module_has_no_header_injection_point() {
    let path = crate_src("provider_auth/oidc.rs");
    let text = std::fs::read_to_string(&path).expect("oidc.rs readable");
    let code = strip_comments(&text);
    let surviving = code.matches('\n').count();
    assert!(
        surviving > 400,
        "vacuous scan: only {surviving} code lines in oidc.rs"
    );
    for forbidden in [
        ".default_headers(",
        ".header(",
        ".headers(",
        ".bearer_auth(",
    ] {
        assert!(
            !code.contains(forbidden),
            "`{forbidden}` appeared in oidc.rs"
        );
    }
    assert!(
        code.contains("reqwest::Client::builder()"),
        "oidc.rs must build its own headerless client"
    );
}

#[test]
fn the_constant_time_compare_is_imported_not_copy_pasted() {
    let oidc = std::fs::read_to_string(crate_src("provider_auth/oidc.rs")).expect("oidc readable");
    assert!(
        strip_comments(&oidc).contains("use crate::oauth_callback::constant_time_eq"),
        "oidc.rs must import constant_time_eq from oauth_callback"
    );
    let callback =
        std::fs::read_to_string(crate_src("oauth_callback.rs")).expect("oauth_callback readable");
    assert!(
        strip_comments(&callback).contains("pub fn constant_time_eq"),
        "the ONE definition must stay pub in oauth_callback.rs"
    );
    let tree = manifest_dir().join("src").join("provider_auth");
    let mut offenders = Vec::new();
    let mut scanned = 0usize;
    for entry in std::fs::read_dir(&tree).expect("provider_auth dir readable") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        scanned += 1;
        let text = std::fs::read_to_string(&path).expect("readable source");
        let body = strip_comments(&text);
        for definition in [
            "fn constant_time_eq",
            "fn ct_eq",
            "fn constant_time",
            "fn timing_safe_eq",
        ] {
            if body.contains(definition) {
                offenders.push(format!("{} defines `{definition}`", path.display()));
            }
        }
    }
    assert!(scanned > 3, "vacuous scan: only {scanned} files");
    assert!(
        offenders.is_empty(),
        "duplicate constant_time_eq definition: {offenders:?}"
    );
}

#[test]
fn callback_state_check_is_constant_time_lint() {
    let path = crate_src("oauth_callback.rs");
    let source = std::fs::read_to_string(&path)
        .expect("oauth_callback readable")
        .replace("\r\n", "\n");
    let wait_start = source
        .find("pub async fn wait(")
        .expect("wait handler exists");
    let wait_end = source[wait_start..]
        .find("\n}\n")
        .map(|i| wait_start + i)
        .expect("wait handler closes");
    let wait_code: String = source[wait_start..wait_end]
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        wait_code.contains("constant_time_eq(state.as_bytes(), expected_state.as_bytes())"),
        "state guard must use constant_time_eq:\n{wait_code}"
    );
    for forbidden in [
        "state != expected_state",
        "!= expected_state",
        "state.as_str() !=",
        "expected_state !=",
        "state == expected_state",
    ] {
        assert!(
            !wait_code.contains(forbidden),
            "short-circuiting comparison `{forbidden}` in callback wait"
        );
    }
    let helper_start = source
        .find("pub fn constant_time_eq(")
        .expect("constant_time_eq exists");
    let helper_end = source[helper_start..]
        .find("\n}\n")
        .map(|i| helper_start + i)
        .expect("helper closes");
    let helper: String = source[helper_start..helper_end]
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    for forbidden in [
        "?;",
        "return true",
        "break",
        "continue",
        ".position(",
        ".iter().any(",
    ] {
        assert!(
            !helper.contains(forbidden),
            "early exit `{forbidden}` in constant_time_eq:\n{helper}"
        );
    }
    assert!(helper.contains("pub fn constant_time_eq"));
}

fn names_the_settings_token(line: &str, token: &str) -> bool {
    line.split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|tok| tok == token)
}

#[test]
fn core_harness_never_names_the_desktops_settings_document() {
    let token = needle('\u{53}', "ettings");
    let root = manifest_dir().join("src").join("harness");
    let mut stack = vec![root];
    let mut files = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("read_dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut scanned = 0usize;
    let mut offenders = Vec::new();
    for path in &files {
        let region = production_region(path);
        if region.is_empty() {
            continue;
        }
        scanned += 1;
        for source in &region {
            if names_the_settings_token(&source.text, &token) {
                offenders.push(format!(
                    "{}:{}: {}",
                    path.display(),
                    source.line,
                    source.text.trim()
                ));
            }
        }
    }
    // Flat read_dir yields 8 files; recursive walk descends into `provider/` (13 total).
    assert!(
        scanned > 9,
        "vacuous core harness scan: only {scanned} files with non-empty production regions"
    );
    assert!(
        offenders.is_empty(),
        "core harness names the desktop's settings document at {offenders:?}"
    );
}

#[test]
fn the_assembled_spawn_needle_is_the_construct_it_stands_for() {
    let spawn = needle('\u{43}', "ommand::new(");
    let proc_cmd = needle('\u{70}', "rocess::Command");
    let tokio_proc = needle('\u{74}', "okio::process");
    assert_eq!(
        spawn,
        ['C', 'o', 'm', 'm', 'a', 'n', 'd', ':', ':', 'n', 'e', 'w', '(']
            .iter()
            .collect::<String>(),
        "the assembled spawn needle is not the real constructor — the gcloud scan is \
         matching nothing"
    );
    let spawn_needles: [&str; 3] = [spawn.as_str(), proc_cmd.as_str(), tokio_proc.as_str()];
    let planted = SourceLine {
        line: 7,
        text: format!("    let mut cmd = {spawn}\"gcloud\");"),
    };
    assert!(
        needles_hit(&planted, &spawn_needles),
        "the spawn filter did not fire on planted code — the gcloud census is vacuous"
    );
    let planted_clean = SourceLine {
        line: 8,
        text: "    let client = reqwest::Client::builder().build();".to_string(),
    };
    assert!(
        !needles_hit(&planted_clean, &spawn_needles),
        "the spawn filter fires on a reqwest builder"
    );
}
