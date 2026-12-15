//! Native Linux alert cue playback (ADR 0133 Linux fix).
//!
//! WHY RUST PLAYS THE CUE ON LINUX INSTEAD OF `<audio>`:
//! Inside a Linux AppImage, Tauri's `AppRun` exports `GST_PLUGIN_SYSTEM_PATH_1_0`
//! pointing at a nonexistent `$APPDIR/usr/lib/gstreamer-1.0` directory (Tauri
//! does not bundle GStreamer plugins). Calling `new Audio("/sounds/pop.mp3").play()`
//! in WebKitGTK invokes `WebCore::MediaPlayerPrivateGStreamer::createAudioSink()`,
//! which hits a fatal `abort()` (`SIGABRT`) when no audio sink plugin is found —
//! killing `WebKitWebProcess` and leaving the frameless transparent GTK window
//! alive and completely invisible.
//!
//! Playing the embedded MP3 bytes via a host player (`pw-play` / `paplay` /
//! `ffplay` / `mpg123`) with AppImage env vars scrubbed (`hostenv::for_child()`)
//! keeps audio completely outside WebKitGTK/GStreamer so a missing decoder or
//! audio daemon can never crash the UI.
//!
//! Off Linux, [`play_native`] returns `false` so Windows (WebView2) and macOS
//! (WKWebView) keep using the webview's `<audio>` element unchanged.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const POP_MP3: &[u8] = include_bytes!("../../../public/sounds/pop.mp3");
const CHIME_MP3: &[u8] = include_bytes!("../../../public/sounds/chime.mp3");
const MENTION_MP3: &[u8] = include_bytes!("../../../public/sounds/mention.mp3");
const ALERT_MP3: &[u8] = include_bytes!("../../../public/sounds/alert.mp3");

/// Process-private fallback cache directory used only when neither
/// `dirs::runtime_dir()` nor `dirs::cache_dir()` is available. Held in a
/// `OnceLock` so the randomly-named `0o700` `TempDir` lives for the process
/// lifetime instead of using a predictable path under a shared `/tmp`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
static FALLBACK_DIR: OnceLock<tempfile::TempDir> = OnceLock::new();

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn create_private_fallback_dir() -> std::io::Result<tempfile::TempDir> {
    let created = tempfile::Builder::new()
        .prefix("fulcrum-sounds-")
        .tempdir()?;
    ensure_private_dir(created.path())?;
    Ok(created)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn resolve_fallback_sound_cache_dir(
    slot: &OnceLock<tempfile::TempDir>,
) -> std::io::Result<PathBuf> {
    if let Some(dir) = slot.get() {
        return Ok(dir.path().to_path_buf());
    }
    let created = create_private_fallback_dir()?;
    let dir = slot.get_or_init(|| created);
    Ok(dir.path().to_path_buf())
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn fallback_sound_cache_dir() -> std::io::Result<PathBuf> {
    resolve_fallback_sound_cache_dir(&FALLBACK_DIR)
}

#[cfg(target_os = "linux")]
fn sound_cache_dir() -> std::io::Result<PathBuf> {
    if let Some(base) = dirs::runtime_dir().or_else(dirs::cache_dir) {
        return Ok(base.join("fulcrum-sounds"));
    }
    fallback_sound_cache_dir()
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    if let Ok(meta) = std::fs::symlink_metadata(dir) {
        if meta.file_type().is_symlink() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "refusing to use symlinked sound cache directory",
            ));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir)?;
    }
    Ok(())
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn is_valid_cached_file(path: &Path, expected_len: u64) -> bool {
    // Use `symlink_metadata` so a symlink at `path` is never treated as a valid
    // cached regular file even if its target happens to match `expected_len`.
    std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_file() && m.len() == expected_len)
        .unwrap_or(false)
}

/// Look up the embedded MP3 bytes for a preset id, verbatim (no trimming, no
/// case-folding, no clamping — the same rule as `src/lib/alertSound.ts`).
pub fn preset_bytes(id: &str) -> Option<&'static [u8]> {
    match id {
        "pop" => Some(POP_MP3),
        "chime" => Some(CHIME_MP3),
        "mention" => Some(MENTION_MP3),
        "alert" => Some(ALERT_MP3),
        _ => None,
    }
}

/// Ordered host audio players tried on Linux, with their CLI arguments for `path`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn player_candidates(path: &Path) -> Vec<(&'static str, Vec<OsString>)> {
    let p = path.as_os_str().to_os_string();
    vec![
        ("pw-play", vec![p.clone()]),
        ("paplay", vec![p.clone()]),
        (
            "ffplay",
            vec![
                OsString::from("-nodisp"),
                OsString::from("-autoexit"),
                OsString::from("-loglevel"),
                OsString::from("quiet"),
                p.clone(),
            ],
        ),
        ("mpg123", vec![OsString::from("-q"), p]),
    ]
}

/// Write `bytes` to `<dir>/<id>.mp3` if missing, non-regular, or size-mismatched,
/// returning the path. Uses a private (`0o700` on Unix) directory and a securely
/// randomized `NamedTempFile` (`O_CREAT | O_EXCL`) atomically renamed into place
/// so pre-existing symlinks can never be followed or overwritten.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn cache_sound_file(dir: &Path, id: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    ensure_private_dir(dir)?;
    let path = dir.join(format!("{id}.mp3"));
    let expected_len = bytes.len() as u64;
    if !is_valid_cached_file(&path, expected_len) {
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(bytes)?;
        tmp.flush()?;
        match tmp.persist(&path) {
            Ok(_) => {}
            Err(err)
                if err.error.kind() == std::io::ErrorKind::AlreadyExists
                    && is_valid_cached_file(&path, expected_len) => {}
            Err(err) => return Err(err.error),
        }
    }
    Ok(path)
}

/// Try each `(bin, args)` candidate in order with `patch` applied, stopping at
/// the first one that exits with status 0. Returns `Some(bin)` for the player
/// that succeeded, or `None` when every candidate failed to spawn or exited
/// non-zero.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn run_first_succeeding_player<'a>(
    candidates: &[(&'a str, Vec<OsString>)],
    patch: &crate::agent::hostenv::EnvPatch,
) -> Option<&'a str> {
    use std::process::Stdio;

    for (bin, args) in candidates {
        let mut cmd = crate::agent::childproc::command_std(bin);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        patch.apply_std(&mut cmd);
        match cmd.status() {
            Ok(status) if status.success() => return Some(*bin),
            Ok(status) => {
                crate::agent::debuglog::log(&format!(
                    "attention: sound: {bin} exited with {status}"
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                crate::agent::debuglog::log(&format!("attention: sound: {bin} failed: {e}"));
            }
        }
    }
    None
}

/// Play a preset alert cue natively if supported on this OS.
///
/// Returns `true` when this OS owns playback (Linux — including silent/unknown
/// ids so the renderer never falls back to WebKitGTK `<audio>`), and `false` on
/// Windows/macOS where the webview handles `<audio>` directly.
pub fn play_native(id: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        let Some(bytes) = preset_bytes(id) else {
            return true;
        };
        let id_owned = id.to_string();
        std::thread::spawn(move || {
            play_linux_blocking(&id_owned, bytes);
        });
        true
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = id;
        false
    }
}

#[cfg(target_os = "linux")]
fn play_linux_blocking(id: &str, bytes: &[u8]) {
    let dir = match sound_cache_dir() {
        Ok(d) => d,
        Err(e) => {
            crate::agent::debuglog::log(&format!(
                "attention: sound: failed to resolve cache dir for {id}.mp3: {e}"
            ));
            return;
        }
    };
    let path = match cache_sound_file(&dir, id, bytes) {
        Ok(p) => p,
        Err(e) => {
            crate::agent::debuglog::log(&format!(
                "attention: sound: failed to stage {id}.mp3: {e}"
            ));
            return;
        }
    };

    let patch = crate::agent::hostenv::for_child();
    let candidates = player_candidates(&path);
    if run_first_succeeding_player(&candidates, patch).is_none() {
        crate::agent::debuglog::log(&format!(
            "attention: sound: no supported audio player succeeded for {id}"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_bytes_matches_the_three_shipped_clips_verbatim() {
        assert!(preset_bytes("pop").is_some_and(|b| !b.is_empty()));
        assert!(preset_bytes("chime").is_some_and(|b| !b.is_empty()));
        assert!(preset_bytes("mention").is_some_and(|b| !b.is_empty()));
        assert!(preset_bytes("alert").is_some_and(|b| !b.is_empty()));
        for silent in ["system", "none", "", "Pop", "pop ", "bell", "../pop"] {
            assert!(
                preset_bytes(silent).is_none(),
                "unexpected preset match for {silent:?}"
            );
        }
    }

    #[test]
    fn player_candidates_prefers_pw_play_then_paplay_then_fallbacks() {
        let p = Path::new("/run/user/1000/fulcrum-sounds/pop.mp3");
        let list = player_candidates(p);
        let bins: Vec<&str> = list.iter().map(|(b, _)| *b).collect();
        assert_eq!(bins, vec!["pw-play", "paplay", "ffplay", "mpg123"]);
        assert_eq!(list[0].1, vec![OsString::from(p)]);
        assert_eq!(list[1].1, vec![OsString::from(p)]);
    }

    #[test]
    fn cache_sound_file_writes_and_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("sounds");
        let p1 = cache_sound_file(&dir, "pop", POP_MP3).unwrap();
        assert_eq!(std::fs::read(&p1).unwrap(), POP_MP3);
        let p2 = cache_sound_file(&dir, "pop", POP_MP3).unwrap();
        assert_eq!(p1, p2);
        assert_eq!(std::fs::read(&p2).unwrap(), POP_MP3);
    }

    #[test]
    fn fallback_sound_cache_dir_is_private_and_stable() {
        // Use a test-local `OnceLock` instead of the process-global
        // `FALLBACK_DIR` static: Rust never runs `Drop` on `static` items at
        // exit, so populating `FALLBACK_DIR` in a test leaks an
        // `fulcrum-sounds-*` directory in `/tmp` past process exit.
        let slot = OnceLock::new();
        let d1 = resolve_fallback_sound_cache_dir(&slot).unwrap();
        let d2 = resolve_fallback_sound_cache_dir(&slot).unwrap();
        assert_eq!(d1, d2);
        assert!(d1.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::symlink_metadata(&d1).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700);
        }
        drop(slot);
        assert!(!d1.exists(), "fallback TempDir should clean up on drop");
    }

    #[cfg(unix)]
    #[test]
    fn cache_sound_file_enforces_0700_and_never_follows_symlinks() {
        use std::os::unix::fs::{symlink, PermissionsExt};

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("sounds");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();

        // Pre-plant a symlink at the target filename pointing at a victim file
        // whose length matches the payload — `cache_sound_file` must replace
        // the symlink itself and leave the victim file completely untouched.
        let payload = b"audio-bytes";
        let victim = tmp.path().join("victim.txt");
        std::fs::write(&victim, b"0123456789!").unwrap();
        assert_eq!(
            std::fs::metadata(&victim).unwrap().len(),
            payload.len() as u64
        );

        let target = dir.join("pop.mp3");
        symlink(&victim, &target).unwrap();

        let written = cache_sound_file(&dir, "pop", payload).unwrap();
        assert_eq!(written, target);
        assert_eq!(std::fs::read(&victim).unwrap(), b"0123456789!");
        assert!(std::fs::symlink_metadata(&written)
            .unwrap()
            .file_type()
            .is_file());
        assert_eq!(std::fs::read(&written).unwrap(), payload);

        let dir_mode = std::fs::symlink_metadata(&dir)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(dir_mode, 0o700);

        // Refuses a symlinked cache directory outright.
        let real_other = tmp.path().join("other");
        std::fs::create_dir_all(&real_other).unwrap();
        let symlinked_dir = tmp.path().join("linked-dir");
        symlink(&real_other, &symlinked_dir).unwrap();
        let err = cache_sound_file(&symlinked_dir, "pop", payload).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        assert!(!real_other.join("pop.mp3").exists());
    }

    #[cfg(unix)]
    #[test]
    fn run_first_succeeding_player_falls_back_after_missing_or_failing_command() {
        let patch = crate::agent::hostenv::EnvPatch::default();
        let candidates = vec![
            ("__fulcrum_missing_audio_player__", vec![]),
            ("false", vec![]),
            ("true", vec![]),
            ("false", vec![]),
        ];
        assert_eq!(
            run_first_succeeding_player(&candidates, &patch),
            Some("true")
        );

        let all_fail = vec![
            ("__fulcrum_missing_audio_player__", vec![]),
            ("false", vec![]),
        ];
        assert_eq!(run_first_succeeding_player(&all_fail, &patch), None);
    }

    #[test]
    fn play_native_returns_true_on_linux_even_for_silent_ids() {
        // On Linux, `play_native` owns the decision for every id (including
        // silent ones) so the renderer never falls back to WebKitGTK `<audio>`.
        assert_eq!(play_native("none"), cfg!(target_os = "linux"));
        assert_eq!(play_native("system"), cfg!(target_os = "linux"));
        assert_eq!(play_native("unknown"), cfg!(target_os = "linux"));
    }
}
