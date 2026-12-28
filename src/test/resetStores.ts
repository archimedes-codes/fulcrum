import { useSessions } from "../store/sessions";
import { useSettings } from "../store/settings";
import { useSubagents } from "../store/subagents";
import { useInteractive } from "../store/interactive";
import { useSubagentSelection } from "../store/subagentSelection";
import { useQueuedPrompts } from "../store/queuedPrompts";
import { usePermissions } from "../store/permissions";
import { useOnboarding } from "../store/onboarding";
import { useAppMode } from "../store/appMode";
import { useAppBoot } from "../store/appBoot";
import { useMail } from "../store/mail";
import { useMailAi } from "../store/mailAi";
import { useMailSmartViews } from "../store/mailSmartViews";
import { useMailSnooze } from "../store/mailSnooze";
import { useMailUndo } from "../store/mailUndo";
import { useDrafts } from "../store/drafts";
import { useUnseenFinished } from "../store/unseenFinished";
import { resetMailOptimisticState } from "../store/mailOptimistic";
import type { StoreApi } from "zustand";

/**
 * The store half of test isolation.
 *
 * WHY THIS EXISTS. Every test file that touches a store currently hand-writes a
 * `beforeEach` with the keys it happens to remember, and `sessions.ts` has more
 * data fields than any such list names — so whichever fields the hand-written
 * version of `SpaceTabs.test.tsx`'s reset left out (`history`, `contextUsage`,
 * `compacting`, `inTurn`, `stopReasons`, `stalled`, `newSessionError`, …) leaked
 * from one case to the next inside a file, which is how a test starts passing
 * for a reason nobody intends. This resets every store to the state zustand
 * itself captured at creation, so the list of fields is not something a test has
 * to remember. No comment here quotes HOW MANY data fields a store has, on
 * purpose: the count is a property of the store, it changes the moment a field
 * is added, and every file that repeats the number has to be found and corrected
 * when it does — which is the same failure this module exists to end.
 *
 * THREE THINGS THIS DOES **NOT** DO — read these before trusting it.
 *
 *  1. It does not MERGE. `zustand`'s `setState` SHALLOW-MERGES by default, so a
 *     reset written as `setState({ sessions: [] })` leaves every other dirty key
 *     standing. That is the bug this module exists to avoid, so each reset here
 *     passes `replace = true` and installs the WHOLE captured initial state.
 *     A caller adding a partial reset in a test file re-introduces the hazard.
 *
 *  2. It does not touch MODULE-SCOPE state, because it cannot: a module `let`
 *     is not store state. `src/store/sessions.ts` holds five of them —
 *     `newSessionInFlight` and `clientMessageSeq` — and neither is exported, so nothing outside that file can reach
 *     them. The name is
 *     therefore deliberately `resetStores`, not `resetGlobalState`: a test that
 *     needs one of those cleared needs a named reset exported from
 *     `sessions.ts`, which is a change to the store, not to this file.
 *     `src/test/fixtures.test.ts` pins the limitation with a live check on
 *     `clientMessageSeq`, so the name cannot quietly promise more than it does.
 *
 *  3. It does not reset MODULE-SCOPE flags. It used to ship a second entry
 *     point, `resetModuleFlags()`, whose only occupant was the Open Space
 *     dialog's flag; that dialog is gone with the Space tabs, so there is
 *     nothing left for the seam to hold and the function is deleted rather than
 *     left as an empty export. A module `let` has no `getInitialState()` to go
 *     back to, so any future one needs a named reset exported from ITS OWN
 *     module — a change to that module, not to this file.
 */

/** The stores this helper owns, listed once.
 *
 * Verified against `grep -rn 'create<' src/store`, which reports one MORE store
 * than this list holds: `useModelCatalog` is deliberately OUT. It is a lazily
 * loaded catalog CACHE whose `loadModels()` early-returns once `loadedOk` is set,
 * so resetting it to "fresh" would send every component test that renders a Model
 * picker back through an un-mocked `listModels` IPC. `SidePane.test.tsx:105-113`
 * and `SettingsPage.test.tsx:374` both document that exclusion at their own reset
 * sites — a later executor adding it here must expect those two to change shape.
 *
 * Typed as `StoreApi<unknown>[]` rather than left to inference: the state
 * types differ, so an inferred array has a UNION element type, and calling
 * `setState` on a union of differently-typed signatures is a `tsc` error ("Each
 * member of the union type has signatures, but none of those signatures are
 * compatible"). `unknown` is sound here because the value passed to `setState`
 * is that same store's own `getInitialState()` result. */
const ALL_STORES: readonly StoreApi<unknown>[] = [
  useSessions,
  useSettings,
  useSubagents,
  useInteractive,
  useSubagentSelection,
  useQueuedPrompts,
  usePermissions,
  useOnboarding,
  useAppMode,
  useAppBoot,
  useMail,
  useMailAi,
  useMailSmartViews,
  useMailSnooze,
  useMailUndo,
  useDrafts,
  useUnseenFinished,
];

/**
 * Restore every store to the state it was created with.
 *
 * `getInitialState()` is zustand's own capture of the object the `create`
 * callback returned, so the initial shape is never restated here (a hand-written
 * "initial" would drift the first time a field is added to a store). Passing
 * `replace = true` installs it wholesale — see the no-merge note above. The
 * actions ride along in that same object, so they stay callable afterwards.
 */
export function resetStores(): void {
  resetMailOptimisticState();
  for (const store of ALL_STORES) {
    store.setState(store.getInitialState(), true);
  }
}
