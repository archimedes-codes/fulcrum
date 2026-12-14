//! Build-contract integration test for `fulcrum-harness-mcp`'s fixture binary
//! (`fake_mcp_stdio_core`).
//!
//! Cargo only materialises a package's `[[bin]]` targets at the top of
//! `target/debug/` when the package has an integration-test target. Deleting
//! this file causes `mcp::{stdio,tool,manager}` lib tests to fail with `ENOENT`
//! on any cold `target/` checkout.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const EXE_SUFFIX: &str = std::env::consts::EXE_SUFFIX;
const MCP_BIN: &str = "fake_mcp_stdio_core";

fn target_debug_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("a test binary has a path");
    exe.parent()
        .and_then(|deps| deps.parent())
        .expect("the test binary lives in target/debug/deps")
        .to_path_buf()
}

fn bin_path(name: &str) -> PathBuf {
    target_debug_dir().join(format!("{name}{EXE_SUFFIX}"))
}

#[test]
fn mcp_fixture_bin_is_built_where_the_crate_resolves_it() {
    let path = bin_path(MCP_BIN);
    assert!(
        path.is_file(),
        "`{MCP_BIN}{EXE_SUFFIX}` is not at {} — MCP stdio tests would fail with ENOENT",
        path.display()
    );
}

#[test]
fn the_mcp_fixture_drains_stdin_and_exits_zero() {
    let mut child = Command::new(bin_path(MCP_BIN))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("spawning {MCP_BIN}: {e}"));

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.flush();
        drop(stdin);
    }

    let status = child
        .wait()
        .expect("the MCP fixture exits once stdin closes");
    assert!(
        status.success(),
        "the MCP fixture exited {status:?} on stdin EOF"
    );
}
