import { useEffect } from "react";
import {
  listenAttentionAlertClicked,
  raiseAttentionWindow,
} from "../lib/tauri";
import { raiseAttentionFocus } from "../lib/attentionFocusSignal";
import { useAppMode } from "../store/appMode";
import { useMail } from "../store/mail";
import { useMailSnooze } from "../store/mailSnooze";

/**
 * The APP-SCOPED attention-alert click listener (ADR 0038/0039's client half).
 * Mounted with `App` beside `useAttentionAlert()` — NOT with the mail pane,
 * which the Settings view UNMOUNTS: an alert legitimately fires while Settings
 * is open, and a listener mounted inside the view ternary would not exist at the
 * moment the click arrives.
 *
 * ## WHAT IT STILL DOES, AND WHAT LEFT WITH THE MODES
 *
 * Two things happened on a click before the Spaces/Chat cut, and only ONE of
 * them has a surface left.
 *
 * 1. A `mail:<accountId>:<threadId>` token opened that conversation. Its
 *    navigation half went with `store/mailLinks` (the mail↔Space link surface),
 *    so what remains is the window RAISE — the one half of that branch that was
 *    never about Spaces. The click still brings the app to the front; it just
 *    no longer routes.
 *
 * 2. A bare session-id token selected that Session in `store/sessions` and
 *    returned the app to the workspace so its transcript was on screen. That
 *    whole branch is GONE, and the reason is the token's own producer:
 *    `lib/attention.ts`'s `attentionAlertText` mints `click_token` from the
 *    session's id, so every session-shaped token names a **Space** session —
 *    and with Spaces gone there is no transcript, no tab strip and no
 *    `ChatStream` for such a click to navigate TO. Opening one would have
 *    selected a Session in a store nothing renders.
 *
 * So the hook's argument (`App`'s `setView`) went too: with no navigation left
 * there is no view to set, and a `Dispatch<AppView>` prop that no branch calls
 * would be an optional-in-practice callback no call site passes.
 *
 * `console.warn` stays the ONE log function here, deliberately: `console.error`
 * in `useAttentionAlert.ts` narrates armed-COMMAND failures (`logFailure` —
 * `attention_arm` / `attention_disarm` rejections). A window raise that refused
 * is a client-side BEST-EFFORT outcome, so `error` would cry red for a state the
 * app handled correctly.
 *
 * The effect's cleanup repeats the big-listener effect's `unlistenPromises`
 * pattern exactly (the wrapper's `listen()` is async, so cleanup must await the
 * pending registration before unlistening): React StrictMode re-runs the effect
 * in dev, and a stale listener that never gets unregistered doubles every event.
 */
export function useAttentionAlertClick(): void {
  useEffect(() => {
    const unlistenPromise = listenAttentionAlertClicked((payload) => {
      const token = payload.token;

      // Mail desktop notification body click (`mail:<accountId>:<threadId>`):
      // raise the window, leave Settings/Snoozed if open, switch account if
      // needed, and open the conversation in the Mail workspace.
      if (token.startsWith("mail:")) {
        const rest = token.slice("mail:".length);
        const sep = rest.indexOf(":");
        if (sep > 0 && sep < rest.length - 1) {
          const accountId = rest.slice(0, sep);
          const threadId = rest.slice(sep + 1);
          void raiseAttentionWindow().catch((err) => {
            console.warn("attention-alert-clicked: could not raise window:", err);
          });
          // The one-shot "scroll this transcript to the bottom" signal, for the
          // case where the click names the Session the Mail sidecar is showing.
          raiseAttentionFocus(token);
          useAppMode.getState().requestReturnToWorkspace();
          useMailSnooze.getState().setSnoozedViewActive(false);
          void (async () => {
            try {
              const mail = useMail.getState();
              if (mail.activeAccountId !== accountId) {
                await mail.selectAccount(accountId);
              }
              await useMail.getState().selectThread(threadId);
            } catch (err) {
              console.warn(
                "attention-alert-clicked: could not navigate to mail thread:",
                err,
              );
            }
          })();
        }
        return;
      }

      // A session-shaped token. Nothing navigates to it any more, so the only
      // honest outcome is the raise — the app comes to the front, and the
      // Session's own surface (if any is open) takes focus through the signal
      // below rather than through a store write.
      void raiseAttentionWindow().catch((e) =>
        console.warn("attention-alert-clicked: window raise failed", e),
      );
      raiseAttentionFocus(token);
    });
    return () => {
      unlistenPromise.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);
}
