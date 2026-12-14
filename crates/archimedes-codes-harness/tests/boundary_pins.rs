//! The crate's boundary pins (plan Step C, §2c-bis's pin, and the S4 gate's
//! "the crate contains no `tauri` reference" test).
//!
//! ## Why these scan files instead of calling functions
//!
//! The properties they hold are ABSENCES — the crate does not read the desktop's
//! settings file, does not name the desktop UI framework, does not link a SQLite
//! driver or depend on the desktop package. An absence has no call site to test,
//! which is why the plan specifies a grep ("a crate-wide test that `grep -c
//! "load_settings\|settings.json" crates/fulcrum-core/src` is 0, so a future move
//! cannot reintroduce the read unnoticed") and why the S4 gate asks for the UI
//! framework one as "a test, not a hope". A grep living in a shell script nobody
//! runs is a weak guard; inside the test binary it runs on every `cargo test`.
//!
//! ## Why comments are STRIPPED, and why that is not cheating
//!
//! The raw grep is not 0 and cannot be: this crate's docs explain *why* `open.rs`
//! and `web/render.rs` stayed desktop ("the desktop's `crate::open` names tauri"),
//! and `config_types` explains why the settings loader stayed behind. Prose about a
//! forbidden thing is not the forbidden thing — the S3 gate recorded its two prose
//! hits as expected. So the pins match CODE.
//!
//! That is only honest if the stripper is real, so it removes line comments and
//! block comments and the pins count what survives. Two consequences, both
//! intended: a settings read in a function body is caught; the word in a `///` line
//! is not. The first is the point, and it is verified by
//! [`prose_is_stripped_but_code_is_not`], which feeds the stripper code it must
//! catch and requires it to catch it.
//!
//! ## The one literal exception, and why it is narrow
//!
//! `childproc.rs`'s source-root census asserts over real paths, and one of them is
//! the desktop package's DIRECTORY — `src-tauri` — which contains the UI
//! framework's name as a substring and always will. So the UI-framework scan
//! ignores string literals and nothing else. The blind spot cannot hide the thing
//! that matters: a dependency arrives through `Cargo.toml`, not through a string
//! literal, which is why
//! [`the_manifest_declares_no_forbidden_dependency`] is a separate pin.
//!
//! ## Why this file contains no forbidden identifier as a literal
//!
//! The scanner reads this file. The obvious fix — exempt this file — is a loophole:
//! an exempted file is one the invariant does not hold in. So instead every needle
//! is assembled at runtime via [`needle`] with ONE character written as a `\u{…}`
//! escape, which makes the SOURCE TEXT differ from the RUNTIME STRING while the
//! runtime string is the exact, unmodified identifier. [`the_needles_are_the_identifiers_they_stand_for`]
//! is the pin that keeps that trick honest.

use std::path::{Path, PathBuf};

/// Remove `//`, `///`, `//!` line comments and `/* */` block comments, leaving
/// code. Line-based and deliberately simple — it is not a Rust lexer and does not
/// need to be. Its job is to stop matching text a human wrote ABOUT a forbidden
/// name while still matching the name in a statement, and
/// [`prose_is_stripped_but_code_is_not`] is the pin that holds it to that.
pub(crate) fn strip_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut in_block = false;
    for line in source.lines() {
        let trimmed = line.trim_start();
        if in_block {
            if let Some(rest) = trimmed.find("*/") {
                in_block = false;
                out.push_str(&trimmed[rest + 2..]);
                out.push('\n');
            }
            continue;
        }
        if trimmed.starts_with("/*") {
            if let Some(rest) = trimmed.find("*/") {
                out.push_str(&trimmed[rest + 2..]);
                out.push('\n');
            } else {
                in_block = true;
            }
            continue;
        }
        if trimmed.starts_with("//") {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Drop the contents of string literals, keeping the quotes. Its ONLY caller is
/// the UI-framework scan, for the one reason in the module docs: the source-root
/// census names the desktop package's directory.
fn strip_string_literals(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut in_string = false;
    let mut escaped = false;
    for ch in source.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
                out.push('"');
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push('"');
        } else {
            out.push(ch);
        }
    }
    out
}

/// A forbidden identifier, spelled with its FIRST character as an escape.
///
/// The assembled string is byte-identical to the plain literal — there is no
/// separator and no placeholder to strip — while this file's SOURCE never contains
/// it, so the scanner does not report the scanner. See the module docs for why this
/// beats exempting the file.
///
/// The escape is load-bearing and easy to get wrong: an earlier draft built needles
/// by JOINING parts with a separator character, which made every needle
/// unmatchable, and all three source scans then passed a deliberately planted
/// settings read and reported green. That is what
/// [`the_needles_are_the_identifiers_they_stand_for`] exists to prevent.
pub(crate) fn needle(escaped_first: char, rest: &str) -> String {
    format!("{escaped_first}{rest}")
}

/// The settings-file reader's name, the one the plan's grep is written against.
fn settings_loader_name() -> String {
    needle('\u{6c}', "oad_settings")
}

/// The settings file itself.
fn settings_file_name() -> String {
    needle('\u{73}', "ettings.json")
}

/// The settings writer's name (the other half of the disk boundary).
fn settings_writer_name() -> String {
    needle('\u{77}', "rite_settings")
}

/// The SQLite driver the crate must not link (Step B-bis: `DbError` cannot move
/// because it wraps the driver's error type, which is why `StoreError` exists).
fn sqlite_driver_name() -> String {
    needle('\u{72}', "usqlite")
}

/// The desktop package the crate must not import — the package cycle Step A
/// exists to sever.
fn desktop_package_name() -> String {
    needle('\u{61}', "rchimedes_lib")
}

/// The desktop UI framework the crate must not name (the master roadmap's own
/// decoupling criterion).
fn ui_framework_name() -> String {
    needle('\u{74}', "auri")
}

/// Every workspace package root: the root `archimedes-codes-harness` package plus every
/// member directory under `crates/` that carries a `Cargo.toml` and `src/`.
///
/// NOTE the shape change that came with the move into the desktop repo: the
/// umbrella is no longer the workspace ROOT, it is a member at
/// `crates/archimedes-codes-harness`, so `CARGO_MANIFEST_DIR` is one level DOWN
/// from the workspace root and `crates/` is a SIBLING of it (`../`), not a child.
/// Everything that used to walk "the workspace" from this manifest now walks the
/// engine subtree only — which is what these pins actually want to police: the
/// engine must stay free of desktop references, and `src-tauri` is now the
/// desktop. Walking the whole workspace instead would have every pin fire on the
/// desktop's own legitimate `rusqlite` / `fulcrum_lib` usage.
fn engine_package_roots() -> Vec<PathBuf> {
    // `<workspace>/crates/archimedes-codes-harness` → `<workspace>/crates`
    let crates_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the umbrella crate lives inside `crates/`")
        .to_path_buf();
    assert!(
        crates_dir.is_dir(),
        "`crates/` must exist beside the umbrella crate: {crates_dir:?}"
    );
    let mut roots: Vec<PathBuf> = std::fs::read_dir(&crates_dir)
        .unwrap_or_else(|e| panic!("read_dir {crates_dir:?}: {e}"))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir() && p.join("Cargo.toml").is_file() && p.join("src").is_dir())
        .collect();
    roots.sort();
    assert!(
        !roots.is_empty(),
        "no engine crates found under {crates_dir:?} — the pins would be vacuous"
    );
    roots
}

/// Kept as a name for the call sites that read as "workspace packages"; it is the
/// engine subtree, deliberately NOT the whole workspace (see [`engine_package_roots`]).
fn workspace_package_roots() -> Vec<PathBuf> {
    engine_package_roots()
}

/// Collect every `.rs` file under one package's `src/`, as (path, code-with-comments-gone).
fn package_code(pkg_root: &Path) -> Vec<(PathBuf, String)> {
    let root = pkg_root.join("src");
    assert!(root.is_dir(), "package src/ must exist: {root:?}");
    let mut found = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("read_dir {dir:?}: {e}")) {
            let path = entry.expect("a dir entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
                found.push((path, strip_comments(&text)));
            }
        }
    }
    found
}

/// Every `.rs` file across the root crate and every workspace member under `crates/`.
fn crate_code() -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    for pkg in workspace_package_roots() {
        found.extend(package_code(&pkg));
    }
    assert!(
        found.len() > 40,
        "the scan found only {} .rs files across workspace packages — vacuous",
        found.len()
    );
    found
}

fn offenders(code: &[(PathBuf, String)], forbidden: &str) -> Vec<(PathBuf, String)> {
    code.iter()
        .filter(|(_, body)| body.contains(forbidden))
        .map(|(path, body)| {
            let line = body
                .lines()
                .find(|l| l.contains(forbidden))
                .unwrap_or("(the match spans lines)")
                .trim()
                .to_string();
            (path.clone(), line)
        })
        .collect()
}

/// Step C / §2c: the crate reads NO desktop config file. The settings loader is the
/// T3 disk boundary and it stayed in the desktop; a second reader appearing here
/// would silently undo T3 — the exact failure the REVIEW ROUND's CRITICAL finding
/// was about, and the reason the plan mandates this pin.
#[test]
fn no_code_reads_the_desktop_settings_file() {
    let code = crate_code();
    for forbidden in [
        settings_loader_name(),
        settings_writer_name(),
        settings_file_name(),
    ] {
        let hits = offenders(&code, &forbidden);
        assert!(
            hits.is_empty(),
            "`{forbidden}` appears in crate CODE at {hits:?} — the crate reads no \
             desktop config file; the five fields arrive through the packaged \
             `StartEnv` and the `config-update` push (T3)"
        );
    }
}

/// The master roadmap's decoupling criterion, as the S4 gate demands: "the crate
/// contains no tauri reference — make this a test, not a hope".
///
/// Matches the name as a TOKEN (a path segment, a type, an attribute) rather than a
/// substring, and ignores string literals for the single directory-name reason in
/// the module docs.
#[test]
fn no_code_names_the_desktop_ui_framework() {
    let code = crate_code();
    let forbidden = ui_framework_name();
    let is_a_hit = |body: &str| {
        strip_string_literals(body)
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|tok| {
                tok.eq_ignore_ascii_case(&forbidden) || tok.starts_with(&format!("{forbidden}_"))
            })
    };
    let hits: Vec<(PathBuf, String)> = code
        .iter()
        .filter(|(_, body)| is_a_hit(body))
        .map(|(path, body)| {
            let shown = strip_string_literals(body)
                .lines()
                .find(|l| is_a_hit(l))
                .unwrap_or("(the token spans lines)")
                .trim()
                .to_string();
            (path.clone(), shown)
        })
        .collect();
    assert!(
        hits.is_empty(),
        "the desktop UI framework is named in crate CODE at {hits:?}"
    );
}

/// The same criterion for the other two things the crate must be free of: the
/// SQLite driver and the desktop package.
#[test]
fn no_code_names_the_sqlite_driver_or_the_desktop_package() {
    let code = crate_code();
    for forbidden in [sqlite_driver_name(), desktop_package_name()] {
        let hits = offenders(&code, &forbidden);
        assert!(
            hits.is_empty(),
            "`{forbidden}` appears in crate CODE at {hits:?}"
        );
    }
}

/// The manifest half, which no source grep can see: a dependency line is a harder
/// fact than an identifier, and any of the three could arrive with ZERO source
/// changes. This is also the pin that closes the string-literal blind spot above.
#[test]
fn the_manifest_declares_no_forbidden_dependency() {
    for pkg in workspace_package_roots() {
        let manifest = pkg.join("Cargo.toml");
        let text = std::fs::read_to_string(&manifest)
            .unwrap_or_else(|e| panic!("read {}: {e}", manifest.display()));
        for forbidden in [
            sqlite_driver_name(),
            desktop_package_name(),
            ui_framework_name(),
        ] {
            let offender = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.starts_with('#'))
                .find(|l| {
                    l.split_once('=')
                        .map(|(name, _)| {
                            let name = name.trim();
                            name == forbidden || name.starts_with(&format!("{forbidden}_plugin"))
                        })
                        .unwrap_or(false)
                });
            assert!(
                offender.is_none(),
                "`{forbidden}` is declared as a dependency in {} ({offender:?}) — the workspace \
                 compiling without it IS the decoupling criterion",
                manifest.display()
            );
        }
    }
}

/// The meta-pin: the needles must be the REAL identifiers, and the scan must FIRE.
///
/// This exists because the first draft assembled needles by joining parts with a
/// separator character, which made every needle unmatchable — all three source
/// scans then passed a deliberately planted settings read in a function body and
/// reported green. A guard whose needle cannot prick is worse than no guard,
/// because it is trusted. So: assert each assembled spelling equals the identifier
/// built from its raw characters, and assert [`offenders`] actually reports a
/// planted hit for each.
#[test]
fn the_needles_are_the_identifiers_they_stand_for() {
    let loader: String = [
        'l', 'o', 'a', 'd', '_', 's', 'e', 't', 't', 'i', 'n', 'g', 's',
    ]
    .iter()
    .collect();
    assert_eq!(settings_loader_name(), loader);
    let file: String = [
        's', 'e', 't', 't', 'i', 'n', 'g', 's', '.', 'j', 's', 'o', 'n',
    ]
    .iter()
    .collect();
    assert_eq!(settings_file_name(), file);
    let driver: String = ['r', 'u', 's', 'q', 'l', 'i', 't', 'e'].iter().collect();
    assert_eq!(sqlite_driver_name(), driver);
    let desktop: String = [
        'a', 'r', 'c', 'h', 'i', 'm', 'e', 'd', 'e', 's', '_', 'l', 'i', 'b',
    ]
    .iter()
    .collect();
    assert_eq!(desktop_package_name(), desktop);
    let ui: String = ['t', 'a', 'u', 'r', 'i'].iter().collect();
    assert_eq!(ui_framework_name(), ui);

    // And the scan FIRES on planted code. Without this, a needle that matches
    // nothing is indistinguishable from a clean crate.
    for forbidden in [
        loader.as_str(),
        file.as_str(),
        driver.as_str(),
        desktop.as_str(),
    ] {
        let planted = vec![(
            PathBuf::from("planted.rs"),
            format!("fn f() {{ let _ = {forbidden}; }}"),
        )];
        assert_eq!(
            offenders(&planted, forbidden).len(),
            1,
            "the scan did not fire on a planted `{forbidden}` — it is matching nothing"
        );
    }

    // The UI-framework scan uses the token matcher, so it gets its own firing test.
    let planted_ui = strip_string_literals(&format!("fn f() {{ {ui}::run(); }}"));
    assert!(
        planted_ui
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|tok| tok.eq_ignore_ascii_case(&ui)),
        "the token matcher did not fire on a real path segment: {planted_ui}"
    );
}

/// The vacuity guards for the two strippers.
///
/// Every pin here asserts an ABSENCE, so all of them pass on empty input, and both
/// strippers could over-eat and silently blank the very code the pins hunt. So:
/// feed each one code it must preserve and prose it must remove, and require both.
#[test]
fn prose_is_stripped_but_code_is_not() {
    let (loader, ui, driver) = (
        settings_loader_name(),
        ui_framework_name(),
        sqlite_driver_name(),
    );
    let sample = format!(
        "//! This module explains why {loader} and {ui} stayed desktop.\n\
         // A line comment naming {driver} and the other forbidden crate.\n\
         /* a block comment naming the settings file too */\n\
         pub fn reads() -> u32 {{\n    \
         let _ = {loader}();\n    \
         let _ = {ui}::noop();\n    \
         let _ = {driver}::open();\n    \
         0\n}}\n"
    );
    let stripped = strip_comments(&sample);
    assert!(
        !stripped.contains("stayed desktop"),
        "doc prose should be stripped, got:\n{stripped}"
    );
    for forbidden in [&loader, &ui, &driver] {
        assert!(
            stripped.contains(forbidden.as_str()),
            "the comment-stripper swallowed `{forbidden}` out of a real statement — \
             the pins would then pass vacuously. Stripped:\n{stripped}"
        );
    }

    // The literal-stripper: it must blank a directory literal WITHOUT blanking an
    // adjacent real path segment, or the UI-framework pin is blind.
    let dir_name = format!("src-{ui}");
    let with_path = format!("let root = dir.join(\"{dir_name}\").join(\"src\"); {ui}::run();");
    let literals_gone = strip_string_literals(&with_path);
    assert!(
        !literals_gone.contains(&dir_name),
        "the directory literal should be blanked, got {literals_gone}"
    );
    assert!(
        literals_gone.contains(&format!("{ui}::run")),
        "a real path segment must SURVIVE literal-stripping or the pin is blind, got {literals_gone}"
    );
}

// ── S5b: the REAL boundary test ──────────────────────────────────────────────
//
// # Why the six identifiers above were never a boundary
//
// Everything in the first half of this module hunts NAMES: the settings loader,
// the settings file, the writer, the SQLite driver, the desktop package, the UI
// framework. That is a list of six identifiers, and S5b proved it is not the
// boundary: after `harness` moved, the crate was full of `crate::config::Settings`
// — a path into a desktop module that matches NONE of the six needles. The scans
// stayed green while the boundary was wide open, because a name-based scan can
// only find the names someone thought to list.
//
// # What this scan asserts instead
//
// A PATH. `crate::X` inside this crate can only mean one of this crate's own
// modules; a `crate::X::` whose `X` is not a module `lib.rs` declares is a path
// into the desktop, i.e. the package edge itself. That catches the whole family at
// once — `config`, `storage`, `open`, and whatever a later move invents — without
// needing anyone to pre-name it. The brief's three named roots (`crate::config::`,
// `crate::storage::`, `crate::open::`) are ALSO scanned individually, so the
// specific regressions T3/T5 care about each carry their own message.
//
// # Why `crate::config::` in a doc comment is not a violation, and what is
//
// The crate's docs explain why `load_settings` and `open.rs` stayed desktop, and
// that prose is the documentation of the boundary. So the scan reads CODE, through
// the same `strip_comments` the other pins use — and the same
// [`prose_is_stripped_but_code_is_not`] discipline keeps that honest. String
// literals are stripped too (the same choice the UI-framework pin makes), which
// leaves one blind spot: a forbidden path hidden inside a string literal. That
// cannot smuggle a dependency — a path in a string does not compile into a
// reference — so the blind spot costs lint precision, not the invariant.
//
// # Fail-open-proof
//
// A scan whose needle cannot prick is worse than no scan, because it is trusted —
// that is the S4 lesson (`needle()` once joined its parts with a separator, every
// needle matched nothing, and all three original scans passed a planted settings
// read). So [`no_path_reaches_a_desktop_module`] is paired with
// [`the_path_needles_are_the_paths_they_stand_for`], which asserts each assembled
// spelling equals the path built from raw characters AND that the scan FIRES on
// planted code, in both an import and a call position.

/// The three desktop module roots S5b specifically closes: `config` (the settings
/// loader and the DTOs' former home), `storage` (the SQLite `Db`), `open` (the
/// Tauri opener). Assembled at runtime — see the module docs for why.
fn desktop_path_roots() -> Vec<(String, &'static str)> {
    vec![
        (
            format!(
                "{}::{}::",
                needle('\u{63}', "rate"),
                needle('\u{63}', "onfig")
            ),
            "the desktop settings module (the settings-loader disk boundary, T3, \
             and the settings DTOs' former home — Ruling 1 moved the types, not \
             the file)",
        ),
        (
            format!(
                "{}::{}::",
                needle('\u{63}', "rate"),
                needle('\u{73}', "torage")
            ),
            "the desktop persistence module (`Db` and its error type — the \
             SQLite-driver-wrapping half Step B-bis could not move)",
        ),
        (
            format!(
                "{}::{}::",
                needle('\u{63}', "rate"),
                needle('\u{6f}', "pen")
            ),
            "the desktop opener (`open.rs` names `tauri::Url` and \
             `tauri_plugin_opener`, so S3 injected it instead of moving it)",
        ),
    ]
}

/// Every top-level module/re-export name declared in one package's `src/lib.rs`
/// (`pub mod X`, `pub(crate) mod X`, `mod X`, `pub use ...::{a, b}`, `pub use ... as X`,
/// `pub use ...::X;`).
fn declared_modules_in(pkg_root: &Path) -> Vec<String> {
    let lib = pkg_root.join("src/lib.rs");
    let text = strip_comments(
        &std::fs::read_to_string(&lib).unwrap_or_else(|e| panic!("read {}: {e}", lib.display())),
    );
    let mut mods = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        for prefix in [
            "pub mod ",
            "pub(crate) mod ",
            "mod ",
            "pub struct ",
            "pub(crate) struct ",
            "pub trait ",
            "pub(crate) trait ",
            "pub enum ",
            "pub(crate) enum ",
            "pub fn ",
            "pub(crate) fn ",
            "pub async fn ",
            "pub type ",
            "pub const ",
        ] {
            if let Some(rest) = t.strip_prefix(prefix) {
                let name = rest
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or("")
                    .to_string();
                if !name.is_empty() {
                    mods.push(name);
                }
            }
        }
    }
    // Also parse `pub use ...;` statements (single- or multi-line) so re-exported
    // sub-crate modules (`pub use archimedes_codes_harness_core::{events, ...};` or
    // `pub use archimedes_codes_harness_web as web;`) count as declared in the umbrella crate.
    for stmt in text.split(';') {
        let flat: String = stmt.split_whitespace().collect::<Vec<_>>().join(" ");
        let Some(rest) = flat
            .strip_prefix("pub use ")
            .or_else(|| flat.strip_prefix("pub(crate) use "))
        else {
            continue;
        };
        if let Some((start, end)) = rest.find('{').zip(rest.rfind('}')) {
            for item in rest[start + 1..end].split(',') {
                let item = item.trim();
                if item.is_empty() {
                    continue;
                }
                let name = if let Some((_, alias)) = item.split_once(" as ") {
                    alias.trim()
                } else {
                    item.rsplit("::").next().unwrap_or(item).trim()
                };
                if !name.is_empty() && name != "*" {
                    mods.push(name.to_string());
                }
            }
        } else if let Some((_, alias)) = rest.split_once(" as ") {
            let name = alias.trim();
            if !name.is_empty() {
                mods.push(name.to_string());
            }
        } else if let Some(last) = rest.rsplit("::").next() {
            let name = last.trim();
            if !name.is_empty() && name != "*" {
                mods.push(name.to_string());
            }
        }
    }
    mods
}

/// The path prefix `crate::`, assembled (this file must not contain it literally —
/// it is the thing it scans for, and exempting this file would be the loophole the
/// module docs refuse to take).
fn crate_path_prefix() -> String {
    needle('\u{63}', "rate::")
}

/// Every `crate::<segment>` in the given code, with the file and line it came from.
///
/// Deliberately textual rather than an AST walk: the crate cannot depend on a
/// parser (no `syn` in its graph, and adding one to service a test would be its own
/// decision). The textual rule is exact for the shape that matters — `crate::word`
/// — and both the `use` form and the call-site form spell it identically.
fn crate_path_segments(code: &[(PathBuf, String)]) -> Vec<(PathBuf, String, String)> {
    let prefix = crate_path_prefix();
    let mut found = Vec::new();
    for (path, body) in code {
        let body = strip_string_literals(body);
        let mut cursor = 0;
        while let Some(rel) = body[cursor..].find(&prefix) {
            let start = cursor + rel + prefix.len();
            // The segment: the identifier run that follows `crate::`.
            let seg: String = body[start..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !seg.is_empty() {
                let line = body[..start]
                    .lines()
                    .last()
                    .unwrap_or("(unprintable)")
                    .trim()
                    .to_string();
                found.push((path.clone(), seg, line));
            }
            cursor = start;
        }
    }
    found
}

/// THE BOUNDARY TEST: no path in the crate reaches a desktop module.
///
/// Two halves, one strict and one specific:
///
///   1. the three roots S5b named (`crate::config::`, `crate::storage::`,
///      `crate::open::`) must appear nowhere in crate code — each with its own
///      message naming the ruling it protects;
///   2. no `crate::X::` at all may name an `X` that `lib.rs` does not declare, so
///      a NEW desktop edge — `crate::agent::`, `crate::session::`, anything a
///      later move invents — reddens here too, without anyone adding a needle.
#[test]
fn no_path_reaches_a_desktop_module() {
    let config_root = desktop_path_roots()[0].0.clone();

    // (1) The three named roots, checked per package across the workspace.
    // `archimedes-codes-harness-web` declares its own `pub mod config` (formerly
    // `src/web/config.rs` — `WebConfig`, not the desktop settings module), so
    // `crate::config::` inside `archimedes-codes-harness-web` is its own module; every
    // other package forbids all three roots unconditionally, and desktop
    // `load_settings` / `Settings` remain forbidden everywhere.
    for pkg in workspace_package_roots() {
        let pkg_code = package_code(&pkg);
        let is_web_crate =
            pkg.file_name().and_then(|n| n.to_str()) == Some("archimedes-codes-harness-web");
        for (forbidden, why) in desktop_path_roots() {
            if is_web_crate && forbidden == config_root {
                continue;
            }
            let hits = offenders(&pkg_code, &forbidden);
            assert!(
                hits.is_empty(),
                "`{forbidden}` appears in crate CODE at {hits:?} — {why}. After S5b the \
                 crate has ZERO production edges to the desktop; a path back into it is \
                 the package cycle T5 exists to sever, and `cargo check` will NOT catch \
                 it on its own (the desktop lib still compiles, because the crate is \
                 one of its dependencies — the edge only shows up when the crate is \
                 built as its own package, i.e. exactly what this pin does)."
            );
        }
    }

    // (2) The general rule, checked PER PACKAGE across the whole workspace.
    let mut total_declared = 0usize;
    for pkg in workspace_package_roots() {
        let pkg_code = package_code(&pkg);
        let allowed = declared_modules_in(&pkg);
        total_declared += allowed.len();
        let strays: Vec<(PathBuf, String, String)> = crate_path_segments(&pkg_code)
            .into_iter()
            .filter(|(_, seg, _)| !allowed.iter().any(|m| m == seg))
            .collect();
        assert!(
            strays.is_empty(),
            "crate paths in {} name modules its `lib.rs` does not declare, at {strays:?}. \
             Declared modules: {allowed:?}",
            pkg.display()
        );
    }
    assert!(
        total_declared > 30,
        "parsed only {total_declared} module/re-export declarations across workspace lib.rs files — vacuous"
    );
}

/// The fail-open-proof for the boundary test, in the shape S4 established.
///
/// Without this, a needle that matches nothing is indistinguishable from a clean
/// crate — which is precisely how the six-identifier list managed to look green
/// while `crate::config::Settings` sat in production code.
#[test]
fn the_path_needles_are_the_paths_they_stand_for() {
    // (a) Each assembled needle is the REAL path, character for character.
    let rate: String = ['c', 'r', 'a', 't', 'e'].iter().collect();
    let expected: Vec<String> = ["config", "storage", "open"]
        .iter()
        .map(|root| format!("{rate}::{root}::"))
        .collect();
    let assembled: Vec<String> = desktop_path_roots()
        .into_iter()
        .map(|(needle, _)| needle)
        .collect();
    assert_eq!(
        assembled, expected,
        "an assembled path needle is not the real path — the scan is matching nothing"
    );
    assert_eq!(
        crate_path_prefix(),
        format!("{rate}::"),
        "`crate_path_prefix()` is not the real prefix"
    );

    // (b) The scan FIRES on planted code, in both spellings that matter: the
    //     `use` form and the call-site form.
    // The planted code must not name a forbidden IDENTIFIER literally either —
    // this file is inside the scan's own walk, so a literal here would trip the
    // settings-loader pin it sits next to. Assemble it, as everything else here.
    let loader = settings_loader_name();
    let db = needle('\u{44}', "b");
    for needle in &expected {
        for planted in [
            format!("use {needle}Settings;"),
            format!("fn f() {{ {needle}{loader}(); }}"),
            format!("fn f() {{ let _ = <{needle}{db} as Clone>::clone(&x); }}"),
        ] {
            let sample = vec![(PathBuf::from("planted.rs"), planted.clone())];
            assert_eq!(
                offenders(&sample, needle).len(),
                1,
                "the path scan did not fire on planted `{needle}`: {planted}"
            );
        }
    }

    // (c) The segment extractor FIRES, and reports the intruding root by name —
    //     otherwise half (2) of the boundary test could pass on an empty set.
    let planted = vec![(
        PathBuf::from("planted.rs"),
        format!("use {rate}::agent::worker::WorkerManager;"),
    )];
    let segs = crate_path_segments(&planted);
    assert_eq!(
        segs.len(),
        1,
        "the segment extractor found nothing in a planted desktop path"
    );
    assert_eq!(segs[0].1, "agent", "wrong segment extracted: {segs:?}");

    // (d) And it does NOT fire on a legitimate crate path — the pin must not be
    //     a machine that reports everything, or it will be silenced.
    let clean = vec![(
        PathBuf::from("clean.rs"),
        format!("use {rate}::harness::store::Store;"),
    )];
    let segs = crate_path_segments(&clean);
    assert_eq!(segs.len(), 1);
    assert_eq!(segs[0].1, "harness");
    let allowed = declared_modules_in(Path::new(env!("CARGO_MANIFEST_DIR")));
    assert!(
        allowed.iter().any(|m| m == "harness"),
        "`harness` must be declared in lib.rs or the allow-list is wrong: {allowed:?}"
    );
    assert!(
        !allowed
            .iter()
            .any(|m| m == "agent" || m == "config" || m == "storage" || m == "open"),
        "the allow-list contains a desktop root, so half (2) of the boundary test \
         is disarmed: {allowed:?}"
    );
}

/// The stripper half of the fail-open-proof for the new scan: prose about a
/// forbidden path must be stripped, code carrying one must not be.
#[test]
fn path_prose_is_stripped_but_code_is_not() {
    let roots = desktop_path_roots();
    let config = &roots[0].0;
    let storage = &roots[1].0;
    let loader = settings_loader_name();
    let db = needle('\u{44}', "b");
    let sample = format!(
        "//! This module explains why {config}{loader} stayed desktop.\n\
         // A line comment about {storage}{db} and why it cannot move.\n\
         /* a block comment naming {config}Settings too */\n\
         pub fn reads() -> u32 {{\n    \
         let _ = {config}{loader}();\n    \
         let _ = {storage}{db}::open();\n    \
         0\n}}\n"
    );
    let stripped = strip_comments(&sample);
    assert!(
        !stripped.contains("stayed desktop"),
        "doc prose should be stripped, got:\n{stripped}"
    );
    for needle in [&config, &storage] {
        assert!(
            stripped.contains(needle.as_str()),
            "the comment-stripper swallowed `{needle}` out of a real statement — \
             the boundary pin would then pass vacuously. Stripped:\n{stripped}"
        );
    }
}

/// Ensures the walker opens all SEVEN engine crates (umbrella + 6 members), so no
/// member can silently vanish from the boundary pins.
#[test]
fn workspace_package_roots_sees_all_seven_crates() {
    let roots = workspace_package_roots();
    assert_eq!(
        roots.len(),
        7,
        "expected 7 engine crates (umbrella + 6 members) under `crates/`, found {}: {roots:?}",
        roots.len()
    );
    // The desktop is NOT one of them: it is the thing being kept at arm's length.
    for r in &roots {
        assert!(
            !r.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == "src-tauri"),
            "`src-tauri` must not be policed as an engine crate: {r:?}"
        );
    }
}

/// Mobile purity pin (manifest level): `archimedes-codes-harness-core` and
/// `archimedes-codes-harness-web` are the mobile crate pair (Android + iOS Chat & Mail)
/// and must NEVER depend directly on desktop crates, QuickJS C bindings,
/// `walkdir`, `libc`, or `tokio`'s `process` / `io-std` features.
#[test]
fn mobile_crates_declare_no_desktop_or_subprocess_dependencies() {
    // Siblings of the umbrella crate: `<workspace>/crates/<member>/Cargo.toml`.
    let crates_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the umbrella crate lives inside `crates/`");
    let forbidden_deps = [
        "rquickjs",
        "rquickjs-core",
        "rquickjs-sys",
        "walkdir",
        "libc",
        "archimedes-codes-harness-coding",
        "archimedes-codes-harness-mcp",
        "archimedes-codes-harness-codemode",
        "archimedes-codes-harness-worker",
        "archimedes-codes-harness",
    ];
    for rel in [
        "archimedes-codes-harness-core/Cargo.toml",
        "archimedes-codes-harness-web/Cargo.toml",
    ] {
        let path = crates_dir.join(rel);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let mut section = String::new();
        for raw in text.lines() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line.to_string();
                continue;
            }
            if let Some((key, _)) = line.split_once('=') {
                let key = key.trim();
                assert!(
                    !forbidden_deps.contains(&key),
                    "mobile crate `{rel}` declares forbidden dependency `{key}` in `{section}`"
                );
            }
            if section == "[dependencies]" {
                assert!(
                    !line.contains("\"process\"") && !line.contains("\"io-std\""),
                    "mobile crate `{rel}` enables subprocess/stdio tokio feature in `{section}`: {line}"
                );
            }
        }
    }
}

/// Mobile purity pin (transitive graph): neither
/// `archimedes-codes-harness-core` nor `archimedes-codes-harness-web` may pull QuickJS,
/// `walkdir`, or any desktop-only workspace crate transitively.
///
/// # Why this reads `cargo tree` and NOT `Cargo.lock`
///
/// It used to parse the lock file. That was wrong the moment the engine moved into
/// the desktop workspace, and the reason is a property of the lock FORMAT:
/// `Cargo.lock` FLATTENS target-specific dependencies. `rustls-platform-verifier`
/// (pulled by `reqwest`, which both mobile crates use) lists `jni` unconditionally,
/// and `jni` lists `walkdir` — so a lock walk reports
/// `core -> reqwest -> rustls-platform-verifier -> jni -> walkdir` on every platform.
/// Measured: `cargo tree -e normal -p archimedes-codes-harness-core` has ZERO
/// `walkdir` / `jni` lines, because `jni` is only ever built for Android. The lock
/// cannot express that; cargo's own resolver can.
///
/// So the pin now asks cargo what the graph actually IS for the host, which is the
/// question that matters ("would a mobile build drag in QuickJS or a desktop
/// crate?"). A pin that reddens on a correct tree is worse than no pin: it trains
/// people to ignore it.
///
/// What this gives up, stated plainly: it checks the HOST's resolution, so an
/// Android-only edge would not appear here. That is the right trade — the manifest
/// pin above (`mobile_crates_declare_no_desktop_or_subprocess_dependencies`) is
/// what forbids DECLARELING those crates, and it reads the manifests directly.
#[test]
fn mobile_crate_transitive_lock_graph_excludes_desktop_and_quickjs() {
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("two levels up from the umbrella crate is the workspace root");

    let forbidden = [
        "rquickjs",
        "walkdir",
        "archimedes-codes-harness-coding",
        "archimedes-codes-harness-mcp",
        "archimedes-codes-harness-codemode",
        "archimedes-codes-harness-worker",
        "archimedes-codes-harness",
        // The desktop itself.
        "archimedes ",
    ];

    for pkg in [
        "archimedes-codes-harness-core",
        "archimedes-codes-harness-web",
    ] {
        let out = std::process::Command::new("cargo")
            .args([
                "tree",
                "-e",
                "normal",
                "-p",
                pkg,
                "--frozen",
                "--manifest-path",
            ])
            .arg(workspace_root.join("Cargo.toml"))
            .output()
            .unwrap_or_else(|e| panic!("cargo tree for {pkg}: {e}"));
        assert!(
            out.status.success(),
            "`cargo tree -e normal -p {pkg}` failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let tree = String::from_utf8_lossy(&out.stdout);

        // Vacuity floor: the tree must actually name the crate we asked for and
        // carry a real dependency set, or every absence check below is about
        // nothing.
        let lines: Vec<&str> = tree.lines().collect();
        assert!(
            lines.len() >= 20,
            "`cargo tree -p {pkg}` produced only {} lines — the scan would be vacuous",
            lines.len()
        );
        assert!(
            tree.contains(pkg),
            "`cargo tree -p {pkg}` does not name `{pkg}` — wrong package resolved"
        );

        for banned in forbidden {
            let trimmed = banned.trim();
            let hits: Vec<&str> = lines
                .iter()
                .filter(|l| {
                    // Match the crate NAME, not a substring of a longer name:
                    // `walkdir` must not fire on a hypothetical `walkdir-x`.
                    l.split_whitespace()
                        .any(|tok| tok.trim_end_matches("(*)") == trimmed)
                })
                .copied()
                .collect();
            assert!(
                hits.is_empty(),
                "mobile crate `{pkg}` transitively pulls `{trimmed}`: {hits:?}"
            );
        }
    }
}
