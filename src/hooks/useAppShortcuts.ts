import { useEffect } from "react";
import { useAppMode } from "../store/appMode";

/**
 * The app-wide ⌘J chord — the one app command that exists wherever the app is,
 * not wherever a particular pane happens to be mounted.
 *
 * MOUNTED EXACTLY ONCE, at `App` root, for the same reason `useAttentionAlert`
 * is (its comment says it plainly: VIEW-INDEPENDENT — mounted with the app, not
 * with the workspace). This listener used to live inside `SpacesList`, and
 * `SpacesList` is inside the `view === "settings"` ternary's else-branch: open
 * the Settings page and the component unmounts, the effect cleans up, and the
 * chord stops existing until you come back. A command that exists in one of the
 * app's two views is not an app command.
 *
 * ⌘N and ⌘O went with the Spaces mode: ⌘N started a coding Session and ⌘O opened
 * the Open Space dialog, and neither has a surface left. ⌘J (open/close the Mail
 * Assistant sidecar) is the surviving chord, and it keeps the guard that made it
 * work — a `Cmd`/`Ctrl` chord is an app command, not text editing, so it is
 * claimed with the caret sitting in the mail composer's textarea (the old
 * "the caret is in a text field means this is not our key" guard killed both
 * chords on the first keystroke in a draft, and the composer never blurs).
 *
 * NO INTERACTION WITH `useAttentionAlert` IS NEEDED, and none is wanted. That
 * hook listens in the CAPTURE phase — precisely because other handlers stop
 * propagation, so an activity signal has to be taken before anyone can swallow
 * it — and this hook adds a BUBBLING listener without removing one. The two
 * therefore coexist on the same event: activity is recorded first, the chord is
 * taken second, and neither sees the other's decision.
 */
export function useAppShortcuts(): void {
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!e.metaKey && !e.ctrlKey) return;
      // Auto-repeat fires once per repeat and each sequential repeat would toggle
      // the sidecar back; Shift/Alt combinations are not ours to claim.
      if (e.repeat || e.shiftKey || e.altKey) return;
      // Stand aside inside an open modal OR inside the mail composer (where ⌘J
      // opens the inline Composer AI flyout instead of toggling the sidecar).
      // Radix moves focus INSIDE the content, so an `<input>` there still
      // matches via `closest`. BOTH dialog roles are needed: Radix's AlertDialog
      // renders `role="alertdialog"`, which does NOT match `[role='dialog']`,
      // and the Settings remove-confirmations are AlertDialogs.
      if (
        e.target instanceof HTMLElement &&
        e.target.closest(
          "[role='dialog'], [role='alertdialog'], [data-testid='mail-composer']",
        )
      ) {
        return;
      }
      if (e.key.toLowerCase() === "j") {
        e.preventDefault();
        useAppMode.getState().toggleMailSidecar();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);
}
