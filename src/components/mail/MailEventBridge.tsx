import { useEffect } from "react";
import {
  listenMailAccountStatus,
  listenMailDraftReady,
  listenMailOutboxUpdated,
  listenMailSyncUpdated,
} from "../../lib/tauri";
import { useMail } from "../../store/mail";
import { useMailSmartViews } from "../../store/mailSmartViews";
import { useMailSnooze } from "../../store/mailSnooze";

/**
 * The four `mail:*` event listeners, mounted for the LIFE OF THE APP.
 *
 * ## THE DEFECT THIS EXISTS FOR
 *
 * These listeners used to sit in `MailWorkspace`'s `useEffect(…, [])`. That
 * component renders inside the `mode === "mail"` arm of `App`'s view ternary, so
 * switching to **Spaces** or **Settings** unmounted it and the effect's teardown
 * unlistened all four. Coming back to Mail re-mounted the component but the store
 * was already `loadedOnce`, so `loadInitial()` was skipped as well — leaving a
 * window with NO mail listeners and NO re-read, for the rest of the app's run:
 *
 *  - `mail:sync-updated` missed → new mail is invisible until restart.
 *  - `mail:outbox-updated` missed → a send that completed while Mail was away
 *    leaves a live `UndoSendToast` whose countdown has already reached 0, offering
 *    an Undo for a message that is already gone.
 *  - `mail:draft-ready` missed and **never replayed** → an agent's prepared draft
 *    never opens, because the push is one-shot and nothing pulls it.
 *
 * ## WHY A SEPARATE COMPONENT AND NOT A HOOK IN `App`
 *
 * `App` already owns the Session listeners in a `useEffect` of its own, but the
 * mail half is a different subject and `App.tsx` is a baselined file; a component
 * that renders `null` keeps the wiring testable in the mail suite (which already
 * mocks all four `listenMail*` through the barrel) instead of adding a case to the
 * app-level file that has to re-mock the whole IPC surface to reach it.
 *
 * ## WHY BACKGROUND DELIVERY IS SAFE
 *
 * Nothing here gates on the view. It does not have to: every handler it dispatches
 * into the store is already safe with Mail off screen. `applySyncEvent` bails
 * unless `payload.accountId === activeAccountId` and re-checks account, mailbox
 * AND thread after its awaits, so a refresh that races a `selectThread` is dropped
 * rather than written. `applyOutboxEvent` is a pure store reducer over rows the
 * store already owns. `applyAccountStatusEvent` is one too, EXCEPT on the
 * `disconnected` path: since wave 9 that path hands the whole decision to the
 * store's single owner of account loss (`settleAccountLoss`), because this listener
 * being permanent is exactly what made the old two-owner version of it lose a race —
 * see the header of `store/mailAccountLoss.ts`. `applyDraftReadyEvent` is the
 * one that WRITES a composer draft from a push with no account guard — that is
 * deliberate and is what makes an agent's draft survive a mode switch: the payload
 * carries its own `accountId`, the composer is store state rather than view state,
 * and the draft opens the moment the user returns to Mail.
 */
export default function MailEventBridge() {
  useEffect(() => {
    let disposed = false;
    const unlistenPromises: Array<Promise<() => void>> = [
      listenMailSyncUpdated((payload) => {
        if (!disposed) {
          void useMail.getState().applySyncEvent(payload);
          if (useMail.getState().activeAccountId === payload.accountId) {
            void useMailSnooze.getState().loadSnoozes(payload.accountId);
            void useMailSmartViews.getState().refreshForAccount(payload.accountId);
          }
        }
      }),
      listenMailAccountStatus((payload) => {
        if (!disposed) useMail.getState().applyAccountStatusEvent(payload);
      }),
      listenMailOutboxUpdated((payload) => {
        if (!disposed) useMail.getState().applyOutboxEvent(payload);
      }),
      listenMailDraftReady((payload) => {
        if (!disposed) useMail.getState().applyDraftReadyEvent(payload);
      }),
    ];

    return () => {
      disposed = true;
      // `listen()` is async, so cleanup awaits the pending registration before
      // unlistening: React StrictMode re-runs this effect in dev, and a stale
      // listener that never gets unregistered doubles every mail event.
      for (const promise of unlistenPromises) {
        promise.then((unlisten) => unlisten()).catch(() => {});
      }
    };
  }, []);

  return null;
}
