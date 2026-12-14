//! Desktop [`fulcrum_harness_core::provider_auth::key_helper::KeyHelperRunner`] backed by
//! [`crate::childproc::command`] and [`crate::childproc::closed_stdin`].
//!
//! Keeping this implementation outside `provider_auth::key_helper` lets
//! `fulcrum-harness-core` stay 100% free of `tokio::process` and `libc` (for
//! mobile targets), while keeping the `childproc` single-constructor /
//! `CREATE_NO_WINDOW` invariant intact on desktop.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use crate::childproc;
use fulcrum_harness_core::provider_auth::key_helper::{KeyHelperOutput, KeyHelperRunner};

/// Desktop implementation of [`KeyHelperRunner`] backed by
/// [`childproc::command`] + [`childproc::closed_stdin`].
pub struct ChildprocKeyHelperRunner;

impl KeyHelperRunner for ChildprocKeyHelperRunner {
    fn run_program(
        &self,
        program: &str,
        args: &[String],
        timeout: Duration,
    ) -> Pin<Box<dyn Future<Output = Result<KeyHelperOutput, String>> + Send>> {
        let program = program.to_string();
        let args = args.to_vec();
        Box::pin(async move {
            let mut cmd = childproc::command(&program);
            cmd.args(&args);
            childproc::closed_stdin(&mut cmd);
            cmd.stdout(std::process::Stdio::piped());
            cmd.stderr(std::process::Stdio::piped());
            cmd.kill_on_drop(true);
            match tokio::time::timeout(timeout, cmd.output()).await {
                Err(_elapsed) => Err(format!(
                    "key helper '{}' timed out after {}s",
                    program,
                    timeout.as_secs()
                )),
                Ok(Err(e)) => Err(format!("key helper '{program}' failed to start: {e}")),
                Ok(Ok(output)) => Ok(KeyHelperOutput {
                    success: output.status.success(),
                    status_display: output.status.to_string(),
                    stdout: output.stdout,
                    stderr: output.stderr,
                }),
            }
        })
    }
}

/// Idempotently installs [`ChildprocKeyHelperRunner`] as the process-wide
/// default [`KeyHelperRunner`] for `provider_auth::key_helper::run`.
pub fn ensure_default_key_helper_runner() {
    fulcrum_harness_core::provider_auth::key_helper::install_default_runner(Arc::new(
        ChildprocKeyHelperRunner,
    ));
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use super::*;
    #[cfg(unix)]
    use fulcrum_harness_core::provider_auth::key_helper::{
        run_with_runner, run_with_timeout_and_runner, HELPER_TIMEOUT, REJECTED_METACHARACTERS,
    };
    #[cfg(unix)]
    use fulcrum_harness_core::test_support::ScratchDir;

    #[cfg(unix)]
    fn exit_program(name: &str) -> String {
        let dir = if cfg!(target_os = "macos") {
            "/usr/bin"
        } else {
            "/bin"
        };
        let path = format!("{dir}/{name}");
        assert!(std::path::Path::new(&path).exists(), "{path} must exist");
        path
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn executes_a_bare_program_and_returns_trimmed_stdout() {
        assert_eq!(
            run_with_runner("!echo tok", &ChildprocKeyHelperRunner)
                .await
                .unwrap(),
            "tok"
        );
        assert_eq!(
            run_with_runner("!printf %s a-b", &ChildprocKeyHelperRunner)
                .await
                .unwrap(),
            "a-b"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn metacharacters_never_spawn_a_subprocess() {
        let dir = ScratchDir::in_env_temp("-t2a-keyhelper", "metachar");
        let marker = dir.path().join("marker");
        let marker_path = marker.display().to_string();
        for &ch in REJECTED_METACHARACTERS {
            let cmd = format!("!echo a{ch}b");
            let err = run_with_runner(&cmd, &ChildprocKeyHelperRunner)
                .await
                .expect_err("{cmd} must be rejected");
            assert!(err.contains("metacharacter"), "{cmd}: {err}");
        }
        let glued_semicolon = format!("!touch;{marker_path}");
        let err = run_with_runner(&glued_semicolon, &ChildprocKeyHelperRunner)
            .await
            .expect_err("a `;` glued to the program name is rejected");
        assert!(err.contains("metacharacter"), "{err}");
        assert!(
            !marker.exists(),
            "the metacharacter scan must reject BEFORE spawning: {marker_path}"
        );
        let glued_redirect = format!("!touch<{marker_path}");
        let err = run_with_runner(&glued_redirect, &ChildprocKeyHelperRunner)
            .await
            .expect_err("a `<` glued to the program name is rejected");
        assert!(err.contains("metacharacter"), "{err}");
        assert!(
            !marker.exists(),
            "the metacharacter scan must reject BEFORE spawning: {marker_path}"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn fails_closed_on_empty_stdout() {
        let helper = format!("!{}", exit_program("true"));
        let err = run_with_runner(&helper, &ChildprocKeyHelperRunner)
            .await
            .expect_err("no output is no token");
        assert!(err.contains("no output"), "{err}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn reports_a_nonzero_exit() {
        let helper = format!("!{}", exit_program("false"));
        let err = run_with_runner(&helper, &ChildprocKeyHelperRunner)
            .await
            .expect_err("a failing helper is an Err");
        assert!(err.contains("exited with"), "{err}");
        assert!(err.contains("exit status"), "{err}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn reports_a_spawn_failure_for_an_unknown_program() {
        let err = run_with_runner(
            "!definitely-not-a-real-key-helper-xyz",
            &ChildprocKeyHelperRunner,
        )
        .await
        .expect_err("an unknown program is an Err");
        assert!(err.contains("failed to start"), "{err}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn times_out_and_kills_the_child() {
        assert_eq!(HELPER_TIMEOUT, Duration::from_secs(10));
        let started = std::time::Instant::now();
        let err = run_with_timeout_and_runner(
            "!sleep 30",
            Duration::from_secs(1),
            &ChildprocKeyHelperRunner,
        )
        .await
        .expect_err("a hung helper must time out");
        let elapsed = started.elapsed();
        assert!(err.contains("timed out"), "{err}");
        assert!(
            elapsed < Duration::from_secs(5),
            "the deadline must have teeth (kill_on_drop reaps), not wait for the \
             child to finish: {elapsed:?}"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_cmd_shaped_string_in_a_non_first_argument_position_is_not_the_target() {
        assert_eq!(
            run_with_runner("!echo helper.cmd", &ChildprocKeyHelperRunner)
                .await
                .unwrap(),
            "helper.cmd"
        );
        assert_eq!(
            run_with_runner("!echo cmd", &ChildprocKeyHelperRunner)
                .await
                .unwrap(),
            "cmd"
        );
        assert!(run_with_runner("!helper.cmd", &ChildprocKeyHelperRunner)
            .await
            .is_err());
        assert!(run_with_runner("!cmd", &ChildprocKeyHelperRunner)
            .await
            .is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_stdin_blocking_helper_sees_eof_instead_of_hanging() {
        let started = std::time::Instant::now();
        let err = run_with_runner("!cat", &ChildprocKeyHelperRunner)
            .await
            .expect_err("`cat` with closed stdin yields no token");
        assert!(err.contains("no output"), "{err}");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "closed stdin must EOF immediately, not hit the deadline: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn the_census_shape_holds_no_shell_and_no_raw_command() {
        let src = include_str!("key_helper_runner.rs");
        let code = src.split("#[cfg(test)]").next().unwrap_or(src);
        let raw_ctor = format!("{}::{}", "Command", "new");
        let flags = format!("creation_{}", "flags");
        let no_window = format!("create_no_{}", "window");
        let shell_tail = format!("append_{}c", "cmd_");
        assert!(!code.contains(&raw_ctor), "route through childproc");
        assert!(!code.contains(&flags), "childproc owns the flags");
        assert!(!code.contains(&no_window), "childproc owns the flags");
        assert!(!code.contains(&shell_tail), "no shell-string shape here");
        assert!(code.contains("childproc::command"));
        assert!(code.contains("childproc::closed_stdin"));
    }
}
