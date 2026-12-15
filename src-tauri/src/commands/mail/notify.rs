//! The desktop notification for NEW MAIL, on its own command.
//!
//! WHY A COMMAND AND NOT A `mail:new-mail` EMISSION FROM `sync.rs`: the two halves
//! of an alert live on different sides of a boundary that is not the renderer's.
//! The CUE belongs to the renderer, because the app's settings, the focus state and
//! `lib/alertSound.ts`'s preset map are all there — which is exactly the split
//! ADR 0133 records for the Attention alert. The NOTIFICATION belongs to Rust,
//! because raising it needs a window handle and the notification server, and
//! because the same process already owns one for the Attention alert.
//!
//! So the renderer listens for `mail:new-mail`, checks the person's settings, and
//! calls this. That is one round trip rather than two event channels, and it keeps
//! the mute decision in ONE place — the renderer, next to the switch that sets it.
//!
//! WHY NOT REUSE `attention_arm`: that command is session-shaped end to end — it
//! arms a TIMER, carries a `click_token` for a session, and its delivery path
//! resolves a Space. New mail has none of those: it fires the instant mail
//! arrives, has nothing to navigate to, and its delivery is the same
//! `attention::delivery` transport with different text. Overloading it would put a
//! timer and a click token on a path that needs neither.

use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

use crate::agent::debuglog;

/// Raise a desktop notification that NEW MAIL arrived.
///
/// `count` is the number of messages that arrived, and it comes from Rust's own
/// watermark rather than from an upsert count — see
/// `MailDb::count_and_advance_new_mail_watermark` for why an upsert cannot answer
/// "did mail arrive". `title` and `body` arrive already-composed: the renderer owns
/// the sentence, because it owns the account's display name and the plural.
///
/// DELIBERATELY BEST-EFFUCT. A notification server that is not running, a permission
/// the person declined, or a platform that refuses is logged and returns `false` —
/// it is not an error, and it must not fail the caller. The sound is the part the
/// person asked for in Settings → General; the banner is a courtesy on top, and a
/// missing banner is not a malfunction.
///
/// ⚠ The notification is raised SILENTLY on purpose. `attention::delivery`
/// establishes that passing a sound NAME to the server mutes the toast on Windows
/// (an unrecognised name is a parse error mapping to `None`, which renders
/// `<audio silent="true"/>`), and macOS plays nothing without a `.sound()` call.
/// So no sound is asked of the server here — the renderer's cue is the only noise
/// either platform makes, and asking the server for one would silence it.
#[tauri::command]
pub async fn mail_notify_new_mail(app: AppHandle, title: String, body: String, count: u32) -> bool {
    let title = title.trim().to_string();
    if title.is_empty() {
        debuglog::log("mail: a new-mail notification with no title was not raised");
        return false;
    }

    // `app.notification()` is the `NotificationExt` accessor — the plugin is
    // registered in `lib.rs`, so the handle already owns one. No sound is asked of
    // the builder; see the header's note on why that would MUTE the toast.
    match app
        .notification()
        .builder()
        .title(&title)
        .body(&body)
        .show()
    {
        Ok(()) => {
            debuglog::log(&format!(
                "mail: new-mail notification raised for {count} message(s)"
            ));
            true
        }
        Err(err) => {
            // Not an error the caller can act on: the server may be absent, the
            // permission declined, or the platform unwilling. The sound still plays.
            debuglog::log(&format!(
                "mail: the new-mail notification could not be raised ({err}) — \
                 the cue is unaffected"
            ));
            false
        }
    }
}
