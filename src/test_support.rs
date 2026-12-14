//! Crate-scoped test helpers: re-exports the shared core helpers
//! (`ENV_LOCK`, `env_lock`, `ScratchDir`, `MemoryStore`, `filesystem_root`,
//! `is_incarnation_stamp`) from `fulcrum-harness-core` and adds the
//! fixture-binary resolvers (`target_debug_dir`, `exe_file_name`, `fixture_bin`).

#[allow(unused_imports)]
pub use fulcrum_harness_core::test_support::{
    env_lock, filesystem_root, is_incarnation_stamp, MemoryStore, ScratchDir, ENV_LOCK,
};

#[cfg(test)]
pub(crate) fn target_debug_dir() -> std::path::PathBuf {
    let exe = std::env::current_exe()
        .expect("a test binary has a path — this test-only resolver has no production caller");
    exe.parent()
        .and_then(|deps| deps.parent())
        .expect("the test binary lives in target/debug/deps")
        .to_path_buf()
}

#[cfg(test)]
pub(crate) fn exe_file_name(name: &str, suffix: &str) -> String {
    format!("{name}{suffix}")
}

#[cfg(test)]
pub(crate) fn fixture_bin(name: &str) -> std::path::PathBuf {
    target_debug_dir().join(exe_file_name(name, std::env::consts::EXE_SUFFIX))
}

#[cfg(test)]
mod tests {
    use super::{exe_file_name, fixture_bin, target_debug_dir};

    #[test]
    fn the_fixture_binary_name_carries_the_platform_exe_suffix() {
        assert_eq!(exe_file_name("fake_worker_core", ""), "fake_worker_core");
        assert_eq!(
            exe_file_name("fake_worker_core", ".exe"),
            "fake_worker_core.exe"
        );

        let want_name = exe_file_name("fake_worker_core", std::env::consts::EXE_SUFFIX);
        let p = fixture_bin("fake_worker_core");
        assert_eq!(
            p.file_name().and_then(|n| n.to_str()),
            Some(want_name.as_str())
        );
        assert_eq!(p.parent(), Some(target_debug_dir().as_path()));
        assert!(
            p.is_file(),
            "the resolved fixture binary must exist on disk: {p:?} (cargo builds `{want_name}`)"
        );
    }
}
