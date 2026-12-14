//! Crate-scoped test helpers: re-exports the shared core helpers
//! (`ENV_LOCK`, `env_lock`, `ScratchDir`, `MemoryStore`, `filesystem_root`,
//! `is_incarnation_stamp`) from `fulcrum-harness-core` and adds the
//! fixture-binary resolvers (`target_debug_dir`, `exe_file_name`, `fixture_bin`).

#[allow(unused_imports)]
pub use fulcrum_harness_core::test_support::{
    env_lock, exe_file_name, filesystem_root, fixture_bin, is_incarnation_stamp, target_debug_dir,
    MemoryStore, ScratchDir, ENV_LOCK,
};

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
