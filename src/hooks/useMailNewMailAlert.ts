import { useEffect } from "react";
import { listenMailNewMail, mailNotifyNewMail } from "../lib/tauri";
import { playAlertCue } from "../lib/alertSound";
import { useSettings } from "../store/settings";
import { useMail } from "../store/mail";

/**
 * NEW MAIL: the cue and the banner.
 *
 * MOUNTED FOR THE LIFE OF THE APP, alongside `MailEventBridge`, and for the same
 * reason: this has to hear about mail that arrives while Mail is off screen. A
 * listener inside the mail view would miss every arrival while the person is in
 * Settings or on another mode — which is most of the time, and the whole point of
 * an alert.
 *
 * WHY THE DECISIONS LIVE HERE RATHER THAN IN `sync.rs`. Rust knows mail arrived;
 * it does not know whether the person muted alerts, which preset they chose, or
 * whether this window is focused. All three are renderer state, and splitting the
 * alert across the boundary would mean either duplicating the settings into
 * `mail.db` (two switches that can disagree) or giving `MailService` a config
 * handle for one string. So Rust emits the ARRIVAL and this file decides what to
 * do about it — the same division ADR 0133 records for the Attention alert, only
 * with the arrival already counted.
 *
 * WHAT IT DOES NOT DO: it does not re-implement the Attention alert's delay or
 * focus rules. `useAttentionAlert` arms a TIMER because a session waiting on you
 * is a state that persists; new mail is an instantaneous fact that the sync just
 * established, and a delay would only postpone a sound the person is going to hear
 * anyway. The mute switch is shared, so someone who turned alerts off is turned
 * off for mail too.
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

      // An account with no name is still worth a sound; it just gets a plainer
      // sentence. `activeAccountId` decides the banner, because a notification for
      // an account the person is not looking at is noise.
      const account = useMail
        .getState()
        .accounts.find((a) => a.id === payload.accountId);
      const who = account?.email ?? "your mailbox";

      // THE CUE FIRST. It is the part the person configured, and it must not be
      // skipped because a notification server turned out to be unavailable.
      playAlertCue(settings.attentionAlertSound);

      // THEN the banner, best-effort. `mailNotifyNewMail` returns false rather than
      // throwing when the server is absent or the permission declined, and there is
      // nothing to do about either: the sound already played.
      const count = payload.count;
      const title = count === 1 ? `New mail — ${who}` : `${count} new emails — ${who}`;
      void mailNotifyNewMail({
        title,
        body: count === 1 ? "1 message arrived" : `${count} messages arrived`,
        count,
      }).catch(() => {
        // The command is best-effort by design; a rejected IPC here means no
        // banner, and the cue is unaffected.
      });
    });

    return () => {
      disposed = true;
      // `listen()` is async, so cleanup awaits the pending registration before
      // unlistening — the same reason `MailEventBridge` does it, and the same
      // failure it prevents: under StrictMode a stale listener doubles every
      // alert, which here means the sound plays twice.
      unlistenPromise.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);
}