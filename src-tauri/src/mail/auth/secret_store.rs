//! Credential persistence: OS keyring first, `0600` JSON file as fallback.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::mail::error::MailError;
use crate::mail::types::AuthKind;

const KEYRING_SERVICE: &str = "codes.archimedes.mail";
/// Prefix marking "the keyring itself is unusable here" (vs a per-entry error).
const KEYRING_UNAVAILABLE: &str = "keyring unavailable: ";

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredCredential {
    pub auth_kind: AuthKind,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at_ms: Option<i64>,
    pub client_id: Option<String>,
    pub token_endpoint: Option<String>,
    pub revocation_endpoint: Option<String>,
    #[serde(default)]
    pub resource: Option<String>,
}

impl std::fmt::Debug for StoredCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredCredential")
            .field("auth_kind", &self.auth_kind)
            .field("access_token", &"[REDACTED]")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "[REDACTED]"),
            )
            .field("expires_at_ms", &self.expires_at_ms)
            .field("client_id", &self.client_id)
            .field("token_endpoint", &self.token_endpoint)
            .field("revocation_endpoint", &self.revocation_endpoint)
            .field("resource", &self.resource)
            .finish()
    }
}

pub trait SecretStore: Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn get(&self, account_id: &str) -> Result<Option<StoredCredential>, MailError>;
    fn set(&self, account_id: &str, cred: &StoredCredential) -> Result<(), MailError>;
    fn delete(&self, account_id: &str) -> Result<(), MailError>;
}

fn storage<E: std::fmt::Display>(e: E) -> MailError {
    MailError::Storage(e.to_string())
}

// ── OS keyring ──────────────────────────────────────────────────────────

pub struct KeyringSecretStore;

impl KeyringSecretStore {
    fn entry(account_id: &str) -> Result<keyring::Entry, MailError> {
        keyring::Entry::new(KEYRING_SERVICE, account_id).map_err(map_keyring)
    }
}

fn map_keyring(e: keyring::Error) -> MailError {
    match e {
        keyring::Error::PlatformFailure(_) | keyring::Error::NoStorageAccess(_) => {
            MailError::Storage(format!("{KEYRING_UNAVAILABLE}{e}"))
        }
        other => storage(other),
    }
}

impl SecretStore for KeyringSecretStore {
    fn backend_name(&self) -> &'static str {
        "os-keyring"
    }

    fn get(&self, account_id: &str) -> Result<Option<StoredCredential>, MailError> {
        match Self::entry(account_id)?.get_password() {
            Ok(json) => serde_json::from_str(&json).map(Some).map_err(storage),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(map_keyring(e)),
        }
    }

    fn set(&self, account_id: &str, cred: &StoredCredential) -> Result<(), MailError> {
        let json = serde_json::to_string(cred).map_err(storage)?;
        Self::entry(account_id)?
            .set_password(&json)
            .map_err(map_keyring)
    }

    fn delete(&self, account_id: &str) -> Result<(), MailError> {
        match Self::entry(account_id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(map_keyring(e)),
        }
    }
}

// ── 0600 file ───────────────────────────────────────────────────────────

pub struct FileSecretStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl FileSecretStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            lock: Mutex::new(()),
        }
    }

    /// `<data_dir>/archimedes/email-auth.json`.
    pub fn default_path() -> Result<PathBuf, MailError> {
        dirs::data_dir()
            .map(|d| d.join("fulcrum").join("email-auth.json"))
            .ok_or_else(|| MailError::Storage("no data directory".into()))
    }

    fn read_map(&self) -> Result<BTreeMap<String, StoredCredential>, MailError> {
        match std::fs::read_to_string(&self.path) {
            Ok(s) if s.trim().is_empty() => Ok(BTreeMap::new()),
            Ok(s) => serde_json::from_str(&s).map_err(storage),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(e) => Err(MailError::Io(e.to_string())),
        }
    }

    fn write_map(&self, map: &BTreeMap<String, StoredCredential>) -> Result<(), MailError> {
        let dir = self.path.parent().unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(dir).map_err(|e| MailError::Io(e.to_string()))?;
        let tmp = dir.join(format!(".email-auth.{}.tmp", uuid::Uuid::new_v4()));
        let json = serde_json::to_vec_pretty(map).map_err(storage)?;
        write_private(&tmp, &json).map_err(|e| MailError::Io(e.to_string()))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            MailError::Io(e.to_string())
        })
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    let mut f = opts.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    f.write_all(bytes)?;
    f.sync_all()
}

impl SecretStore for FileSecretStore {
    fn backend_name(&self) -> &'static str {
        "file-0600"
    }

    fn get(&self, account_id: &str) -> Result<Option<StoredCredential>, MailError> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        Ok(self.read_map()?.remove(account_id))
    }

    fn set(&self, account_id: &str, cred: &StoredCredential) -> Result<(), MailError> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut map = self.read_map()?;
        map.insert(account_id.to_string(), cred.clone());
        self.write_map(&map)
    }

    fn delete(&self, account_id: &str) -> Result<(), MailError> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut map = self.read_map()?;
        if map.remove(account_id).is_some() {
            self.write_map(&map)?;
        }
        Ok(())
    }
}

// ── composite ───────────────────────────────────────────────────────────

/// Keyring first; transparently and stickily falls back to the file store when
/// the keyring reports it is unusable on this machine.
pub struct CompositeSecretStore {
    primary: Arc<dyn SecretStore>,
    fallback: Arc<dyn SecretStore>,
    use_fallback: AtomicBool,
}

impl CompositeSecretStore {
    pub fn new(primary: Arc<dyn SecretStore>, fallback: Arc<dyn SecretStore>) -> Self {
        Self {
            primary,
            fallback,
            use_fallback: AtomicBool::new(false),
        }
    }

    /// The production wiring: OS keyring, then `email-auth.json`.
    pub fn system() -> Result<Self, MailError> {
        Ok(Self::new(
            Arc::new(KeyringSecretStore),
            Arc::new(FileSecretStore::new(FileSecretStore::default_path()?)),
        ))
    }

    /// Runs one operation and reports which store ACTUALLY served it.
    ///
    /// The stickiness of `use_fallback` is preserved (a machine with no keyring
    /// should stop paying for a failing keyring call on every write), but the
    /// ATTRIBUTION is per-call: the caller learns the path this call took rather
    /// than reading a global flag afterwards and inferring a path from it. That
    /// inference is the bug — a flag set by another account's failure made this
    /// account's successful keyring write look like a file write.
    fn run<T>(
        &self,
        op: impl Fn(&dyn SecretStore) -> Result<T, MailError>,
    ) -> Result<(ServedBy, T), MailError> {
        if self.use_fallback.load(Ordering::SeqCst) {
            return self.fallback_only(op);
        }
        match op(self.primary.as_ref()) {
            Err(MailError::Storage(m)) if m.starts_with(KEYRING_UNAVAILABLE) => {
                self.use_fallback.store(true, Ordering::SeqCst);
                self.fallback_only(op)
            }
            Ok(value) => Ok((ServedBy::Primary, value)),
            Err(err) => Err(err),
        }
    }

    fn fallback_only<T>(
        &self,
        op: impl Fn(&dyn SecretStore) -> Result<T, MailError>,
    ) -> Result<(ServedBy, T), MailError> {
        op(self.fallback.as_ref()).map(|value| (ServedBy::Fallback, value))
    }
}

/// Which store actually served ONE call.
///
/// This exists because the decision it feeds is per-account. The flag it replaces
/// was a process-global `AtomicBool` on an `Arc`-shared store, and `set` read it
/// AFTER the write to decide whether to delete the keyring copy — so a failure for
/// account B talked the store out of account A's credential. Which backend served
/// THIS call is the only thing that can justify touching THIS account's copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ServedBy {
    Primary,
    Fallback,
}

/// Reports a credential-store failure that must NOT decide the caller's outcome.
///
/// `what` names the store AND the operation (`"fallback read"`, not `"read"`),
/// because both kinds appear here: an unreadable optional copy, and a keyring
/// entry we wanted to clean up and could not. A misleading label is worse than no
/// log — the reader chases the wrong store.
///
/// The fallback is a convenience copy: a credential the primary can serve is a
/// working login. When the file cannot be read — wrong permissions, a locked
/// volume, a network home that will not answer, JSON a previous build wrote in a
/// shape this one does not parse — the mundane result used to be that every
/// keyring-backed account failed to load its credential and the user was told to
/// reconnect. The problem is real and belongs on stderr (the repo's established
/// channel for a storage diagnostic that must not change an operation's outcome,
/// as in `agent/session/mod.rs`); it does not belong in the `Result`.
fn report_nonfatal_store_problem(what: &str, account_id: &str, err: &MailError) {
    eprintln!("mail credential store: {what} for `{account_id}` failed: {err}");
}

/// Picks the copy to hand back when both stores hold a credential: the one that
/// expires later wins, an unknown expiry (`None`) sorts older than a known one,
/// and two unknowns keep the primary so a working keyring is never silently
/// overridden by a file it has never been reconciled with.
fn prefer_newer(primary: StoredCredential, fallback: StoredCredential) -> StoredCredential {
    let fallback_is_newer = match (fallback.expires_at_ms, primary.expires_at_ms) {
        (Some(f), Some(p)) => f > p,
        (Some(_), None) => true,
        (None, _) => false,
    };
    if fallback_is_newer {
        fallback
    } else {
        primary
    }
}

impl SecretStore for CompositeSecretStore {
    fn backend_name(&self) -> &'static str {
        if self.use_fallback.load(Ordering::SeqCst) {
            self.fallback.backend_name()
        } else {
            self.primary.backend_name()
        }
    }

    /// Reads BOTH copies whenever the keyring answers, and never lets the optional
    /// file decide the outcome.
    ///
    /// `use_fallback` deliberately does NOT gate this path. It is a machine-level
    /// hint about where WRITES should go; a credential the keyring can still serve
    /// is a working login whatever a previous write for a different account
    /// discovered about the file store. When the keyring is genuinely unusable the
    /// primary read fails with the availability marker and this falls through.
    fn get(&self, account_id: &str) -> Result<Option<StoredCredential>, MailError> {
        match self.primary.get(account_id) {
            Ok(Some(primary)) => {
                // The keyring answers, but a write that failed while it was down
                // may have left the NEWER credential in the file. Read both.
                match self.fallback.get(account_id) {
                    Ok(Some(fallback)) => Ok(Some(prefer_newer(primary, fallback))),
                    Ok(None) => Ok(Some(primary)),
                    // An unreadable copy of a credential we can already serve is a
                    // diagnostic, not a reason to fail the login (FIX-4).
                    Err(err) => {
                        report_nonfatal_store_problem("fallback read", account_id, &err);
                        Ok(Some(primary))
                    }
                }
            }
            // Nothing in the keyring, so the file is the only candidate and its
            // errors are the caller's to see.
            Ok(None) => self.fallback.get(account_id),
            Err(MailError::Storage(m)) if m.starts_with(KEYRING_UNAVAILABLE) => {
                self.use_fallback.store(true, Ordering::SeqCst);
                self.fallback.get(account_id)
            }
            Err(err) => Err(err),
        }
    }

    fn set(&self, account_id: &str, cred: &StoredCredential) -> Result<(), MailError> {
        // `run` answers WHICH store served this write. Reading the global flag
        // afterwards — the shape this had — is what let one account's fallback
        // failure delete another account's keyring credential while returning `Ok`.
        let (served, ()) = self.run(|store| store.set(account_id, cred))?;
        if served == ServedBy::Fallback {
            // THIS account's write went to the file, so the keyring holds a copy
            // this app could not update. Nothing reconciles it later, so drop it:
            // leaving it behind means a restart with a healthy keyring reads a
            // revoked token. Best-effort and reported, never fatal — the credential
            // the caller just saved is safely in the file either way, and a
            // half-cleaned keyring entry is not a reason to lose it.
            if let Err(err) = self.primary.delete(account_id) {
                report_nonfatal_store_problem("stale primary cleanup", account_id, &err);
            }
        }
        Ok(())
    }

    fn delete(&self, account_id: &str) -> Result<(), MailError> {
        let primary_res = match self.primary.delete(account_id) {
            Err(MailError::Storage(m)) if m.starts_with(KEYRING_UNAVAILABLE) => {
                self.use_fallback.store(true, Ordering::SeqCst);
                Ok(())
            }
            other => other,
        };
        match self.fallback.delete(account_id) {
            Err(err) => {
                // The primary copy — the one that can actually be served back — is
                // gone, and a file this store cannot even read cannot hand a
                // credential to anyone. Failing here used to make an account
                // UNDELETABLE because of a corrupt optional file.
                report_nonfatal_store_problem("fallback delete", account_id, &err);
                primary_res
            }
            Ok(()) => primary_res,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cred(tok: &str) -> StoredCredential {
        StoredCredential {
            auth_kind: AuthKind::OAuth,
            access_token: tok.into(),
            refresh_token: Some("r".into()),
            expires_at_ms: Some(42),
            client_id: Some("cid".into()),
            token_endpoint: Some("https://t".into()),
            revocation_endpoint: None,
            resource: None,
        }
    }

    fn cred_at(tok: &str, expires_at_ms: i64) -> StoredCredential {
        StoredCredential {
            expires_at_ms: Some(expires_at_ms),
            ..cred(tok)
        }
    }

    fn cred_no_expiry(tok: &str) -> StoredCredential {
        StoredCredential {
            expires_at_ms: None,
            ..cred(tok)
        }
    }

    /// A keyring that still ANSWERS reads with whatever it holds but refuses
    /// writes because the service is unusable here — the shape a rotated refresh
    /// token meets in the wild, leaving its entry one rotation behind.
    struct StaleKeyring {
        stale: StoredCredential,
        deleted: AtomicBool,
    }

    impl StaleKeyring {
        fn new(stale: StoredCredential) -> Self {
            Self {
                stale,
                deleted: AtomicBool::new(false),
            }
        }
    }

    impl SecretStore for StaleKeyring {
        fn backend_name(&self) -> &'static str {
            "os-keyring"
        }
        fn get(&self, _: &str) -> Result<Option<StoredCredential>, MailError> {
            Ok(Some(self.stale.clone()))
        }
        fn set(&self, _: &str, _: &StoredCredential) -> Result<(), MailError> {
            Err(MailError::Storage(format!("{KEYRING_UNAVAILABLE}no dbus")))
        }
        fn delete(&self, _: &str) -> Result<(), MailError> {
            self.deleted.store(true, Ordering::SeqCst);
            Ok(())
        }
    }

    struct BrokenKeyring;
    impl SecretStore for BrokenKeyring {
        fn backend_name(&self) -> &'static str {
            "os-keyring"
        }
        fn get(&self, _: &str) -> Result<Option<StoredCredential>, MailError> {
            Err(MailError::Storage(format!("{KEYRING_UNAVAILABLE}no dbus")))
        }
        fn set(&self, _: &str, _: &StoredCredential) -> Result<(), MailError> {
            self.get("").map(|_| ())
        }
        fn delete(&self, _: &str) -> Result<(), MailError> {
            self.get("").map(|_| ())
        }
    }

    #[test]
    fn file_store_round_trips_deletes_and_keeps_other_accounts() {
        let dir = tempfile::TempDir::new().unwrap();
        let store = FileSecretStore::new(dir.path().join("nested").join("email-auth.json"));
        assert_eq!(store.get("a").unwrap(), None);
        store.set("a", &cred("one")).unwrap();
        store.set("b", &cred("two")).unwrap();
        assert_eq!(store.get("a").unwrap(), Some(cred("one")));
        store.delete("a").unwrap();
        assert_eq!(store.get("a").unwrap(), None);
        assert_eq!(store.get("b").unwrap(), Some(cred("two")));
        store.delete("missing").unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn file_store_enforces_0600() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("email-auth.json");
        let store = FileSecretStore::new(path.clone());
        store.set("a", &cred("one")).unwrap();
        store.set("a", &cred("two")).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let leftovers = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(leftovers, 1, "temp file must be renamed away");
    }

    #[test]
    fn composite_falls_back_to_file_when_keyring_unavailable() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = Arc::new(FileSecretStore::new(dir.path().join("email-auth.json")));
        let store = CompositeSecretStore::new(Arc::new(BrokenKeyring), file.clone());
        assert_eq!(store.backend_name(), "os-keyring");
        store.set("a", &cred("one")).unwrap();
        assert_eq!(store.backend_name(), "file-0600");
        assert_eq!(store.get("a").unwrap(), Some(cred("one")));
        assert_eq!(file.get("a").unwrap(), Some(cred("one")));
    }

    #[test]
    fn composite_keeps_primary_on_non_availability_errors() {
        struct Failing;
        impl SecretStore for Failing {
            fn backend_name(&self) -> &'static str {
                "os-keyring"
            }
            fn get(&self, _: &str) -> Result<Option<StoredCredential>, MailError> {
                Err(MailError::Storage("corrupt".into()))
            }
            fn set(&self, _: &str, _: &StoredCredential) -> Result<(), MailError> {
                Ok(())
            }
            fn delete(&self, _: &str) -> Result<(), MailError> {
                Ok(())
            }
        }
        let dir = tempfile::TempDir::new().unwrap();
        let file = Arc::new(FileSecretStore::new(dir.path().join("e.json")));
        let store = CompositeSecretStore::new(Arc::new(Failing), file);
        assert!(store.get("a").is_err());
        assert_eq!(store.backend_name(), "os-keyring");
    }

    #[test]
    fn stored_credential_debug_redacts_tokens() {
        let c = StoredCredential {
            auth_kind: AuthKind::OAuth,
            access_token: "super-secret-access".into(),
            refresh_token: Some("super-secret-refresh".into()),
            expires_at_ms: Some(99),
            client_id: Some("cid".into()),
            token_endpoint: Some("https://t".into()),
            revocation_endpoint: None,
            resource: Some("https://api.fastmail.com/jmap/session".into()),
        };
        let dbg = format!("{c:?}");
        assert!(!dbg.contains("super-secret-access"));
        assert!(!dbg.contains("super-secret-refresh"));
        assert!(dbg.contains("[REDACTED]"));
    }

    #[test]
    fn composite_get_falls_back_on_primary_none_and_delete_clears_both() {
        let dir = tempfile::TempDir::new().unwrap();
        let primary = Arc::new(FileSecretStore::new(dir.path().join("primary.json")));
        let fallback = Arc::new(FileSecretStore::new(dir.path().join("fallback.json")));
        fallback.set("acc_fallback", &cred("fb-tok")).unwrap();
        primary.set("acc_both", &cred("prim-tok")).unwrap();
        fallback.set("acc_both", &cred("stale-fb-tok")).unwrap();

        let composite = CompositeSecretStore::new(primary.clone(), fallback.clone());
        assert_eq!(composite.get("acc_fallback").unwrap(), Some(cred("fb-tok")));
        assert_eq!(composite.get("acc_both").unwrap(), Some(cred("prim-tok")));

        composite.delete("acc_both").unwrap();
        assert_eq!(primary.get("acc_both").unwrap(), None);
        assert_eq!(fallback.get("acc_both").unwrap(), None);

        composite.delete("acc_fallback").unwrap();
        assert_eq!(fallback.get("acc_fallback").unwrap(), None);
    }

    /// A refresh token rotated while the keyring was down lands in the fallback
    /// file; the keyring keeps the PRE-ROTATION entry. After a restart — a fresh
    /// composite, `use_fallback` back at `false` — `get` must hand back the NEWER
    /// copy, not the stale keyring one, or the app re-authenticates with a token
    /// the server may already have revoked.
    #[test]
    fn composite_prefers_fallback_credential_written_while_keyring_was_down() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = Arc::new(FileSecretStore::new(dir.path().join("email-auth.json")));
        let stale = Arc::new(StaleKeyring::new(cred_at("old-tok", 10)));

        // Session 1: keyring refuses writes, the rotation lands in the file.
        let first = CompositeSecretStore::new(stale.clone(), file.clone());
        first.set("a", &cred_at("new-tok", 20)).unwrap();
        assert_eq!(file.get("a").unwrap(), Some(cred_at("new-tok", 20)));
        assert_eq!(
            stale.get("a").unwrap().unwrap().access_token,
            "old-tok",
            "the keyring entry survives the failed write"
        );

        // Session 2 (restart): keyring reads answer again. The newer copy wins.
        let restarted = CompositeSecretStore::new(stale.clone(), file.clone());
        assert_eq!(
            restarted.get("a").unwrap(),
            Some(cred_at("new-tok", 20)),
            "restart must not resurrect the pre-rotation credential"
        );
    }

    /// The stale entry must not merely lose the read race — a successful fallback
    /// write removes it, so it cannot outlive the fallback at all.
    #[test]
    fn composite_removes_stale_primary_entry_after_fallback_write() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = Arc::new(FileSecretStore::new(dir.path().join("email-auth.json")));
        let stale = Arc::new(StaleKeyring::new(cred_at("old-tok", 10)));
        let store = CompositeSecretStore::new(stale.clone(), file.clone());

        store.set("a", &cred_at("new-tok", 20)).unwrap();

        assert!(
            stale.deleted.load(Ordering::SeqCst),
            "a fallback write must clear the copy that can no longer be updated"
        );
    }

    /// A keyring that works for every account EXCEPT the one named `broken_for`,
    /// which it reports as unusable — the shape a per-entry keyring failure takes,
    /// and the trigger for the interleaving in
    /// [`composite_keeps_a_primary_credential_when_another_account_flips_fallback`].
    struct SelectiveKeyring {
        written: Mutex<BTreeMap<String, StoredCredential>>,
        deleted: Mutex<Vec<String>>,
        broken_for: &'static str,
        /// Signalled once a write for `broken_for` has flipped the shared flag, so
        /// the test can order the two writes instead of racing them.
        on_broken_write: Mutex<Option<std::sync::mpsc::Sender<()>>>,
        /// Hooked by the healthy account's write so the test can hold it open until
        /// the other account's failure has landed.
        on_healthy_write: Mutex<Option<std::sync::mpsc::Sender<()>>>,
        release_healthy: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    }

    impl SelectiveKeyring {
        fn new(broken_for: &'static str) -> Self {
            Self {
                written: Mutex::new(BTreeMap::new()),
                deleted: Mutex::new(Vec::new()),
                broken_for,
                on_broken_write: Mutex::new(None),
                on_healthy_write: Mutex::new(None),
                release_healthy: Mutex::new(None),
            }
        }

        fn holds(&self, account_id: &str) -> Option<StoredCredential> {
            self.written.lock().unwrap().get(account_id).cloned()
        }

        fn deletes(&self) -> Vec<String> {
            self.deleted.lock().unwrap().clone()
        }
    }

    impl SecretStore for SelectiveKeyring {
        fn backend_name(&self) -> &'static str {
            "os-keyring"
        }
        fn get(&self, account_id: &str) -> Result<Option<StoredCredential>, MailError> {
            Ok(self.written.lock().unwrap().get(account_id).cloned())
        }
        fn set(&self, account_id: &str, cred: &StoredCredential) -> Result<(), MailError> {
            if account_id == self.broken_for {
                if let Some(tx) = self.on_broken_write.lock().unwrap().take() {
                    let _ = tx.send(());
                }
                return Err(MailError::Storage(format!("{KEYRING_UNAVAILABLE}no dbus")));
            }
            self.written
                .lock()
                .unwrap()
                .insert(account_id.to_string(), cred.clone());
            if let Some(tx) = self.on_healthy_write.lock().unwrap().take() {
                let _ = tx.send(());
            }
            // Hold this write open until the test releases it, so the other
            // account's failure lands strictly BETWEEN this write succeeding and
            // the caller getting its result — the window the bug lives in.
            if let Some(rx) = self.release_healthy.lock().unwrap().as_ref() {
                let _ = rx.recv();
            }
            Ok(())
        }
        fn delete(&self, account_id: &str) -> Result<(), MailError> {
            self.written.lock().unwrap().remove(account_id);
            self.deleted.lock().unwrap().push(account_id.to_string());
            Ok(())
        }
    }

    /// THE BUG THIS CLOSES (round 2, P1). `use_fallback` was a process-global flag
    /// on an `Arc`-shared store, and `set` read it AFTER the write to decide whether
    /// to delete the keyring copy. Account A's keyring write succeeds; account B's
    /// write fails and flips the shared flag; A then reads the flag, believes its own
    /// write went to the file, and deletes the credential it just saved in the
    /// keyring — while returning `Ok`. The next login lookup finds nothing in either
    /// store and the user has to reconnect.
    ///
    /// The fix is to make the backend choice PER-WRITE: `run` reports which store
    /// actually served this call, and the primary copy is dropped only when THIS
    /// account's write landed in the fallback.
    #[test]
    fn composite_keeps_a_primary_credential_when_another_account_flips_fallback() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = Arc::new(FileSecretStore::new(dir.path().join("email-auth.json")));
        let keyring = Arc::new(SelectiveKeyring::new("acc_b"));

        // Order the two writes deterministically instead of racing them: A's keyring
        // write is held open until B's failure has been recorded.
        let (in_flight_tx, in_flight_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        *keyring.on_healthy_write.lock().unwrap() = Some(in_flight_tx);
        *keyring.release_healthy.lock().unwrap() = Some(release_rx);

        let store = Arc::new(CompositeSecretStore::new(keyring.clone(), file.clone()));

        let writer = {
            let store = store.clone();
            let cred = cred_at("a-tok", 10);
            std::thread::spawn(move || store.set("acc_a", &cred))
        };

        // A's keyring write has now SUCCEEDED and is parked before returning. B's
        // write then fails and flips the shared flag inside that window, and only
        // then is A released to read the flag back.
        in_flight_rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("account A's primary write is in flight");
        store.set("acc_b", &cred_at("b-tok", 10)).unwrap();
        release_tx.send(()).unwrap();
        writer.join().unwrap().unwrap();

        assert_eq!(
            keyring.holds("acc_a").as_ref(),
            Some(&cred_at("a-tok", 10)),
            "a healthy keyring credential must survive another account's fallback flip: \
             it is the only copy the user has. Deletes recorded: {:?}",
            keyring.deletes()
        );
        assert_eq!(
            store.get("acc_a").unwrap().as_ref(),
            Some(&cred_at("a-tok", 10)),
            "and the credential must still be readable after the interleaving"
        );
        assert!(
            !keyring.deletes().contains(&"acc_a".to_string()),
            "the keyring copy must never be deleted: {:?}",
            keyring.deletes()
        );
    }

    /// The same interleaving must not lose the credential on the READ side either.
    /// A sticky global flag once made `get` skip the keyring entirely for every
    /// account, so a credential that lives only in the keyring went invisible the
    /// moment any other account's write fell back.
    #[test]
    fn composite_reads_the_primary_after_another_account_flipped_fallback() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = Arc::new(FileSecretStore::new(dir.path().join("email-auth.json")));
        let keyring = Arc::new(SelectiveKeyring::new("acc_b"));
        // A's credential exists in the keyring only.
        keyring
            .set("acc_a", &cred_at("a-tok", 10))
            .expect("healthy account writes");

        let store = CompositeSecretStore::new(keyring.clone(), file);
        // B's failure flips the shared flag.
        store.set("acc_b", &cred_at("b-tok", 10)).unwrap();

        assert_eq!(
            store.get("acc_a").unwrap().as_ref(),
            Some(&cred_at("a-tok", 10)),
            "a fallback flip for one account must not hide another account's keyring credential"
        );
    }

    /// A valid keyring credential must survive an UNREADABLE fallback file. One
    /// corrupt `email-auth.json` — wrong permissions, a locked volume, a network
    /// home that will not answer — used to propagate out of `get` as a fatal error
    /// for every keyring-backed account, locking the user out of a login the
    /// keyring can still serve. The file problem is real and gets reported; it is
    /// simply not allowed to be fatal to a credential the primary holds.
    #[test]
    fn composite_serves_the_primary_credential_when_the_fallback_file_is_unreadable() {
        let dir = tempfile::TempDir::new().unwrap();
        let fallback_path = dir.path().join("email-auth.json");
        std::fs::write(&fallback_path, b"{ this is not json").unwrap();
        let primary = Arc::new(FileSecretStore::new(dir.path().join("primary.json")));
        primary.set("acc_a", &cred_at("a-tok", 10)).unwrap();

        let store =
            CompositeSecretStore::new(primary, Arc::new(FileSecretStore::new(fallback_path)));

        assert_eq!(
            store.get("acc_a").unwrap().as_ref(),
            Some(&cred_at("a-tok", 10)),
            "an unreadable OPTIONAL fallback must not destroy a readable primary"
        );
    }

    /// A fallback that cannot be read must also not block a WRITE to a healthy
    /// primary: the credential is being saved, and refusing to save it because a
    /// file nobody needed is the same lock-out through the other door.
    #[test]
    fn composite_writes_the_primary_when_the_fallback_file_is_unreadable() {
        let dir = tempfile::TempDir::new().unwrap();
        let fallback_path = dir.path().join("email-auth.json");
        std::fs::write(&fallback_path, b"{ this is not json").unwrap();
        let primary = Arc::new(FileSecretStore::new(dir.path().join("primary.json")));

        let store = CompositeSecretStore::new(
            primary.clone(),
            Arc::new(FileSecretStore::new(fallback_path)),
        );
        store.set("acc_a", &cred_at("a-tok", 10)).unwrap();

        assert_eq!(
            primary.get("acc_a").unwrap().as_ref(),
            Some(&cred_at("a-tok", 10))
        );
    }

    /// And it must not block a DISCONNECT. `delete` cleared the keyring copy and
    /// then failed on the unreadable file, so `disconnect_account` returned an error
    /// and the account could not be removed at all — a corrupt optional file holding
    /// the whole account hostage. The primary copy IS gone when this returns, and a
    /// credential the fallback cannot even be read for cannot be served, so refusing
    /// to report success protects nothing.
    #[test]
    fn composite_deletes_the_primary_when_the_fallback_file_is_unreadable() {
        let dir = tempfile::TempDir::new().unwrap();
        let fallback_path = dir.path().join("email-auth.json");
        std::fs::write(&fallback_path, b"{ this is not json").unwrap();
        let primary = Arc::new(FileSecretStore::new(dir.path().join("primary.json")));
        primary.set("acc_a", &cred_at("a-tok", 10)).unwrap();

        let store = CompositeSecretStore::new(
            primary.clone(),
            Arc::new(FileSecretStore::new(fallback_path)),
        );
        store.delete("acc_a").unwrap();

        assert_eq!(primary.get("acc_a").unwrap(), None);
    }

    /// `expires_at_ms` of `None` sorts OLDER than `Some`, and two `None`s keep the
    /// primary — the tie-break must not silently switch a working keyring over.
    #[test]
    fn composite_read_tie_breaks_expiry_by_none_is_older() {
        let dir = tempfile::TempDir::new().unwrap();
        let primary = Arc::new(FileSecretStore::new(dir.path().join("primary.json")));
        let fallback = Arc::new(FileSecretStore::new(dir.path().join("fallback.json")));

        primary.set("both_none", &cred_no_expiry("prim")).unwrap();
        fallback.set("both_none", &cred_no_expiry("fb")).unwrap();
        primary.set("prim_none", &cred_no_expiry("prim")).unwrap();
        fallback.set("prim_none", &cred_at("fb", 5)).unwrap();
        primary.set("fb_none", &cred_at("prim", 5)).unwrap();
        fallback.set("fb_none", &cred_no_expiry("fb")).unwrap();

        let store = CompositeSecretStore::new(primary, fallback);
        assert_eq!(
            store.get("both_none").unwrap(),
            Some(cred_no_expiry("prim"))
        );
        assert_eq!(store.get("prim_none").unwrap(), Some(cred_at("fb", 5)));
        assert_eq!(store.get("fb_none").unwrap(), Some(cred_at("prim", 5)));
    }
}
