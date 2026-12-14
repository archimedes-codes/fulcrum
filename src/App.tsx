import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { PenSquare, RefreshCw, Search } from "lucide-react";
import {
  listenInteractiveEvent,
  listenInteractiveRequest,
  listenInteractiveRequestClose,
  listenPermissionRequest,
  listenSessionClosed,
  listenSessionStalled,
  listenSessionTitled,
  listenSessionUpdate,
  listenSubagentClosed,
  listenSubagentSessionStarted,
} from "./lib/tauri";
import { createBatchedSessionUpdate } from "./lib/batchSessionUpdates";
import { INTERACTIVE_EVENTS } from "./lib/ipc/events";
import { onSessionClosed } from "./store/sessionLifecycle";
// TWO consumers of the same seam, and the same reason for both — see the
// `createBatchedSessionUpdate` call below.
import { consumeAdvanceAdvice } from "./store/taskLaunch";
import { noteBoardWriteFrame } from "./store/boardWriteSignal";
import { discardSessionMessages, useSessions } from "./store/sessions";
import { useSettings } from "./store/settings";
import { useOnboarding } from "./store/onboarding";
import {
  modeAfterSettingsChange,
  modeForLaunch,
  useAppMode,
} from "./store/appMode";
import { useAppBoot } from "./store/appBoot";
import { useMail } from "./store/mail";
import { useModelCatalog } from "./store/modelCatalog";
import { usePermissions } from "./store/permissions";
import { useInteractive } from "./store/interactive";
import { evictableClosedIds, useSubagents } from "./store/subagents";
import { useSubagentSelection } from "./store/subagentSelection";
import { flushSubagentQueuedPrompts } from "./store/subagentFollowUp";
import SpacesList, { LEFT_PANE_WIDTH } from "./components/SpacesList";
import LeftSidebarShell from "./components/LeftSidebarShell";
import { FulcrumLogo } from "./components/FulcrumLogo";
import MailSidebar from "./components/mail/MailSidebar";
import MailEventBridge from "./components/mail/MailEventBridge";
import MailWorkspace from "./components/mail/MailWorkspace";
import ChatSidebar from "./components/chat/ChatSidebar";
import ChatWorkspace from "./components/chat/ChatWorkspace";
import ScratchpadWorkspace from "./components/chat/ScratchpadWorkspace";
import { Button } from "./components/ui/button";
import SpaceTabs from "./components/SpaceTabs";
import ChatStream from "./components/ChatStream";
import SidePane from "./components/SidePane";
import WindowControls from "./components/WindowControls";
import { SidePaneToggleButton } from "./components/SidePaneToggleButton";
import SubagentDetailHost from "./components/SubagentDetailHost";
import { SubagentModals } from "./components/SubagentModals";
import SettingsPage from "./components/settings/SettingsPage";
import SettingsSidebar, {
  type SettingsSection,
} from "./components/settings/SettingsSidebar";
import OnboardingFlow from "./components/onboarding/OnboardingFlow";
import TasksBoard from "./components/TasksBoard";
import WorkflowsCanvas from "./components/workflows/WorkflowsCanvas";
import { SpaceCwdProvider } from "./components/SpaceCwd";
import { cn } from "./components/lib/utils";
import { useAttentionAlert } from "./hooks/useAttentionAlert";
import { useModeIndicators } from "./hooks/useModeIndicators";
import { useAttentionAlertClick } from "./hooks/useAttentionAlertClick";
import { useAttentionAlertSound } from "./hooks/useAttentionAlertSound";
import { useAppShortcuts } from "./hooks/useAppShortcuts";
import {
  getAutoCheck,
  startAutoUpdateCheck,
  subscribe as subscribeUpdateStore,
} from "./lib/updateStore";
import {
  getNewSpaceDialogOpen,
  setNewSpaceDialogOpen,
  subscribeNewSpaceDialog,
} from "./lib/newSpaceDialogState";
import NewSpaceDialog from "./components/NewSpaceDialog";
import NewSessionErrorBanner from "./components/NewSessionErrorBanner";
import BootErrorBanner from "./components/BootErrorBanner";
import { useActiveSpaceCwd } from "./hooks/useActiveSpaceCwd";
import { useSessionTitleRecovery } from "./hooks/useSessionTitleRecovery";
import { useWindowMaximized } from "./hooks/useWindowMaximized";
import type { AppView } from "./lib/appView";

function App() {
  // Attention alerts (ADR 0038/0039): arm the OS notification when a Session
  // has been paused on the user, disarm on the evidence or on their input.
  // VIEW-INDEPENDENT like the listeners below — mounted with the app, not with
  // the workspace, so a pause still alerts while the Settings page is open (the
  // workspace unmounts there).
  useAttentionAlert();

  // The Attention alert's AUDIBLE cue (ADR 0133): Rust emits
  // `attention-alert-sound` when the alert survived the focus drop, and the app
  // plays the chosen clip because the notification server was told to be quiet.
  // VIEW-INDEPENDENT for the SAME reason as the hook above and the click
  // listener below — mounted with the app, not with the workspace, which every
  // non-workspace view UNMOUNTS: an alert legitimately fires while the Settings
  // page is open (the workspace is unmounted there), and a cue listener inside
  // the view ternary would not exist at the moment the alert arrives.
  useAttentionAlertSound();

  // The ⌘N / ⌘O chords (app commands, so app-scoped). SAME reason as the hook
  // above: the pane that used to own this listener (`SpacesList`) sat inside the
  // view ternary, so it was unmounted while the Settings page was open and a
  // chord declared there did not exist there. (Spec D2 has since hoisted that
  // pane out of the ternary, but the chord stays app-scoped — it is an app
  // command, and it must survive whatever the sidebar does.)
  // See `useAppShortcuts` for what it claims and what it no longer yields
  // to.
  useAppShortcuts();

  // Title recovery (#143): re-read the stored rows when the window regains
  // focus, so a `session-titled` push that was dropped cannot strand a live
  // Session's label until restart. App-scoped like the two hooks above — the
  // sidebar row it fixes is visible while the Settings page is open (the
  // workspace is unmounted there), so a hook mounted with the workspace would
  // not exist exactly when the stale label is on screen. See the hook's own doc
  // for why it calls ONLY `listSessions`.
  useSessionTitleRecovery();

  // Register the Tauri event listeners once; dispatch into the stores.
  // `listen()` is async, so cleanup must await the pending registrations
  // before unlistening: React StrictMode re-runs the effect in dev, and a
  // stale listener that never gets unregistered doubles every event.
  useEffect(() => {
    const unlistenPromises: Array<Promise<() => void>> = [];
    // Coalesce the `session-update` events into one store update per frame:
    // a local agent at a high thinking level emits ~1000 chunks/sec, and one
    // React render per event would saturate the webview main thread (the UI
    // renders at ~1fps while the GPU sits idle — see `batchSessionUpdates.ts`).
    //
    // The callback is ALSO the auto-advance chain's claim seam, and it is HERE rather
    // than in a store action because this is the one place every live `session-update`
    // actually passes through: `applySessionUpdates` (plural) is the live reducer and
    // its singular sibling is only ever called by `addSystemLine`. A `mark_done` claim's
    // launch instruction rides `rawOutput.details.advanceAdvice` on a
    // `tool_call_update`, so a seam anywhere else would never see one — the feature
    // would look configured and do nothing, which is the failure this whole line of work
    // exists to remove. The launch is `void`ed inside `consumeAdvanceAdvice` (the
    // `ask`-gate deadlock that file records), so this stays fire-and-forget.
    //
    // THE SAME SEAM ALSO RAISES THE BOARD-WRITE SIGNAL, and for the reason that has
    // already been argued once above rather than restated: this is the one place every
    // live `session-update` passes through, so the second consumer — the mid-turn "a
    // board verb just RAN in this Space" tick `store/boardWriteSignal` carries and
    // `hooks/useTaskBoardAutoRefresh` turns into a re-read — is offered the same items
    // here and nowhere else. A seam in a store action would never see the settling
    // `tool_call_update` the recogniser waits for, and the board would repaint on the
    // turn's settle edge alone: configured, silent, and green in every mocked test.
    // It is a second STATEMENT in this existing callback rather than a new argument to
    // `createBatchedSessionUpdate` or a new `listen*` registration, so the batcher
    // module does not change and the ordering rule it documents (after `apply`, so the
    // frame is already in the store) is inherited rather than duplicated.
    const batchedSessionUpdate = createBatchedSessionUpdate(
      (items) => useSessions.getState().applySessionUpdates(items),
      (fn) => requestAnimationFrame(fn),
      (items) => {
        for (const item of items) {
          consumeAdvanceAdvice(item.sessionId, item.update);
          noteBoardWriteFrame(item.sessionId, item.update);
        }
      },
    );
    unlistenPromises.push(
      listenSessionUpdate((payload) =>
        batchedSessionUpdate({
          sessionId: payload.sessionId,
          update: payload.update,
        }),
      ),
    );
    unlistenPromises.push(
      listenSessionClosed((payload) => {
        onSessionClosed(payload.sessionId, payload.reason);
      }),
    );
    // A Worker crash (ADR 0025): the `session-stalled` event marks the
    // session STALLED in the store (the `SessionStalledBanner`'s data
    // source — the `StalledPayload` shape: `sessionId` + `at` + `crashLog`).
    unlistenPromises.push(
      listenSessionStalled((payload) =>
        useSessions
          .getState()
          .markStalled(payload.sessionId, payload.at, payload.crashLog),
      ),
    );
    // A crashed CHILD leaves the sidebar's running list too. `subagent-closed`
    // is the only frame that normally ends a child, and a crash never emits it
    // (`handle_crash` removes no live entry and emits no closing frame), so
    // without this the entry stayed `status: "running"` and the Sessions list
    // kept showing a child that was no longer running. `markStalled` is a
    // NO-OP for an id that is not a child and for one that already closed, so
    // routing the MAIN session's stall through it as well is harmless — one
    // handler, one rule, no id lookup here.
    unlistenPromises.push(
      listenSessionStalled((payload) =>
        // `StalledPayload.crashLog` is `string | null` and the store's
        // parameter is `string | undefined`, so nullish-coalesce rather than
        // widen the store's signature to admit `null` it does not store.
        useSubagents
          .getState()
          .markStalled(payload.sessionId, payload.crashLog ?? undefined),
      ),
    );
    // A generated session title (the naming pass): the label rides this PUSH
    // because `listSessions` is fetched ONCE at boot (below) — a title minted
    // in this run would otherwise never reach the sidebar / side pane. Since
    // #143 there IS a second route, `useSessionTitleRecovery` (a focus-driven
    // re-read merged by `mergeRefreshedSessionRows`), but the push stays the
    // INSTANT one and the recovery is the backstop for a frame this broadcast
    // dropped — do not delete this listener on the theory the pull covers it.
    unlistenPromises.push(
      listenSessionTitled(({ sessionId, title }) =>
        useSessions.getState().titleSession(sessionId, title),
      ),
    );
    unlistenPromises.push(
      listenPermissionRequest((payload) =>
        usePermissions
          .getState()
          .addPrompt(payload.sessionId, payload.requestId, payload.request),
      ),
    );
    unlistenPromises.push(
      listenInteractiveRequest((payload) =>
        useInteractive.getState().addRequest(payload.sessionId, payload),
      ),
    );
    // A DROPPED gate closes its card. Two emitters reach this one listener:
    // the `sudo_exec` drop guard (a turn cancel skips the flow's exit-path
    // cleanup — pre-fix the modal stayed open with no pending response, and a
    // late answer got `Ok(true)` with the send silently failing), and
    // `finish_subagent` (ADR 0055 — a **Subagent session** torn down with an
    // unanswered gate; the router's own pending-modal cleanup is unreachable
    // for a child, so that teardown is the emitter and keys the frame to the
    // CHILD id). `cleanup_pending_modals` emits it too, for a MAIN session.
    //
    // BOTH stores are cleared, because the gates live in TWO of them: an `ask`
    // / `confirm` / `password` prompt in `useInteractive.requests`, a
    // **Permission** prompt in `usePermissions.prompts` — and
    // `usePermissions` had NO listener at all for this event (its only removal
    // was `PermissionPrompt.tsx`'s local one on an ANSWER). So a Permission
    // card was unclosable by every emitter, including `cleanup_pending_modals`,
    // which has been emitting closes for tracked Permission modals all along
    // into a listener that ignored them. That pre-existing hole is fixed as a
    // side effect here.
    //
    // Calling both for either kind is SAFE: `removeRequest` and `removePrompt`
    // both FILTER one `requestId` out of one session's list, so the store that
    // never held it is an idempotent no-op — it does not wipe its other rows.
    unlistenPromises.push(
      listenInteractiveRequestClose((payload) => {
        useInteractive
          .getState()
          .removeRequest(payload.sessionId, payload.requestId);
        usePermissions
          .getState()
          .removePrompt(payload.sessionId, payload.requestId);
      }),
    );
    unlistenPromises.push(
      listenInteractiveEvent((payload) => {
        const s = useInteractive.getState();
        // Exhaustive over `InteractiveEventName` (the discriminants now live in
        // `ipc/events.ts`, and `InteractiveEventPayload.event` is typed as that
        // union) — adding a name there without a case here is a compile error.
        // The DEFAULT LOGS AND RETURNS: the worker builds these names with no
        // Rust-side closed set, so an unlisted-but-real frame is possible, and
        // throwing inside a listener would turn today's silent drop into a
        // runtime exception. Wire note: the bus's `COST_UPDATE` arrives as
        // `cost_update`, NOT `cost`.
        switch (payload.event) {
          case INTERACTIVE_EVENTS.todosUpdate:
            s.applyTodoUpdate(payload.sessionId, payload.payload);
            return;
          case INTERACTIVE_EVENTS.todosClear:
            // One argument: a clear names a SESSION, and the payload's `source`
            // is not consulted (ADR 0041).
            s.applyTodoClear(payload.sessionId);
            return;
          case INTERACTIVE_EVENTS.state:
            s.applyState(payload.sessionId, payload.payload);
            return;
          case INTERACTIVE_EVENTS.costUpdate:
            s.applyCost(payload.sessionId, payload.payload);
            return;
          case INTERACTIVE_EVENTS.session:
            s.applySession(payload.sessionId, payload.payload);
            return;
          default: {
            // Compile-time exhaustiveness WITHOUT a runtime throw: while every
            // `InteractiveEventName` has a case above, `unhandled` narrows to
            // `never`; add a discriminant without a handler and this line is a
            // type error. The frame is then IGNORED VISIBLY (a throw inside a
            // listener is a behaviour regression, and the worker has no
            // Rust-side closed set, so an unlisted-but-real frame is possible).
            const unhandled: never = payload.event;
            console.warn(
              `interactive-event: no handler for "${unhandled}"`,
              payload.sessionId,
            );
            return;
          }
        }
      }),
    );
    // Subagent sessions (Task 4): the `subagent-session-started` /
    // `subagent-closed` events feed the subagents store (the panel's
    // authority for subagent STATUS + the metrics SNAPSHOT — the existing
    // `listenSessionClosed` handler above stays as-is; its interactive-store
    // deletion is exactly why the metrics live in the snapshot).
    unlistenPromises.push(
      listenSubagentSessionStarted((p) =>
        useSubagents.getState().addSession({
          sessionId: p.sessionId,
          parentSessionId: p.parentSessionId,
          agentName: p.agentName,
          // (issue #47) Copied verbatim — the store never derives it, and an
          // older payload leaves it absent (which renders nothing).
          //
          // ABSENT, not present-and-`undefined`, and that is why this is a
          // conditional spread instead of a plain assignment: the field is
          // OPTIONAL precisely so a backend that predates it OMITS it, and
          // `store/subagents.ts` documents + tests that an `undefined`-valued
          // key is NOT the same shape as an absent one (`"nameResolution" in
          // entry`). An unconditional `nameResolution: p.nameResolution` made
          // every older payload through this real wiring produce the one shape
          // the store test forbids. Harmless while every reader branches on
          // `=== "unmatched"`, but the invariant is only worth having if the
          // wire path upholds it — `App.test.tsx` now pins the key's ABSENCE.
          ...(p.nameResolution !== undefined
            ? { nameResolution: p.nameResolution }
            : {}),
          task: p.task,
          status: "running",
          model: p.model,
          thinkingLevel: p.thinkingLevel,
        }),
      ),
    );
    unlistenPromises.push(
      listenSubagentClosed((p) => {
        // Keep this child's transcript readable while its entry stays in
        // `useSubagents` (so clicking a finished subagent in the sidebar shows
        // its full history), and discard ONLY the oldest closed entries that
        // `markClosed` is about to evict past `MAX_CLOSED_ENTRIES` — BEFORE
        // `markClosed` removes them from `entries` (`discardSessionMessages`
        // checks `entries[id]` as its main-session guard).
        const subagentsState = useSubagents.getState();
        const closingEntry = subagentsState.entries[p.sessionId];
        for (const evictedId of evictableClosedIds(
          subagentsState.entries,
          p.sessionId,
        )) {
          discardSessionMessages(evictedId);
        }
        subagentsState.markClosed(
          p.sessionId,
          p.status,
          p.error,
          p.metrics,
          p.reason,
        );
        useInteractive.getState().applyTodoClear(p.sessionId);
        if (closingEntry) {
          void flushSubagentQueuedPrompts(
            p.sessionId,
            closingEntry.parentSessionId,
            closingEntry.agentName,
          );
        }
      }),
    );
    return () => {
      for (const p of unlistenPromises) {
        p.then((unlisten) => unlisten()).catch(() => {});
      }
    };
  }, []);

  // On boot, load the stored sessions AND spaces (the client owns history:
  // every session survives a restart). `listSessions(true)` fetches the
  // FULL list (archived included); the store splits it by the flag, and
  // `setSpaces` auto-selects (Task 5) the recent landing for boot. No
  // listener changes: close reasons flow through the existing
  // `handleSessionClosed`).
  //
  // The THIRD fetch is `sessionRecency()` — the recency AND the stored order
  // number per Session (ADR 0075: position is not evidence, so the Landing
  // Session `setSpaces` picks has to be told what recency is). Its result is
  // written BEFORE `setSpaces` for exactly that reason; see the effect below.
  //
  // The content-area view: the workspace (the default), the settings
  // page (opened from the `SpacesList`'s `Settings` door), the Task BOARD (opened
  // from the `SpacesList`'s `Tasks` command), or the WORKFLOWS canvas (opened from
  // the `SpacesList`'s `Workflows` command). Every non-workspace view
  // UNMOUNTS the workspace — which is now exactly `ChatStream` / `SidePane` /
  // `SubagentDetailHost`; the `SpacesList` is hoisted ABOVE the ternary and
  // mounts on every view (spec D2), so it is no longer one of the
  // unmounted surfaces. (The ZCode `opacity-0` + `inert` pattern is for
  // keeping the workspace MOUNTED — the stores are the source of truth and
  // re-hydrate on remount, so the simpler unmount is used): a session
  // running in the background keeps streaming into the stores (the listener
  // `useEffect`s above are view-independent), and `ChatStream` / `SidePane`
  // re-read them on remount while the Session list never stopped reading them.
  //
  // FOUR ARMS, AND EVERY NON-WORKSPACE ONE NEEDS TO BE EXPLICIT. The workspace is
  // the implicit `else` of the ternary below, so a value the ternary does not name
  // renders the WORKSPACE. Widen the union without adding the arm and the new value
  // would paint the chat column and the Side pane — a green build, a passing
  // smoke test, and no new view. This is not a hypothetical: it is the shape the
  // `"board"` arm was spelled out to avoid, and the `"workflows"` arm is spelled
  // out for the identical reason. Each arm therefore has a test that asserts BOTH
  // halves — its own surface IS on screen and `ChatStream`'s composer is NOT
  // (`App.test.tsx`'s board case, `App.workflows.test.tsx`'s canvas case). Asserting
  // only "my surface is missing" would also be true of a click that never changed the
  // view, which is how a routing pin goes vacuous while still reading green.
  //
  // WHY THE WORKSPACE STAYS THE `else` rather than becoming a fifth explicit arm,
  // since the paragraph above has just argued for explicitness: naming it would make
  // the union exhaustive-checkable, which is the only gain, and it would cost the one
  // property that makes the trap survivable at all — with an explicit workspace arm,
  // an unknown value renders NOTHING instead of the workspace, so a widened union
  // becomes a blank window rather than a familiar-looking screen. The pins are what
  // actually catch it, and they are per-arm.
  //
  // THE UNION IS IMPORTED, not declared here (`lib/appView.ts`) — the three production
  // spellings of it are now one, so a widening happens in a single place. That removes the
  // restatements and NONE of the pins above: a shared union cannot make an unnamed arm an
  // error, because the workspace is the `else`.
  const [view, setView] = useState<AppView>("workspace");
  const [settingsSection, setSettingsSection] =
    useState<SettingsSection>("general");
  // The Attention-alert CLICK listener (ADR 0038/0039's client half): click an
  // alert → land on the Session that raised it. APP-SCOPED for the same reason
  // as the three hooks at the top of this component — every non-workspace
  // arm of the ternary below UNMOUNTS the workspace, and an alert legitimately
  // fires while any of them is open, so a listener mounted with the workspace
  // would not exist at the moment of the click.
  //
  // Mounted HERE rather than beside `useAttentionAlert()` above because it needs
  // ONE thing that is App-local and not store state: `setView`. The call is
  // unconditional (hook order is stable), and the registration + its cleanup
  // live in the hook's own effect — nothing is added to the big
  // `unlistenPromises` list below, because this hook owns its own registration.
  useAttentionAlertClick(setView);
  // The Subagent sheet needs to know about this transition, and it is told — it
  // is not rewritten. `SubagentDetailHost` lives in the ternary's else-branch, so
  // opening Settings UNMOUNTS the sheet while `useSubagentSelection` keeps its
  // value; `SubagentModals` is a sibling of the whole ternary and reads that
  // selection to decide whether to dodge the sheet, so a selection naming a sheet
  // that is not mounted would detach the card panel by the sheet's own width
  // (`SUBAGENT_SHEET_WIDTH`) and float it across the Settings page. The fix is to
  // hand that overlay the one fact it cannot see for itself — `sheetMounted` on
  // the JSX below — NOT to `select(null)` on the way in: the selection is the
  // SHEET's state (`store/subagentSelection`, written only by `SubagentDetailHost`
  // and the `SubagentDelegatingCard` rows that open the sheet), so clearing it here
  // both reached across a store boundary to fix a different component's geometry
  // and cost the user their open
  // sheet, leaving Back from Settings with the transcript closed. Keeping the
  // selection is also the cheaper answer: the sheet re-mounts with the same
  // transcript it had, and the `hidden`-class outer `div` plus the store-backed
  // rows mean nothing else needs re-syncing.
  // The Open Space dialog's flag — the SHARED module's, read with a two-arg
  // `useSyncExternalStore`. `App` is now the dialog's ONLY render site, so this
  // read is what makes the dialog survive the
  // Settings view: the raise sites are the root chord, the tab strip's `+` and
  // the sidebar's buttons, and a flag with an owner inside the workspace could
  // not be answered while the workspace is unmounted.
  const newSpaceDialogOpen = useSyncExternalStore(
    subscribeNewSpaceDialog,
    getNewSpaceDialogOpen,
  );
  // The background update check's preference (ADR 0121), read through the shared
  // store so a toggle in Settings starts or stops the timer live. The check runs
  // here, in `App`, and NOT in the Settings section: it has to keep its 12-hour
  // cadence while the user is in the workspace or any other view.
  const autoUpdateCheck = useSyncExternalStore(subscribeUpdateStore, getAutoCheck);
  useEffect(() => (autoUpdateCheck ? startAutoUpdateCheck() : undefined), [autoUpdateCheck]);
  const isMaximized = useWindowMaximized();
  // Boot's OUTCOME, as the ONE local value this component owns.
  // `null` = boot has not settled, `true` = it resolved, `false` = it rejected.
  //
  // WHY THE THIRD VALUE. `SpacesList`'s error arm and the onboarding gate below
  // both need to tell "loaded and empty" from "never loaded", and before
  // `store/appBoot` existed nothing could: the old flag was a boolean, so "still
  // loading" and "the fetch rejected" were the SAME value (`false`), a rejected
  // boot left it there forever, and the user got neither an explanation nor the
  // first-run wizard. A rejected boot STILL does not fire onboarding — opening a
  // wizard over a failed `list_spaces` would decide "fresh install" from an answer
  // that never arrived — but it now says so out loud through `BootErrorBanner`.
  //
  // WHY THIS IS STATE AND NOT `useAppBoot.error === null`. The tempting derivation
  // is a one-liner, and it looks safe because `retryBoot` clears `error` at the top
  // of every run and then writes a message back — which reads as `null → message`,
  // a change, so an effect watching it would re-fire. It does NOT re-fire, and the
  // reason matters: React batches both writes inside ONE microtask, and a
  // microtask flush re-renders at most once with the FINAL value, which is
  // `null → null` — no change, no re-render. So the derived flag is not merely
  // redundant, it is a flag that can never observe a FAILURE AT ALL.
  //
  // An effect keyed on `bootError` instead is worse in the other direction:
  // MEASURED, not reasoned — 11,157 boot round trips from ONE mount before the run
  // was killed, three IPC commands each. The two writes are NOT seen as one batch
  // there (the second is inside an `await`ed `Promise.all`, i.e. a later task), so
  // the store publishes `null` and subscribers re-render on it, and the effect's
  // own `retryBoot` re-arms the cycle. A mount-once effect cannot be re-armed by
  // anything it triggers, which is why the trigger below is an explicit counter
  // only the Retry button can move.
  const [bootSpacesLoaded, setBootSpacesLoaded] = useState<boolean | null>(
    null,
  );
  /** Rises by one for every boot run the user asked for, so the mount-once effect
   *  below can be re-run WITHOUT watching a value that run itself writes. */
  const [bootRunNonce, setBootRunNonce] = useState(0);
  /** The RETRY's entry point, handed to `BootErrorBanner` below: re-run the boot
   *  fetch AND re-arm the mount effect that owns the local flag — which an effect
   *  keyed on the store's own field cannot do (see the declaration above for both
   *  measurements). The nonce rises even when the run fails again, because "the
   *  user asked again" is the fact being recorded and not "it worked".
   *
   *  A PROP and not a store action on purpose. `retryBoot` in the store owns the
   *  fetch and its own failure; what only `App` can own is the LOCAL flag that
   *  gates onboarding, and a store action cannot raise another component's state.
   *  Splitting it this way keeps the store testable without a mount (`store/appBoot.test.ts`
   *  drives the fetch directly) while the retry the PERSON presses stays one
   *  gesture that does both halves. */
  const requestBootRetry = () => {
    setBootRunNonce((n) => n + 1);
  };
  const onboardingOpen = useOnboarding((s) => s.open);
  const mode = useAppMode((s) => s.mode);
  const setMode = useAppMode((s) => s.setMode);
  const applyLaunchMode = useAppMode((s) => s.applyLaunchMode);
  const pendingSettingsSection = useAppMode((s) => s.pendingSettingsSection);
  const returnToWorkspaceNonce = useAppMode((s) => s.returnToWorkspaceNonce);
  const mailAccountCount = useMail((s) => s.accounts.length);
  const activeMailAccountId = useMail((s) => s.activeAccountId);
  const modeIndicators = useModeIndicators(mode, view);
  const settings = useSettings((s) => s.settings);
  const settingsLoaded = useSettings((s) => s.loaded);
  /** The mode the switcher renders first and this launch opens in. Reads
   *  `"spaces"` while settings are still loading (`settings === null`). */
  const primaryMode = settings?.primaryMode ?? "spaces";
  /** Whether the Mail segment exists at all. `false` while settings are still
   *  loading, so the fallback AGREES with the backend's shipped default (a plain
   *  `#[serde(default)]` = `false`) instead of contradicting it. A loading
   *  fallback is a stand-in for the default, and when the two disagree the first
   *  frame after launch shows a control the person's own settings then remove.
   *
   *  This read `?? true` while the backend default was `default_true`, which was
   *  consistent at the time; the default is now `false` and the fallback had to
   *  move with it. Left alone it rendered a Mail segment for the whole boot window
   *  on an install with Mail switched off — clickable, so `mode` really became
   *  `"mail"` and the Mail pane really mounted and fetched — and the segment then
   *  vanished under the person when the document landed. NOT a dead end (measured:
   *  Spaces is still rendered and enabled, and the disable-resets-mode effect below
   *  moves them out as soon as settings land), which is exactly why this is worth
   *  a comment rather than a fix-the-emergency: the defect is a mode offered and
   *  then withdrawn, not a person stranded. Pinned by the boot-window cases in
   *  `App.mail.test.tsx`.
   *
   *  The cost of `false` is the mirror image and is accepted: an install with Mail
   *  ENABLED sees the segment appear when settings land rather than at frame zero.
   *  If the two ever move apart again, `fixtures.test.ts` reddens. */
  const mailEnabled = settings?.mailModeEnabled ?? false;
  /** Whether the Chat segment exists at all. `true` while settings are still
   *  loading, because the rule the line above states is "the fallback AGREES
   *  with the backend's shipped default" — not "the fallback is `false`". Chat's
   *  default is the opposite of Mail's (`default = "default_true"`, since Chat
   *  needs no credentials), so mirroring the DISCIPLINE means `?? true` here, and
   *  the asymmetry is pinned on both sides: `chat_enabled` in `settings_types.rs`
   *  and the `expect(settings.chatEnabled).toBe(true)` in `fixtures.test.ts`.
   *  The accepted cost is that same mirror image: an install that has explicitly
   *  switched Chat OFF sees the segment for the boot window and then loses it,
   *  exactly the window the Mail cases measure — Spaces stays rendered and
   *  enabled throughout, and the disable-resets-mode effect below moves anyone who
   *  walked in out as soon as settings land. */
  const chatEnabled = settings?.chatEnabled ?? true;
  const spacesCount = useSessions((s) => s.spaces.length);
  const selectedSubagentId = useSubagentSelection((s) => s.selectedSessionId);
  const hasSelectedSubagent = useSubagents((s) =>
    selectedSubagentId ? Boolean(s.entries[selectedSubagentId]) : false,
  );

  // The ONE-SHOT boot flag, a `useRef` rather than state because nothing renders
  // from it. It exists because the effect below re-runs on a RETRY, so the two
  // fetches that must stay one-shot — the model catalog and the Task badge map,
  // neither of which is a `Promise.all` arm and neither of which a person pressing
  // Retry asked for — need their own gate. It is here because "boot fetches happen
  // exactly once" is a claim `App.test.tsx` pins with
  // `expect(taskNumbers).toHaveBeenCalledTimes(1)`.
  const bootAttempted = useRef(false);
  useEffect(() => {
    // THE TRIO MOVED INTO THE STORE (`store/appBoot.retryBoot`), and the reason is
    // the retry: an error line whose way out lives inside a component can only be
    // driven by mounting that component, and `App` mounts the whole window. The
    // store owns the fetch, the three writes' ORDER (ADR 0075 needs the recency
    // map before `setSpaces`), and the rejection — so a retry and this mount effect
    // cannot drift into two different boot paths.
    //
    // `bootRunNonce` is the ONLY thing in the dependency list, and it is the
    // RETRY's whole path back into the app: the banner's button raises it, this
    // effect re-runs, and `bootSpacesLoaded` is written from the run's own outcome.
    // Nothing the run writes is in the list, so no run can re-arm itself — which is
    // the property the two rejected alternatives did not have (see the
    // `bootSpacesLoaded` declaration for both measurements).
    //
    // The `.catch` this replaces logged the reason and stopped. That was a
    // three-way silent failure: `Promise.all` is all-or-nothing so two arms that
    // resolved perfectly well were discarded and NONE of the four store writes ran;
    // `SpacesList` then rendered its EMPTY arm over a database that had Spaces in
    // it (its `views.length === 0` expression has no loading and no error term);
    // and the boot flag stayed at its unloaded value forever, so the first-run
    // onboarding effect below never fired either. `retryBoot` keeps `Promise.all` —
    // converting it to `Promise.allSettled` would let a half-populated store render
    // as if boot had succeeded, which is the same class of lie — and records
    // `describeIpcError(err)` in `useAppBoot.error` instead of swallowing it.
    // `BootErrorBanner` (mounted at this root) says so, and `SpacesList` renders
    // its error arm rather than its empty one.
    //
    // THE ONE PLACE `bootSpacesLoaded` IS WRITTEN, and it is written from the
    // run's own outcome rather than from a value the run also writes — the
    // distinction the declaration above argues for at length.
    //
    // THE OUTCOME IS THE RESOLVED BOOLEAN, and that is not a style choice.
    // `retryBoot` never rejects — it captures the rejection in order to record
    // `describeIpcError` — so an earlier `.then(onOk, onErr)` here had an
    // UNREACHABLE second arm: an `async` function that caught everything always
    // resolves, so a FAILED boot took `onOk` and wrote `bootSpacesLoaded = true`.
    // The onboarding gate below could not tell that from a real load, so on a
    // fresh install it read the unread Space list as `spacesCount === 0` and
    // auto-opened a wizard the person never asked for — the affirmative lie this
    // branch exists to remove, one layer up. The store now resolves the outcome
    // (`true` landed / `false` captured) and `src/store/appBoot.test.ts` pins it.
    //
    // There is deliberately no `.catch` any more: with a resolved boolean there is
    // no rejection to catch, and a store that ever DID rethrow would surface as a
    // failed mount effect rather than being silently read as a success.
    void useAppBoot
      .getState()
      .retryBoot()
      .then(setBootSpacesLoaded);
    //
    // (#85) The model catalog, for the surfaces that read model METADATA (the
    // subagent card's context %). Boot loads it once, through the store so the
    // sidebar and the settings page share one fetch rather than one each — and
    // so a provider refresh has a single place to replace it. ONLY on the first
    // run, for the same reason the retry must not re-arm it: the catalog's own
    // `loadModels()` early-returns once `loadedOk` is set, so this is belt-and-
    // braces rather than the mechanism, and a catalog re-read is not what a
    // person pressing Retry asked for.
    if (bootAttempted.current === false) {
      bootAttempted.current = true;
      void useModelCatalog.getState().loadModels();
    }
    // The Task badge map (spec D9): deliberately NOT a fourth `Promise.all` arm. A
    // rejection there would take `setHistorySessions` / `setSessionRecency` /
    // `setSpaces` down with it and land the sidebar empty, so this reads like the
    // model catalog below it — its own fetch, its own `.catch`, no shared fate.
    // No ordering constraint either: a late arrival paints a badge a tick later and
    // the Landing Session decision never reads it.
    //
    // The fetch lives in the store now (`refreshTaskNumbers`), because the launch
    // path reads the SAME map and the two must not each carry their own staleness
    // rule: a whole-map replace whose replies can land in either order needs one
    // owner for "which reply is still current". `refreshTaskNumbers` never rejects,
    // so the no-shared-fate property holds by construction, not by this call site
    // remembering to attach a `.catch`.
    void useSessions.getState().refreshTaskNumbers();
  }, [bootRunNonce]);

  // First-run onboarding trigger: once boot spaces AND settings have loaded
  // (and `main.tsx` armed auto-open), auto-open onboarding on a fresh install
  // (no spaces and no providers yet), and silently mark completed for existing
  // installs so they aren't interrupted.
  //
  // `bootSpacesLoaded === true` and NOT merely settled: a FAILED boot is `false`
  // here, and the guard's job is to keep a rejected `list_spaces` from being read
  // as "no spaces yet, so this is a fresh install". The failure is announced by
  // `BootErrorBanner` at this root instead of being converted into a wizard the
  // person did not ask for.
  useEffect(() => {
    if (bootSpacesLoaded !== true || !settingsLoaded || settings === null) return;
    const onboarding = useOnboarding.getState();
    if (!onboarding.autoOpenArmed || onboarding.completed || onboarding.open) {
      return;
    }
    if (spacesCount === 0 && settings.providers.length === 0) {
      onboarding.start(0);
    } else {
      onboarding.markCompleted();
    }
  }, [bootSpacesLoaded, settingsLoaded, settings, spacesCount]);

  // THE PRIMARY MODE APPLIES ONCE, at launch — not on every settings save.
  //
  // `appMode` does not persist `mode`, so every launch has always landed on
  // Spaces; this is what makes a Mail-first person actually see Mail. The
  // `useRef` is load-bearing: without it the effect re-runs on each `settings`
  // change, and a person browsing in Mail with Spaces as their primary would be
  // yanked out of Mail by any unrelated setting they touched — the same class of
  // surprise the immediate-save pattern must never produce.
  const launchModeApplied = useRef(false);
  useEffect(() => {
    if (launchModeApplied.current) return;
    // Wait for the real document: `settings === null` is the loading state, and
    // applying `"spaces"` from the fallback here would beat the fetch and make a
    // Mail-first launch impossible.
    if (!settingsLoaded || settings === null) return;
    launchModeApplied.current = true;
    // Only ever move someone who has NOT chosen yet — and the check is
    // `modeChosen`, NOT `mode !== "spaces"`. `mode` BEGINS as `"spaces"`, so a
    // Spaces click during the settings round trip leaves it unchanged and is
    // invisible to a value test: the first version of this effect used
    // `mode !== "spaces"` and silently undid exactly that click (Greptile's P2,
    // reproduced red before this flag existed). `setMode` records the choice,
    // `applyLaunchMode` does not, so a stored preference can never masquerade as
    // one the person just made.
    if (useAppMode.getState().modeChosen) return;
    const target = modeForLaunch(
      settings.primaryMode,
      settings.mailModeEnabled,
      settings.chatEnabled,
      settings.modeOrder,
    );
    if (useAppMode.getState().mode !== target) applyLaunchMode(target);
  }, [settingsLoaded, settings, applyLaunchMode]);

  // Turning Mail OFF while sitting in Mail moves you out of it.
  //
  // The user never SEES this happen — toggling the switch means `view ===
  // "settings"`, and the Mail segment simply disappears — but the store's `mode`
  // would otherwise still read `"mail"`, so closing Settings would render the
  // Mail pane with no button to leave it. `modeAfterSettingsChange` is a no-op
  // unless both conditions hold, so this cannot interfere with anything else.
  useEffect(() => {
    if (settings === null) return;
    const next = modeAfterSettingsChange(
      useAppMode.getState().mode,
      settings.primaryMode,
      settings.mailModeEnabled,
      settings.chatEnabled,
      settings.modeOrder,
    );
    // `applyLaunchMode`, not `setMode`: this move is the app cleaning up after a
    // switch the person made in Settings, not a mode they navigated to.
    if (next !== useAppMode.getState().mode) applyLaunchMode(next);
  }, [settings, applyLaunchMode]);

  // The active **Session**'s `cwd` (= its **Space**'s folder), read through the
  // ONE module that owns that derivation — `ChatStream`'s `spacePath` (the
  // picker catalogs) reads the same hook, so the Space the composer completes
  // against and the Space a relative External-open resolves against cannot
  // disagree.
  // This is `App`'s FIRST subscription to the SESSIONS store (the dialog flag
  // above is the separate `newSpaceDialogState` module, via
  // `useSyncExternalStore`), so `App` now re-renders when the session list or
  // the active session changes. Accepted deliberately — `applySessionUpdates`
  // rewrites `messages`, not the lists, so streaming does not re-render the app
  // shell — and do NOT "optimise" it with a memo wrapper: that would trade a
  // render that does not happen for a second store subscription, plus a
  // component that cannot see the context it exists to provide.
  //
  // This value is the TRANSCRIPT's folder. It is deliberately NOT the Task board's
  // Space: the board reads the Selected Space from the sessions store, since a board
  // is per-Space and survives a frame in which no Session is active (issue #185).
  useEffect(() => {
    if (pendingSettingsSection !== null) {
      setView("settings");
    }
  }, [pendingSettingsSection]);

  useEffect(() => {
    if (returnToWorkspaceNonce > 0) {
      setView("workspace");
    }
  }, [returnToWorkspaceNonce]);

  const spaceCwd = useActiveSpaceCwd();
  const selectMode = (next: "spaces" | "mail" | "chat") => {
    setMode(next);
    if (view === "settings") setView("workspace");
  };

  return (
    <div
      className={cn(
        "flex h-screen w-screen flex-col overflow-hidden bg-frame text-foreground",
        isMaximized ? "rounded-none" : "rounded-xl",
      )}
    >
      {/* Frameless window chrome (the window is `decorations: false` in
          tauri.conf.json, so this bar replaces the native titlebar).
          BROWSER-STYLE: the Space tabs live HERE (the window titlebar
          row — the reference screenshot's tabs-in-menubar look), NOT in
          the center column. The WHOLE bar is the drag region
          (`data-tauri-drag-region="deep"` on the container): Tauri's
          drag-region script honors a BARE attribute only on the element
          a mousedown lands on DIRECTLY — the bar's children (the logo
          segment, the tab spacer) would be dead zones. "deep" extends
          the region to the whole subtree, so the bar's empty areas drag
          the window (double-click maximizes / restores) while the inner
          buttons / tabs (interactive elements without the attribute)
          still block it and stay clickable. The left segment's width
          is the sidebar's width (the tabs start where the center column
          begins; the sidebar is permanent at `LEFT_PANE_WIDTH`, so this segment
          is that same constant and cannot drift).

          THE BAR HOLDS THE TABS AND THE WINDOW CONTROLS AND NOTHING ELSE. The
          app's own control — the Settings door — is NOT here: it moved into the
          Session list's command strip (whose old chrome-bar home is deleted), so the
          top-right corner belongs to the window manager alone and the strip is
          the app's one navigation surface. The pane collapse toggles that used to
          live here are retired with the panes' collapsed flags. In the settings
          view (the workspace unmounts) the segment is `flex-1` (full width — the
          old chrome-bar layout) and the tabs are dropped (D6: Settings is not a
          tab peer). There is no app control on this bar in EITHER arm. The Settings
          view's exit is the pressed **Settings** button in the Session list (and any
          Session row leaves the view too); the page carries no exit control of its
          own — its `Back` was retired as redundant, not replaced by this. */}
      <div
        data-tauri-drag-region="deep"
        className="flex h-9 shrink-0 items-center bg-frame pt-1 pr-2"
        data-testid="chrome-bar"
      >
        {view === "settings" || onboardingOpen ? (
          <div className="flex h-full flex-1 items-center pl-5">
            <FulcrumLogo className="h-4 w-4 text-foreground" />
          </div>
        ) : mode === "mail" ? (
          <>
            <div
              style={{ width: LEFT_PANE_WIDTH }}
              className="flex h-full shrink-0 items-center pl-5"
            >
              <FulcrumLogo className="h-4 w-4 text-foreground" />
            </div>
            <div
              data-testid="mail-chrome-header"
              className="flex h-full min-w-0 flex-1 items-center justify-between gap-2 px-2"
            >
              <span className="text-ui-sm font-medium text-foreground">
                Mail
              </span>
              <div className="flex items-center gap-1">
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  aria-label="Focus mail search"
                  onClick={() => {
                    const input = document.querySelector<HTMLInputElement>(
                      '[data-testid="mail-search-input"]',
                    );
                    input?.focus();
                  }}
                >
                  <Search className="size-3.5" />
                  Search
                </Button>
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  disabled={mailAccountCount === 0}
                  onClick={() => useMail.getState().openComposer()}
                >
                  <PenSquare className="size-3.5" />
                  Compose
                </Button>
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  disabled={!activeMailAccountId}
                  onClick={() => void useMail.getState().syncNow()}
                >
                  <RefreshCw className="size-3.5" />
                  Sync
                </Button>
              </div>
            </div>
          </>
        ) : mode === "chat" ? (
          // The Chat mode's chrome: the logo cell (the sidebar is permanent, so the
          // segment is that width in EVERY mode) and a label. NO action buttons, and
          // that is the design and not a gap — the Mail arm's three buttons drive a
          // search field, a composer and a sync, and Chat has none of those surfaces.
          // A `SpaceTabs` copy would be the third wrong option: a Chat session belongs
          // to no **Space**, so there is nothing to tab between here.
          <>
            <div
              style={{ width: LEFT_PANE_WIDTH }}
              className="flex h-full shrink-0 items-center pl-5"
            >
              <FulcrumLogo className="h-4 w-4 text-foreground" />
            </div>
            <div
              data-testid="chat-chrome-header"
              className="flex h-full min-w-0 flex-1 items-center gap-2 px-2"
            >
              <span className="text-ui-sm font-medium text-foreground">Chat</span>
            </div>
          </>
        ) : (
          <>
            <div
              style={{ width: LEFT_PANE_WIDTH }}
              className="flex h-full shrink-0 items-center pl-5"
            >
              <FulcrumLogo className="h-4 w-4 text-foreground" />
            </div>
            {/* No app control is here at all: the bar's only children are the logo
                segment, the tabs and `WindowControls`. The Settings door lives in the
                top-of-sidebar mode switcher pill, and the pane collapse toggles are
                retired entirely. */}
            <SpaceTabs />
          </>
        )}
        <SidePaneToggleButton visible={mode === "chat" || (mode === "spaces" && (view === "workspace" || view === "scratchpad"))} />
        <WindowControls />
      </div>
      {/* Why the last new-session attempt failed, when it failed. MOUNTED OUTSIDE
          the view ternary for the same reason the ⌘N chord is mounted at this root
          (`useAppShortcuts`) and for the same reason `SubagentModals` and the root
          `NewSpaceDialog` are: the surface that used to be the ONLY reader of
          `newSessionError` — the sidebar's `New Session` `+` button `title` —
          unmounted on the Settings page back when the pane lived inside the
          ternary, so a chord that works there could fail there in total silence.
          (Spec D2 has since hoisted the Session list out of that ternary, so the
          tooltip is reachable from Settings again — the banner stays, because a
          `title` needs a hover aimed at one small button and a chord has no
          button at all.) A strip in the column (not inside the content
          row) so it spans the window instead of squeezing a pane, and it needs no
          `SpaceCwdProvider`: it reads one store field and opens nothing. */}
      <NewSessionErrorBanner />
      {/* Why BOOT failed, and the way back — a sibling of the banner above, at the
          same root, for the reason recorded there (a surface that unmounts with the
          workspace cannot announce a failure that is present in every view). This
          one is worse than the new-session case: a rejected `listSpaces` empties the
          sidebar in EVERY view, and the sidebar itself is swappable
          (`SettingsSidebar` replaces `SpacesList` inside `LeftSidebarShell`), so the
          explanation cannot live in the thing it explains. It renders `null` while
          boot is healthy, so a launch that resolves gains no permanent element. */}
      <BootErrorBanner onRetry={requestBootRetry} />
      {/* The four `mail:*` event listeners, mounted OUTSIDE the mode/view ternary
          for the same reason `NewSessionErrorBanner` above, the ⌘N chord and
          `SubagentModals` are: the surface that used to own them
          (`MailWorkspace`) sits in the ternary's `mode === "mail"` arm, so a trip
          to Spaces or Settings unlistened all four and returning to Mail never
          re-subscribed — `loadedOnce` was already true, so nothing re-read either.
          A missed `mail:draft-ready` is never replayed, so an agent's prepared
          draft simply never opened. Renders `null`; needs no provider (it reads the
          mail store through `getState()` inside the callbacks). See the component's
          own header for why background delivery into those handlers is safe. */}
      <MailEventBridge />
      <div className="flex min-h-0 flex-1" data-testid="content-row">
        {/* The active **Space**'s folder for every **External open** of a
            relative path (ADR 0051), provided HERE rather than inside
            `ChatStream` because the surfaces that need it are NOT all inside
            the workspace view: the subagent transcript sheet
            (`SubagentDetailHost`) lives in the else-branch of the ternary below
            and `SubagentModals` is a sibling of that whole ternary, so only a
            provider OUTSIDE the ternary covers both — and while Settings is
            open the surfaces that remain (the overlay's cards) are still
            covered. A `Subagent session`'s Worker runs with `cwd =
            parent_cwd`, so the active Space is the right value for its
            transcript too. Without a provider `useSpaceCwd()` is `null` and
            `external_open` refuses a relative path — the safe direction, but a
            dead surface.

            ONE SURFACE DELIBERATELY OVERRIDES THIS: `ChatWorkspace` nests its own
            `SpaceCwdProvider` with the Chat tenant's `chat-workspace/` folder. A
            Chat Session runs in neither the selected Space nor any Space at all
            (ADR 0135 D1 — one tenant-wide folder, no Space registration), so the
            value provided here is the wrong base for its transcript's relative
            paths, and shadowing it is the fix. This provider stays outside the
            ternary for the subagent reasons above; the override belongs to the
            surface that knows its own folder. */}
        <SpaceCwdProvider cwd={spaceCwd}>
          {onboardingOpen ? (
            <OnboardingFlow onFinish={() => setView("workspace")} />
          ) : (
            <>
              {/* The Session list — PERMANENT (spec D2), hence mounted ABOVE the
              ternary rather than in its else-branch. It needs no provider of its
              own (`SpacesList` reads no `useSpaceCwd`; that hook's readers are
              `MessageBubble`, `OpenAnchor`, `ToolCallCard` and `SpaceCwd`), so
              its position inside `SpaceCwdProvider` is for shape only.

              TWO ACCEPTED FACTS, both on the record so neither reads as a bug:

              1. Its `SkillsDialog` / `AgentsDialog` / `DeleteSessionDialog` are
                 `fixed` Radix portals mounted INSIDE the pane, so they are now
                 reachable while Settings is open. That is the POINT of the
                 hoist, not a leak — the pane's commands do not stop existing
                 because a page is in front of the center column.

              2. THE ARITHMETIC: on the app's default window
                 (`tauri.conf.json` → `width: 800`) the Settings view now spends
                 260 (`LEFT_PANE_WIDTH`) + 268 (`SettingsPage`'s own section
                 `aside`) = 528px on navigation, leaving 272px for section
                 content. There is NO `min_inner_size` in `tauri.conf.json` and
                 no `set_min_inner_size` anywhere in `src-tauri/src/` (both
                 verified at planning time), so nothing stops a user taking that
                 further. A minimum window size is deliberately NOT part of this
                 change — it is a separate decision with frameless-window
                 implications on Windows/Linux.

              THE STRIP IS THE VIEW SWITCHER: the pane is told which view is up, so
              its **Settings**, **Tasks** and **Workflows** doors render pressed and
              toggle off, and it is handed the exit a **Session** row click takes. All
              four callbacks are the same `setView` the rest of this file already calls. */}
          <LeftSidebarShell
            mode={mode}
            currentView={view}
            primaryMode={primaryMode}
            modeOrder={settings?.modeOrder}
            mailEnabled={mailEnabled}
            chatEnabled={chatEnabled}
            spacesIndicator={modeIndicators.spaces}
            chatIndicator={modeIndicators.chat}
            mailIndicator={modeIndicators.mail}
            onSelectSpaces={() => selectMode("spaces")}
            onSelectMail={() => selectMode("mail")}
            // Leaving Settings is the callback's job (SettingsPage shadows mode arms).
            onSelectChat={() => selectMode("chat")}
            onToggleSettings={() =>
              setView((current) =>
                current === "settings" ? "workspace" : "settings",
              )
            }
          >
            {view === "settings" ? (
              <SettingsSidebar
                section={settingsSection}
                onSelectSection={setSettingsSection}
              />
            ) : mode === "mail" ? (
              <MailSidebar />
            ) : mode === "chat" ? (
              // Chat's history rail lives in the shared left sidebar shell under the
              // mode switcher, matching `MailSidebar` and `SpacesList` so Chat does
              // not render an empty left pane beside a second sidebar.
              <ChatSidebar onReturnToWorkspace={() => setView("workspace")} />
            ) : (
              <SpacesList
                embedded
                onOpenScratchpad={() => setView("scratchpad")}
                onOpenBoard={() => setView("board")}
                onOpenWorkflows={() => setView("workflows")}
                onReturnToWorkspace={() => setView("workspace")}
                currentView={view}
              />
            )}
          </LeftSidebarShell>
          {view === "settings" ? (
            <SettingsPage
              embedded
              section={settingsSection}
              onSelectSection={setSettingsSection}
              onReturnToWorkspace={() => setView("workspace")}
            />
          ) : mode === "mail" ? (
            <MailWorkspace />
          ) : mode === "chat" ? (
            // THE THIRD CLIENT MODE's content arm (ADR 0135). It takes NO props and
            // NO `chatEnabled` — this arm IS the gate, and the segment that can reach
            // it is already absent when the setting is off.
            //
            // ORDER IS A DECISION, AND IT IS PRECISE: this arm sits AFTER
            // `view === "settings"` and BEFORE the `view === "board"` /
            // `"workflows"` arms. So **mode outranks the coding doors but not
            // Settings**, and both halves are deliberate.
            //
            // outranks the doors — sitting in Chat with Tasks or Workflows pressed
            // renders Chat, exactly as it already renders Mail; a door that names a
            // coding-surface view has no business repainting the Chat column. The
            // `view` is NOT reset by the mode switch (it is `App` state, and the door
            // is still pressed when you come back to Spaces), so what hides the board
            // here is this arm's PRECEDENCE and nothing else. Do not "fix" it by
            // moving the arm below the view arms: that would let a coding view win
            // over the Client Mode the person is standing in.
            //
            // loses to Settings — and that is why `onSelectChat` resets the view
            // rather than relying on precedence the way it relies on this arm for the
            // doors. Settings is a full-width overlay, not a coding door: it is
            // rendered instead of the whole content column, and it is the one thing a
            // person expects a mode click to leave. `App.chat.test.tsx` pins both
            // halves — the door case and the Settings case — because the asymmetry
            // between them is the decision, and a comment that claimed one rule for
            // both would have been the trap that made `onSelectChat` forget the reset.
            <ChatWorkspace />
          ) : view === "board" ? (
            // The Task board, in place of the chat column AND the Side pane (spec
            // §3: the board replaces the right pane). It unmounts NEITHER pane:
            // the Session list sits above this ternary now, so its own `Tasks`
            // door stays on screen and IS the board's exit (toggled off, or left
            // by any Session row) — the board carries no exit control of its own.
            // The board takes NO Space prop (issue #185): it reads the **Selected
            // Space** from the sessions store itself — the field the Session list and
            // the tab strip already read — because a Task board is per-Space and a
            // per-Session projection cannot be its key. The hook above is therefore
            // only what `SpaceCwdProvider` consumes: the folder the TRANSCRIPT resolves
            // relative paths against, deliberately not this board's Space, and `null`
            // whenever no Session is active.
            // `onReturnToWorkspace` is what makes a card's sessions reachable. The
            // board renders IN PLACE OF `ChatStream`, so `openSession` alone selects a
            // Session in the store and leaves its transcript behind this section — the
            // click reads as a visible nothing. The board is handed the SAME
            // `setView("workspace")` a Session row and the `Tasks` door already use; it
            // owns no view of its own (ADR 0095), so it is told rather than wired.
            // `onOpenWorkflows` is the board's `Configure` door: the stage fields are
            // edited in the canvas's settings panel now, so the door NAVIGATES here
            // rather than mounting anything, and it is the same `setView("workflows")`
            // the `Workflows` door in `SpacesList` is handed one arm above.
            <TasksBoard
              onReturnToWorkspace={() => setView("workspace")}
              onOpenWorkflows={() => setView("workflows")}
            />
          ) : view === "scratchpad" ? (
            <ScratchpadWorkspace onPromotedToSession={() => setView("workspace")} />
          ) : view === "workflows" ? (
            // The **Workflows** canvas — the graph the same per-Space column set
            // forms — in place of the chat column AND the Side pane, exactly as the
            // board arm above does. It takes NO Space prop for the identical reason
            // the board takes none (issue #185): a workflow is per-**Space**, and a
            // per-Session projection cannot key a per-Space view; the canvas reads
            // `activeSpacePath` and loads `store/tasks` itself, because that store's
            // `load` had one call site before it (the board) and a canvas that only
            // read the slice would draw an empty graph on a Space whose board was
            // never mounted.
            //
            // NO `onReturnToWorkspace` here, and that is not an oversight. The board
            // needs that callback because a card's Session chip is a route TO a
            // transcript this arm is hiding. The canvas has no such control: it is an
            // EDITOR now (ADR 0120), and what a node click opens is the node's
            // settings in the panel beside the graph — never a Session. Its two exits
            // are the pane's, which the pane already owns for every view
            // (ADR 0094/0095), so handing this arm a view callback would be an
            // optional prop no call site inside it passes. Note what this arm DOES
            // mount: the panel's writes go through `store/tasks`, so this view mutates
            // the same slice the board renders — `<WorkflowsCanvas />` takes no props
            // because it needs none, not because it is inert.
            <WorkflowsCanvas />
          ) : (
            <>
              {/* The center column: either the main session's chat or the
                  selected subagent's full workspace view, leaving `SidePane`
                  and `SpacesList` uncovered. */}
              <div className="flex min-w-0 flex-1 flex-col">
                {!hasSelectedSubagent && <ChatStream />}
                <SubagentDetailHost />
              </div>
              <SidePane />
            </>
          )}
            </>
          )}
          {/* The child-gate overlay host: the half of every child's gates that
              the transcript structurally cannot render — every `confirm`/
              `password` `Dialog`, and the `ask`/permission of a child whose
              parent is NOT the active session (the active parent's half renders
              inline in `ChatStream`'s transcript). A SIBLING of the whole
              settings ternary, not a child of `SidePane`/`SubagentDetailHost`:
              those live in the else-branch and render NOTHING while Settings is
              open, which would strand the gates it owns. A `fixed` overlay, so
              its position in this flex row does not affect layout.
              `sheetMounted` is the one fact that split gives it: the sheet above
              unmounts with this ternary while the overlay does not, so the
              overlay is told which view is up instead of inferring it from the
              sheet's selection store (which survives the transition, so the
              user's open transcript survives it too).

              THE VALUE STAYS `view === "workspace"` — the plan for this view said
              `view !== "settings"`, and that is WRONG. `SubagentDetailHost` above is
              the sheet's ONLY render site and it lives in the else-branch, so the
              `"board"` arm unmounts the sheet exactly as Settings does. The prop's
              meaning is "the SHEET is mounted", which for `"board"` is FALSE: passing
              `view !== "settings"` would report a sheet that is not painted, and the
              overlay would slide 480px left and cap its width for a phantom sheet —
              reintroducing on a new view the exact defect the prop was introduced to
              stop. Measured, not reasoned: with `view !== "settings"` the rendered
              panel carries `right-[480px]` over the board, and
              `App.test.tsx`'s "the gate panel does NOT dodge a sheet the board view
              unmounted" case goes red on it.

              THE `"workflows"` ARM SITS ON THE SAME SIDE, and `=== "workspace"` is what
              keeps it there for free. The new arm is a fourth one that renders neither
              `ChatStream` nor `SubagentDetailHost`, so any spelling of this prop that
              reads as "not Settings" would be wrong for the canvas exactly as it is
              wrong for the board — the equality form needs no edit when a fifth view
              arrives, which is the property worth keeping. */}
          <SubagentModals
            sheetMounted={mode === "spaces" && view === "workspace" && !onboardingOpen}
          />
          {/* The Open Space dialog — the ONE render site in the app (the
              sidebar's copy is gone, and the tab strip never had one). A SIBLING
              of the whole settings ternary for exactly the reason
              `SubagentModals` above states: the else-branch renders NOTHING
              while Settings is open, so a dialog mounted in there would be
              raiseable-but-invisible on that page — the flag flips and nothing
              paints. (That is why the root mount survives spec D2 hoisting the
              sidebar out of the ternary: the rule was never about the sidebar's
              width, it is about the dialog not belonging to any view.) A `fixed`
              Radix modal, so its position in this flex row does not affect
              layout. */}
          {newSpaceDialogOpen && (
            <NewSpaceDialog onClose={() => setNewSpaceDialogOpen(false)} />
          )}
        </SpaceCwdProvider>
      </div>
    </div>
  );
}

export default App;
