import { useEffect } from "react";
import { listenMailNewMail } from "../lib/tauri";
import { playAlertCue } from "../lib/alertSound";
import { useSettings } from "../store/settings";

/**
 * NEW MAIL: the cue. No banner — deliberately.
 *
 * THE BANNER WAS HERE AND WAS REMOVED, because one arrival raised TWO notifications:
 * this one ("New mail — …") and `useAttentionAlert`'s, because the Mail Assistant is
 * itself a Session and that hook watches every Session in `useSessions`. Two banners
 * for one message is the defect, and the fix is one notification rather than a
 * suppression list — see `useAttentionAlert`'s mail-Session exclusion, which is the
 * other half of this change.
 *
 * WHAT REMAINS AND WHY. The cue is the part the person configured in
 * Settings → General, and it is not a banner: it cannot be dismissed, queued or
 * clicked, so it cannot duplicate anything. The desktop banner for a mail arrival
 * carries no more information than the sound does — which account, and that mail
 * arrived — while the Session alert that fires alongside it is the one that says
 * something actionable.
 *
 * THIS IS NOW THE ONLY SOUND A MAIL ARRIVAL MAKES, and that is a fix rather than a
 * tidiness note. The Rust banner (`mail/sync.rs`, `notify_new_inbox_messages`) used
 * to hand the delivery seam a hardcoded `sound: "pop"`, and the delivery seam reads
 * that id TWICE — once to mute the notification server, once to play a clip — so
 * every arrival played a clip nobody chose, including when Settings said `none`. The
 * banner now carries `""` (see the comment at that site), which leaves the single
 * audible cue to this hook. Two owners of one sound was the bug; one owner is the
 * design, and the Rust pin in `src-tauri/src/mail/tests/new_mail_alert.rs` is what
 * stops `"pop"` coming back.
 *
 * TWO GATES, BOTH READ AT EVENT TIME: the mute switch, and the window's focus. The
 * focus gate is ADR 0038's rule applied to mail — an alert exists for the person who
 * has LEFT the window, so a sound while they are looking at Fulcrum announces
 * nothing. Reading either gate in the effect body would freeze it for the app's run.
 *
 * MOUNTED FOR THE LIFE OF THE APP, alongside `MailEventBridge`, and for the same
 * reason: this has to hear about mail that arrives while Mail is off screen. A
 * listener inside the mail view would miss every arrival while the person is in
 * Settings or on another mode — which is most of the time, and the whole point of
 * an alert.
 *
 * WHY THE DECISIONS LIVE HERE RATHER THAN IN `sync.rs`. Rust knows mail arrived;
 * it does not know whether the person muted alerts, which preset they chose, or
 * whether this window holds focus. All three are renderer state, and splitting the
 * cue across the boundary would mean either duplicating the settings into `mail.db`
 * (two switches that can disagree) or giving `MailService` a config handle for one
 * string.
 *
 * WHAT IT DOES NOT DO: it does not re-implement the Attention alert's delay.
 * `useAttentionAlert` arms a TIMER because a session waiting on you is a state that
 * persists; new mail is an instantaneous fact that the sync just established, and a
 * delay would only postpone a sound the person is going to hear anyway.
 *
 * ⚠ `system` IS A KNOWN GAP rather than a silent pass: it asks for the notification
 * server's own sound, and the server was told to be quiet for this alert — so that
 * row makes no sound at all. `GeneralSection`'s row says as much, and the gap is
 * recorded in `docs/features/attention-alert-sound-known-gaps.md`.
 */
export function useMailNewMailAlert(): void {
  useEffect(() => {
    let disposed = false;

    const unlistenPromise = listenMailNewMail((payload) => {
      if (disposed) return;

      // ⚠ Read the settings INSIDE the callback, not in the effect body. A
      // subscription registered once would otherwise capture the settings as they
      // were at mount, so changing the sound in Settings → General would not take
      // effect until a restart — the exact promise the Preview button makes.
      const settings = useSettings.getState().settings;

      // The master switch is the SAME one the Attention alert reads. Not a second
      // toggle: two switches for one behaviour is two ways to be surprised.
      if (settings?.attentionAlertsEnabled !== true) return;

      // THE FOCUS GATE. ADR 0038 drops an Attention alert when the window holds
      // focus, because a sound announcing something the person can already see
      // announces nothing. Mail ignored that rule, so mail landing while the person
      // was reading Fulcrum still made a noise in their face.
      //
      // ⚠ NOT the Attention alert's `FocusProbe`. That one asks RUST for the main
      // window's focus and has to: the countdown lives in Rust and must not depend
      // on a webview Tauri throttles while the window is hidden. This hook runs
      // inside that webview already — it only exists to hear about an arrival — so
      // the DOM answer costs nothing and cannot be throttled away by the very
      // condition it is gating on.
      //
      // Read per event rather than subscribed to: a `focus`/`blur` listener would
      // leave the gate a latched value anyway, which is the trap the settings read
      // above is pinned against.
      if (document.hasFocus()) return;

      // THE CUE, AND NOW THE WHOLE OF IT. Fire-and-forget: `playAlertCue` returns
      // void, so there is nothing to await even by accident.
      //
      // The id travels VERBATIM — `none`, `system` and a hand-edited value all
      // reach `playAlertCue`'s lookup, and the lookup's MISS is what keeps the
      // window quiet. A `?? DEFAULT` or a `||` here would re-introduce the exact
      // bug this hook exists to close: a sound the person turned off.
      //
      // `payload` is read for nothing here beyond the arrival itself — no account
      // lookup, no sentence. That is the point of removing the banner: there is
      // nothing left to compose. ⚠ The `payload` parameter stays because the
      // listener's signature is the wire contract with Rust, and narrowing it to
      // `()` would make the next person re-derive what the event carries.
      void payload;
      playAlertCue(settings.attentionAlertSound);
    });

    return () => {
      disposed = true;
      // `listen()` is async, so cleanup awaits the pending registration before
      // unlistening — the same reason `MailEventBridge` does it, and the same
      // failure it prevents: under StrictMode a stale listener doubles every
      // event, which here means the cue plays twice for one arrival.
      unlistenPromise.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);
}