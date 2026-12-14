import { create } from "zustand";
import { listSessions, sessionRecency } from "../lib/tauri";
import { describeIpcError } from "../lib/ipcError";
import { useSessions } from "./sessions";

/**
 * THE BOOT FETCH, AND THE ONE FIELD THAT SAYS WHEN IT FAILED.
 *
 * WHY THIS IS A STORE OF ITS OWN and not a field on `useSessions`. `sessions.ts`
 * is 1,370 code lines against a 1,370 ledger entry — zero headroom, so every line
 * added there reddens `scripts/check-file-size.sh` and has to be argued for in a
 * PR body. It is also the wrong home on the merits: `useSessions` holds the
 * SESSIONS, and "the boot read failed" is a fact about the read, not about a
 * session. `appMode.ts` is the in-repo precedent for a small app store with its
 * helpers beside its `create`, and this file follows it.
 *
 * WHY `error` IS `string | null` and not a `Record`. A `Record` field on
 * `SessionsState` would have to be added to `SESSION_KEYED_FIELDS`, whose
 * docblock warns that omission "fails the type-level completeness pin in
 * `src/store/sessions.test.ts` (`pnpm build`, not merely a runtime test)". A
 * `string | null` on its own store avoids the whole mechanism, and a boot failure
 * has no per-key shape to key by anyway.
 *
 * WHY THE MESSAGE IS `describeIpcError(err)` VERBATIM. That function is total
 * (never throws, never returns `[object Object]`), it is what every other
 * `catch`-that-shows-a-rejection in this repo calls, and its header forbids
 * building prose from `kind`, translating it, or pattern-matching its values — so
 * this file wraps it in nothing. `sessions.ts:35` imports the same function for
 * the same reason; `tasks.ts` writes `set({ error: describeIpcError(err) })` at
 * ~19 sites on the same rule.
 *
 * THE BARREL ONLY (ADR 0074). Every IPC name arrives through `../lib/tauri` — a
 * direct `lib/tauri/commands/sessions` import bypasses the `vi.mock("../lib/tauri")`
 * seam every test here stands on, and `tauriBarrel.test.ts` / `tauriBoundary.test.ts`
 * redden on it. **`pnpm build` will NOT catch that** — a bypass is a runtime
 * failure, not a type one — which is why it is stated as a rule and not left to
 * the compiler.
 *
 * WHY THE THREE FETCHES LIVE HERE rather than at the call site. `App.tsx` has the
 * headroom to keep them (696 code lines against an 800 gate, unledgered), but a
 * retry that lives in a component can only be driven by mounting that component —
 * and `App` mounts the entire window. The fetch and the rule that governs it
 * belong in one file; `tasks.ts` makes the same argument for the board read.
 */
export interface AppBootState {
  /**
   * `describeIpcError(err)` for the boot fetch's rejection, or `null` when it has
   * not failed.
   *
   * `null` is the INITIAL value and that is load-bearing, not a formality: it is
   * what tells "boot has not run" from "boot ran and failed", and
   * `BootErrorBanner` renders nothing while it is `null`. A different initial
   * value would put an error line on screen before the first fetch resolved.
   */
  error: string | null;
  /** The boot fetch's own retry entry point. Idempotent, and the ONLY way the
   *  trio is re-read.
   *
   *  Resolves `true` when the trio landed and `false` when a read was captured in
   *  `error` — and it NEVER rejects. Both halves are load-bearing, and the pair is
   *  the point: capturing the rejection is what keeps an `await` inside a mount
   *  `useEffect` from becoming an unhandled rejection, but it also means a
   *  caller cannot tell the two outcomes apart from the promise's own behaviour.
   *  `.then(onOk, onErr)` looks like it can and is not — an `async` function that
   *  caught everything always resolves, so `onErr` is unreachable. `App.tsx` was
   *  written against that shape, wrote `bootSpacesLoaded = true` after a FAILED
   *  boot, and let the first-run onboarding gate read an unread Space list as "a
   *  fresh install". **The resolved boolean is the outcome; `error` is the message.** */
  retryBoot: () => Promise<boolean>;
}

export const useAppBoot = create<AppBootState>((set) => ({
  error: null,

  retryBoot: async () => {
    // Cleared at the TOP of every run, not only on success, and that is the
    // reason this is not `set({ error: null })` in the success path alone: a
    // second failure with the SAME message would otherwise leave the store
    // unchanged and the banner already on screen would look like it had stopped
    // working. `NewSessionErrorBanner`'s field is cleared by the same per-run
    // reset for the same reason.
    set({ error: null });
    try {
      // `Promise.all`, and deliberately NOT `Promise.allSettled`: a half-populated
      // store rendered as if boot had succeeded is the same class of lie. One
      // rejection
      // therefore costs the other two arms' results as well, and the store is left
      // honestly unpopulated for the error arm to describe.
      const [rows, recency] = await Promise.all([
        listSessions(true),
        sessionRecency(),
      ]);
      // ONE call fills BOTH the recency map and the order map: the order
      // number rides this payload precisely so boot costs no third IPC
      // round-trip. (`setSpaces` — the third fetch and the Landing-Session
      // decision that read it — went with the Spaces mode.)
      useSessions.getState().setHistorySessions(rows);
      useSessions.getState().setSessionRecency(recency);
      // The outcome, on the success path only. `true` here and `false` in the
      // `catch` below is the ENTIRE contract — see `retryBoot`'s own docblock for
      // why a resolved value and not a rejection carries it.
      return true;
    } catch (err) {
      // Captured, never rethrown — the `sessions.ts` command-failure pattern and
      // `tasks.ts`'s board read both do this: an action that throws out of a mount
      // `useEffect` produces an unhandled rejection instead of an error line. The
      // four store writes above stay UN-RUN, which is what makes the store's
      // emptiness agree with the sentence on screen.
      console.error("failed to load stored sessions/recency", err);
      set({ error: describeIpcError(err) });
      return false;
    }
  },
}));