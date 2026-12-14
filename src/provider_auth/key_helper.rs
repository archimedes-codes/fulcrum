//! `!command` key helpers (issue #129): an `api_key` starting with `!` names a
//! helper PROGRAM whose stdout (trimmed) is the bearer token. NO shell, NO
//! metacharacters, fail-closed (never dispatch through an interpreter).
//!
//! Spawning is delegated through the [`KeyHelperRunner`] seam so
//! `fulcrum-harness-core` stays free of subprocess crates on mobile, while
//! desktop injects `ChildprocKeyHelperRunner` (which routes through the
//! single-constructor `childproc` policy, ADR 0060).
//!
//! The execution contract, in order (every step fail-closed):
//!
//! 1. strip the leading `!`; an empty/whitespace-only remainder is `Err`;
//! 2. scan the WHOLE REMAINDER for a shell metacharacter BEFORE any split — a
//!    value that merely LOOKS like a shell command is refused outright;
//! 3. split on whitespace into argv (v1 contract: **no quoting processing** — an
//!    argument that must contain a space is unsupported by design, because
//!    adding quote handling is how a parser starts disagreeing with a shell);
//! 4. reject the executed program (the FIRST argv token) when it targets
//!    `.cmd`/`.bat` or names a shell dispatcher (`cmd`, `sh`, `powershell`, …);
//! 5. spawn with NO shell, closed stdin, piped stdout/stderr, `kill_on_drop`;
//! 6. run under [`HELPER_TIMEOUT`];
//! 7. decode stdout (bounded, UTF-8, trimmed) — a non-zero exit, an over-long,
//!    non-UTF-8 or empty output is `Err`.
//!
//! Two deliberate scopes, both pinned by tests:
//!
//! * The metacharacter rejection (step 2) is NOT an injection defence — with no
//!   shell there is no injection vector in the first place. It is the spec's
//!   fail-closed stance: a credential field that reads like a shell pipeline is
//!   a misconfiguration, and refusing it is cheaper than reasoning about it.
//! * Program rejection (step 4) covers the FIRST argv token ONLY, because that
//!   is the only token the spawn executes. `.cmd`/`cmd` appearing in ARGUMENT
//!   position is data handed to a harmless program (`!echo helper.cmd`), and
//!   rejecting it would refuse legitimate helpers without closing any hole — a
//!   helper that could dispatch a string would have to name the dispatcher
//!   first, which step 4 does refuse.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;
use std::time::Duration;

/// Output returned by a [`KeyHelperRunner`]. Pure data so `fulcrum-harness-core`
/// never depends on `tokio::process` or `childproc`.
#[derive(Debug, Clone)]
pub struct KeyHelperOutput {
    pub success: bool,
    pub status_display: String,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Platform seam for spawning a validated `!command` key helper.
///
/// Desktop installs `ChildprocKeyHelperRunner` (which owns `CREATE_NO_WINDOW`
/// and `closed_stdin`); mobile leaves this unset so `fulcrum-harness-core`
/// stays 100% free of subprocess execution and `libc`.
pub trait KeyHelperRunner: Send + Sync {
    fn run_program(
        &self,
        program: &str,
        args: &[String],
        timeout: Duration,
    ) -> Pin<Box<dyn Future<Output = Result<KeyHelperOutput, String>> + Send>>;
}

static DEFAULT_RUNNER: OnceLock<std::sync::Arc<dyn KeyHelperRunner>> = OnceLock::new();

/// Install the process-wide default [`KeyHelperRunner`] used by [`run`] and
/// [`super::resolve_bearer`] when no explicit runner is passed. Idempotent
/// (`OnceLock`): subsequent calls are ignored.
pub fn install_default_runner(runner: std::sync::Arc<dyn KeyHelperRunner>) {
    let _ = DEFAULT_RUNNER.set(runner);
}

pub(crate) fn default_runner() -> Option<&'static dyn KeyHelperRunner> {
    DEFAULT_RUNNER.get().map(|r| r.as_ref())
}

/// The helper must finish within 10 s (the spec's timeout).
pub const HELPER_TIMEOUT: Duration = Duration::from_secs(10);
/// A token generator is small; a runaway helper's output is capped.
pub const MAX_HELPER_OUTPUT_BYTES: usize = 64 * 1024;
/// How much of a failed helper's stderr is echoed into the error (a diagnostic
/// hint, never a payload).
const MAX_STDERR_DIAGNOSTIC_BYTES: usize = 4 * 1024;
/// The shell metacharacters rejected ANYWHERE in the command line (fail-closed;
/// listed verbatim in the spec): `; & | < > ` ` $ ( ) { }`.
pub const REJECTED_METACHARACTERS: &[char] =
    &[';', '&', '|', '<', '>', '`', '$', '(', ')', '{', '}'];
/// Programs that dispatch a STRING through an interpreter — a `!cmd /c …` argv
/// is itself a shell invocation, so fail-closed covers the name, not just the
/// file extension.
pub const REJECTED_INTERPRETERS: &[&str] = &[
    "cmd",
    "cmd.exe",
    "powershell",
    "pwsh",
    "wsl",
    "bash",
    "sh",
    "zsh",
    "dash",
    "fish",
    "ksh",
    "csh",
];

/// Run the helper named by the `!`-prefixed `api_key` using the installed
/// default [`KeyHelperRunner`]. Returns `Err` on any rejection, missing runner,
/// failure, timeout, or empty output.
pub async fn run(api_key: &str) -> Result<String, String> {
    run_with_optional_runner(api_key, HELPER_TIMEOUT, default_runner()).await
}

/// Run the helper with an explicit [`KeyHelperRunner`] under [`HELPER_TIMEOUT`].
pub async fn run_with_runner(
    api_key: &str,
    runner: &dyn KeyHelperRunner,
) -> Result<String, String> {
    run_with_timeout_and_runner(api_key, HELPER_TIMEOUT, runner).await
}

/// Run the helper with an explicit [`KeyHelperRunner`] and deadline.
///
/// Preferred in callers that avoid process-global state (and for mobile/tests
/// where `runner` can be a test stub).
pub async fn run_with_timeout_and_runner(
    api_key: &str,
    timeout: Duration,
    runner: &dyn KeyHelperRunner,
) -> Result<String, String> {
    run_with_optional_runner(api_key, timeout, Some(runner)).await
}

/// Shared implementation that validates steps 1–4 before consulting `runner`,
/// so malformed or forbidden `!command` entries fail with the same rejection
/// diagnostics on platforms where no subprocess runner is installed.
pub async fn run_with_optional_runner(
    api_key: &str,
    timeout: Duration,
    runner: Option<&dyn KeyHelperRunner>,
) -> Result<String, String> {
    let remainder = api_key.strip_prefix('!').unwrap_or(api_key);

    // Step 1 — an empty (or whitespace-only) remainder names no program.
    if remainder.trim().is_empty() {
        return Err("key helper rejected: empty command after the `!` prefix".to_string());
    }

    // Step 2 — the WHOLE-remainder metacharacter scan, BEFORE any split, so a
    // metacharacter glued to the program name (`!touch<marker>`) is caught here
    // and never reaches argv at all.
    if let Some(c) = remainder
        .chars()
        .find(|c| REJECTED_METACHARACTERS.contains(c))
    {
        return Err(format!(
            "key helper rejected: shell metacharacter '{c}' in command"
        ));
    }

    // Step 3 — the whitespace argv contract (no quoting; module doc).
    let tokens = split_argv(remainder);
    let Some(program) = tokens.first() else {
        // Unreachable after step 1, but the type cannot see that.
        return Err("key helper rejected: empty command after the `!` prefix".to_string());
    };

    // Step 4 — the executed program only (see the module doc's second scope).
    reject_program(program)?;

    // Steps 5–6 — spawn via the injected runner under the deadline.
    let Some(runner) = runner else {
        return Err(
            "key helper execution is not available on this platform (no KeyHelperRunner installed)"
                .to_string(),
        );
    };
    let output = runner.run_program(program, &tokens[1..], timeout).await?;

    // Step 7 — the output, fail-closed.
    decode_output(program, output)
}

/// The whitespace split (step 3), exposed for the pure unit test.
fn split_argv(remainder: &str) -> Vec<String> {
    remainder.split_whitespace().map(String::from).collect()
}

/// Trim a helper's stdout into a token (step 7's shape), exposed for the pure
/// unit test.
fn trim_token(stdout: &[u8]) -> Result<String, String> {
    if stdout.len() > MAX_HELPER_OUTPUT_BYTES {
        return Err(format!(
            "key helper produced {} bytes of output (limit {})",
            stdout.len(),
            MAX_HELPER_OUTPUT_BYTES
        ));
    }
    let text = std::str::from_utf8(stdout)
        .map_err(|_| "key helper produced output that is not valid UTF-8 (a token is text)")?
        .trim()
        .to_string();
    if text.is_empty() {
        return Err("key helper produced no output".to_string());
    }
    Ok(text)
}

/// Step 4: reject the executed program by extension or by interpreter name.
fn reject_program(program: &str) -> Result<(), String> {
    let lower = program.to_ascii_lowercase();
    // Take the FILE NAME off any path so `!C:\tools\helper.bat` and
    // `!./bin/helper.CMD` are both caught by the extension rule.
    let file_name = lower.rsplit(['/', '\\']).next().unwrap_or(lower.as_str());
    if file_name.ends_with(".cmd") || file_name.ends_with(".bat") {
        return Err(
            "key helper rejected: .cmd/.bat targets are not executed (no shell dispatch)"
                .to_string(),
        );
    }
    // The file STEM (extension off) against the dispatcher list, so a `sh`
    // named `sh.exe` — or a plain `sh` — is refused either way.
    let stem = match file_name.rfind('.') {
        Some(idx) if idx > 0 => &file_name[..idx],
        _ => file_name,
    };
    if REJECTED_INTERPRETERS.contains(&file_name) || REJECTED_INTERPRETERS.contains(&stem) {
        return Err(format!(
            "key helper rejected: shell dispatcher '{program}' is not a key helper"
        ));
    }
    Ok(())
}

/// Step 7: turn a finished child's output into the token, or into a diagnostic.
fn decode_output(program: &str, output: KeyHelperOutput) -> Result<String, String> {
    if !output.success {
        // The exit status is the fact; the stderr is a bounded hint.
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stderr: String = stderr.chars().take(MAX_STDERR_DIAGNOSTIC_BYTES).collect();
        let stderr = stderr.trim();
        return Err(if stderr.is_empty() {
            format!(
                "key helper '{program}' exited with {}",
                output.status_display
            )
        } else {
            format!(
                "key helper '{program}' exited with {}: {stderr}",
                output.status_display
            )
        });
    }
    trim_token(&output.stdout).map_err(|e| format!("key helper '{program}': {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct StubRunner {
        calls: Arc<AtomicUsize>,
        result: Result<KeyHelperOutput, String>,
    }

    impl KeyHelperRunner for StubRunner {
        fn run_program(
            &self,
            _program: &str,
            _args: &[String],
            _timeout: Duration,
        ) -> Pin<Box<dyn Future<Output = Result<KeyHelperOutput, String>> + Send>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let res = self.result.clone();
            Box::pin(async move { res })
        }
    }

    #[test]
    fn strips_the_bang_and_splits_argv_on_whitespace() {
        assert_eq!(
            split_argv("vault read -field=token secret/litellm"),
            vec![
                "vault".to_string(),
                "read".to_string(),
                "-field=token".to_string(),
                "secret/litellm".to_string()
            ]
        );
        assert_eq!(
            split_argv("  echo\t\ttok   "),
            vec!["echo".to_string(), "tok".to_string()]
        );
    }

    #[test]
    fn trims_the_token_and_rejects_an_empty_or_oversized_one() {
        assert_eq!(trim_token(b"  tok\n\r").unwrap(), "tok");
        assert!(trim_token(b"   \n").is_err(), "blank output is no token");
        assert!(trim_token(b"").is_err());
        let big = vec![b'x'; MAX_HELPER_OUTPUT_BYTES + 1];
        let err = trim_token(&big).expect_err("a runaway helper's output is capped");
        assert!(err.contains("limit"), "{err}");
        assert!(trim_token(b"\xff\xfe").is_err(), "a token is UTF-8 text");
    }

    #[tokio::test]
    async fn rejects_each_shell_metacharacter_before_calling_runner() {
        let calls = Arc::new(AtomicUsize::new(0));
        let runner = StubRunner {
            calls: calls.clone(),
            result: Ok(KeyHelperOutput {
                success: true,
                status_display: "0".into(),
                stdout: b"tok\n".to_vec(),
                stderr: Vec::new(),
            }),
        };
        for &ch in REJECTED_METACHARACTERS {
            let cmd = format!("!echo a{ch}b");
            let err = run_with_runner(&cmd, &runner)
                .await
                .expect_err("{cmd} must be rejected");
            assert!(
                err.contains("metacharacter"),
                "{cmd} must be rejected as a metacharacter: {err}"
            );
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn rejects_cmd_and_bat_targets_by_extension() {
        for cmd in [
            r"!C:\tools\helper.bat",
            "!helper.cmd",
            "!helper.BAT",
            r"!./bin/HELPER.cmd",
        ] {
            let err = run_with_optional_runner(cmd, HELPER_TIMEOUT, None)
                .await
                .expect_err("{cmd} must be rejected");
            assert!(err.contains(".cmd/.bat"), "{cmd}: {err}");
        }
    }

    #[tokio::test]
    async fn rejects_shell_dispatcher_programs() {
        for cmd in [
            "!cmd /c whoami",
            "!cmd.exe /c whoami",
            "!powershell -Command x",
            "!pwsh -Command x",
            "!sh -c x",
            "!bash -c x",
            "!zsh -c x",
            "!wsl echo tok",
        ] {
            let err = run_with_optional_runner(cmd, HELPER_TIMEOUT, None)
                .await
                .expect_err("{cmd} must be rejected");
            assert!(err.contains("dispatcher"), "{cmd}: {err}");
        }
    }

    #[tokio::test]
    async fn rejects_an_empty_or_bang_only_command() {
        for cmd in ["!", "!   ", "!  \t "] {
            let err = run_with_optional_runner(cmd, HELPER_TIMEOUT, None)
                .await
                .expect_err("{cmd} must be rejected");
            assert!(err.contains("empty command"), "{cmd}: {err}");
        }
    }

    #[tokio::test]
    async fn without_a_runner_valid_helper_fails_closed_cleanly() {
        let err = run_with_optional_runner("!echo tok", HELPER_TIMEOUT, None)
            .await
            .expect_err("no runner installed must fail closed");
        assert!(err.contains("no KeyHelperRunner installed"), "{err}");
    }

    #[tokio::test]
    async fn runner_success_and_error_paths_decode_fail_closed() {
        let ok_runner = StubRunner {
            calls: Arc::new(AtomicUsize::new(0)),
            result: Ok(KeyHelperOutput {
                success: true,
                status_display: "exit status: 0".into(),
                stdout: b"  secret-token \n".to_vec(),
                stderr: Vec::new(),
            }),
        };
        assert_eq!(
            run_with_runner("!vault read token", &ok_runner)
                .await
                .unwrap(),
            "secret-token"
        );
        assert_eq!(ok_runner.calls.load(Ordering::SeqCst), 1);

        let nonzero = StubRunner {
            calls: Arc::new(AtomicUsize::new(0)),
            result: Ok(KeyHelperOutput {
                success: false,
                status_display: "exit status: 1".into(),
                stdout: Vec::new(),
                stderr: b"permission denied".to_vec(),
            }),
        };
        let err = run_with_runner("!vault read token", &nonzero)
            .await
            .expect_err("nonzero exit is an error");
        assert!(err.contains("exit status: 1"), "{err}");
        assert!(err.contains("permission denied"), "{err}");
    }

    #[test]
    fn the_census_shape_holds_no_shell_and_no_raw_command() {
        // `key_helper.rs` lives in `fulcrum-harness-core` and must stay free
        // of raw process constructors, creation flags, shell tails, and direct
        // `tokio::process` / `childproc` edges — spawning is delegated via
        // `KeyHelperRunner::run_program`.
        let src = include_str!("key_helper.rs");
        let region = src.split("#[cfg(test)]").next().unwrap_or(src);
        let code: String = region
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let raw_ctor = format!("{}::{}", "Command", "new");
        let flags = format!("creation_{}", "flags");
        let no_window = format!("create_no_{}", "window");
        let shell_tail = format!("append_{}c", "cmd_");
        let tokio_proc = format!("tokio::{}", "process");
        assert!(!code.contains(&raw_ctor), "no raw Command in core");
        assert!(!code.contains(&flags), "no creation_flags in core");
        assert!(!code.contains(&no_window), "no CREATE_NO_WINDOW in core");
        assert!(!code.contains(&shell_tail), "no shell-string shape here");
        assert!(!code.contains(&tokio_proc), "no tokio::process in core");
        assert!(code.contains("runner.run_program("));
    }
}
