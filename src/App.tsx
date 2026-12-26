import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { Bot } from "lucide-react";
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
import { discardSessionMessages, useSessions } from "./store/sessions";
import { useSettings } from "./store/settings";
import { useOnboarding } from "./store/onboarding";
import { useAppMode } from "./store/appMode";
import { useMailAi } from "./store/mailAi";
import { useAppBoot } from "./store/appBoot";
import { useModelCatalog } from "./store/modelCatalog";
import { usePermissions } from "./store/permissions";
import { useInteractive } from "./store/interactive";
import { evictableClosedIds, useSubagents } from "./store/subagents";
import { flushSubagentQueuedPrompts } from "./store/subagentFollowUp";
import LeftSidebarShell from "./components/LeftSidebarShell";
import { FulcrumLogo } from "./components/FulcrumLogo";
import MailSidebar from "./components/mail/MailSidebar";
import MailEventBridge from "./components/mail/MailEventBridge";
import MailWorkspace from "./components/mail/MailWorkspace";
import WindowControls from "./components/WindowControls";
import { SubagentModals } from "./components/SubagentModals";
import SettingsPage, {
  type HighlightedSetting,
} from "./components/settings/SettingsPage";
import SettingsSidebar, {
  type SettingsSection,
} from "./components/settings/SettingsSidebar";
import { getAppInfo } from "./lib/version";
import OnboardingFlow from "./components/onboarding/OnboardingFlow";
import { cn } from "./components/lib/utils";
import type { AppView } from "./lib/appView";
import { useAttentionAlert } from "./hooks/useAttentionAlert";
import { useAttentionAlertClick } from "./hooks/useAttentionAlertClick";
import { useAttentionAlertSound } from "./hooks/useAttentionAlertSound";
import { useMailNewMailAlert } from "./hooks/useMailNewMailAlert";
import { useAppShortcuts } from "./hooks/useAppShortcuts";
import {
  getAutoCheck,
  startAutoUpdateCheck,
  subscribe as subscribeUpdateStore,
} from "./lib/updateStore";
import BootErrorBanner from "./components/BootErrorBanner";
import { useActiveSpaceCwd } from "./hooks/useActiveSpaceCwd";
import { useSessionTitleRecovery } from "./hooks/useSessionTitleRecovery";
import { useWindowMaximized } from "./hooks/useWindowMaximized";
import { SpaceCwdProvider } from "./components/SpaceCwd";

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
  // listener below — mounted with the app, not with the workspace, which the
  // Settings view UNMOUNTS.
  useAttentionAlertSound();

  // NEW MAIL: the cue and the banner. App-scoped for the same reason as the two
  // hooks above — mail arrives while the person is in Settings or on another
  // mode, and a listener inside the mail view would miss most of it, which is the
  // whole case an alert exists for. Shares the Attention alert's mute switch, so
  // one toggle governs both rather than two that can disagree.
  useMailNewMailAlert();

  // The ⌘J chord (the Mail Assistant sidecar). App-scoped for the reason the
  // two hooks above are: the pane that used to own this listener unmounts while
  // the Settings page is open, so a chord declared there did not exist there.
  useAppShortcuts();

  // Title recovery (#143): re-read the stored rows when the window regains
  // focus, so a `session-titled` push that was dropped cannot strand a live
  // Session's label until restart. App-scoped like the two hooks above — the
  // row it fixes is visible while the Settings page is open (the workspace is
  // unmounted there), so a hook mounted with the workspace would not exist
  // exactly when the stale label is on screen.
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
    // The Mail Assistant's live transcript rides this same batch: a Mail Session
    // IS an agent session (ADR 0132), so its `session-update` frames land in
    // `store/sessions.messages` exactly like any other, and
    // `MailSessionSidecar` merges them with the resumed history it holds.
    const batchedSessionUpdate = createBatchedSessionUpdate(
      (items) => useSessions.getState().applySessionUpdates(items),
      (fn) => requestAnimationFrame(fn),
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
    // A crashed CHILD leaves the session list too. `subagent-closed`
    // is the only frame that normally ends a child, and a crash never emits it
    // (`handle_crash` removes no live entry and emits no closing frame), so
    // without this the entry stayed `status: "running"`. `markStalled` is a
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
          // the store test forbids.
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
        // `useSubagents` (so clicking a finished subagent shows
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

  // THE CONTENT-AREA VIEW. Two arms and an implicit `else`: the Settings page,
  // and the Mail pane.
  //
  // `useState` is annotated with the IMPORTED union (widened with `null`) rather
  // than left to inference, and that is the whole reason `lib/appView.ts` survives
  // the cut: an inferred `useState("settings")` types the state as the literal
  // `"settings"`, which makes the `view === "settings"` test below vacuously true
  // and a future second view a silent widening. The annotation is what keeps the
  // comparison checkable.
  //
  // THE INITIAL VALUE IS `null`, AND `null` IS NOT A THIRD VIEW. `AppView` has one
  // member (`"settings"`), so the state is "either the Settings page or nothing",
  // and NOTHING is the mail pane — the `else` of the ternary. It starts at `null`
  // because Mail is the app: launching into a full-width Settings page would put a
  // navigation page in front of the only mode that exists, and there would be no
  // gesture that opened it deliberately.
  //
  // The board / workflows / scratchpad / workspace arms that used to sit in this
  // ternary went with the Spaces and Chat modes; a per-Space transcript column has
  // no producer left (`store/sessions` no longer loads history at boot), so the
  // pane that rendered it went too.
  //
  // WHY MAIL STAYS THE `else` RATHER THAN BECOMING AN EXPLICIT ARM: naming it
  // would make the union exhaustive-checkable, which is the only gain, and it
  // would cost the property that makes a widened union survivable at all — with
  // an explicit Mail arm, an unknown value renders NOTHING instead of the mail
  // pane, so a widening becomes a blank window rather than a familiar-looking
  // screen.
  const [view, setView] = useState<AppView | null>(null);
  const [settingsSection, setSettingsSection] =
    useState<SettingsSection>("general");
  const [platform, setPlatform] = useState<string | null>(null);
  const [highlightedSetting, setHighlightedSetting] =
    useState<HighlightedSetting | null>(null);

  useEffect(() => {
    void getAppInfo()
      .then((info) => setPlatform(info.platform))
      .catch(() => setPlatform(null));
  }, []);

  const handleJumpToSetting = (
    targetSection: SettingsSection,
    settingId: string,
  ) => {
    setSettingsSection(targetSection);
    setHighlightedSetting((prev) => ({
      id: settingId,
      nonce: (prev?.nonce ?? 0) + 1,
    }));
  };
  // The Attention-alert CLICK listener (ADR 0038/0039's client half). It takes
  // no view setter — a `mail:<accountId>:<threadId>` click returns to the mail
  // workspace via `useAppMode.requestReturnToWorkspace()`, switches account if
  // needed, and selects the thread; see the hook's own header.
  useAttentionAlertClick();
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
  // WHY THE THIRD VALUE. A rejected boot STILL does not fire onboarding —
  // opening a wizard over a failed `list_sessions` would decide "fresh install"
  // from an answer that never arrived — but it now says so out loud through
  // `BootErrorBanner`.
  const [bootLoaded, setBootLoaded] = useState<boolean | null>(null);
  /** Rises by one for every boot run the user asked for, so the mount-once effect
   *  below can be re-run WITHOUT watching a value that run itself writes. */
  const [bootRunNonce, setBootRunNonce] = useState(0);
  /** The RETRY's entry point, handed to `BootErrorBanner` below.
   *
   *  A PROP and not a store action on purpose. `retryBoot` in the store owns the
   *  fetch and its own failure; what only `App` can own is the LOCAL flag that
   *  gates onboarding, and a store action cannot raise another component's state.
   */
  const requestBootRetry = () => {
    setBootRunNonce((n) => n + 1);
  };
  const onboardingOpen = useOnboarding((s) => s.open);
  const pendingSettingsSection = useAppMode((s) => s.pendingSettingsSection);
  const returnToWorkspaceNonce = useAppMode((s) => s.returnToWorkspaceNonce);
  const settings = useSettings((s) => s.settings);
  const settingsLoaded = useSettings((s) => s.loaded);

  // The ONE-SHOT boot flag, a `useRef` rather than state because nothing renders
  // from it. It exists because the effect below re-runs on a RETRY, so the model
  // catalog fetch — not a `Promise.all` arm, and not something a person pressing
  // Retry asked for — needs its own gate.
  const bootAttempted = useRef(false);
  useEffect(() => {
    // THE TRIO MOVED INTO THE STORE (`store/appBoot.retryBoot`), and the reason is
    // the retry: an error line whose way out lives inside a component can only be
    // driven by mounting that component, and `App` mounts the whole window.
    //
    // `bootRunNonce` is the ONLY thing in the dependency list, and it is the
    // RETRY's whole path back into the app: the banner's button raises it, this
    // effect re-runs, and `bootLoaded` is written from the run's own outcome.
    // Nothing the run writes is in the list, so no run can re-arm itself.
    //
    // THE OUTCOME IS THE RESOLVED BOOLEAN, and that is not a style choice.
    // `retryBoot` never rejects — it captures the rejection in order to record
    // `describeIpcError` — so an earlier `.then(onOk, onErr)` here had an
    // UNREACHABLE second arm: an `async` function that caught everything always
    // resolves, so a FAILED boot took `onOk` and wrote `bootLoaded = true`. The
    // onboarding gate below could not tell that from a real load.
    //
    // There is deliberately no `.catch` any more: with a resolved boolean there is
    // no rejection to catch.
    void useAppBoot.getState().retryBoot().then(setBootLoaded);
    // (#85) The model catalog, for the surfaces that read model METADATA. Boot
    // loads it once, through the store so the settings page and the Mail AI bar
    // share one fetch rather than one each. ONLY on the first run, for the reason
    // the retry must not re-arm it.
    if (bootAttempted.current === false) {
      bootAttempted.current = true;
      void useModelCatalog.getState().loadModels();
    }
  }, [bootRunNonce]);

  // First-run onboarding trigger: once boot AND settings have loaded (and
  // `main.tsx` armed auto-open), auto-open onboarding on a fresh install (no
  // providers yet), and silently mark completed for existing installs so they
  // aren't interrupted.
  //
  // `bootLoaded === true` and NOT merely settled: a FAILED boot is `false` here,
  // and the guard's job is to keep a rejected boot from being read as "nothing
  // configured yet, so this is a fresh install".
  useEffect(() => {
    if (bootLoaded !== true || !settingsLoaded || settings === null) return;
    const onboarding = useOnboarding.getState();
    if (!onboarding.autoOpenArmed || onboarding.completed || onboarding.open) {
      return;
    }
    if (settings.providers.length === 0) {
      onboarding.start(0);
    } else {
      onboarding.markCompleted();
    }
  }, [bootLoaded, settingsLoaded, settings]);

  // The two "leave this overlay" signals. `pendingSettingsSection` is the
  // request-a-section door (a Mail sidebar link asks for Settings → Email);
  // `returnToWorkspaceNonce` is the OLDER of the two and its name is a fossil —
  // it used to mean "back to the coding workspace", and with that pane gone it
  // means "back to the mail pane". Both keep their shape because both are STORE
  // state with their own tests, and collapsing them would be a change of
  // contract, not of spelling.
  //
  // `null` is the mail pane. It is not a third view: the union has one member and
  // `null` is the absence of one — see the `view` declaration above.
  //
  // THESE ARE `"settings"`, NOT `null`, AND THE ASYMMETRY IS THE POINT.
  // `requestSettingsSection` asks for the Settings page, so it opens it;
  // `requestReturnToWorkspace` asks to leave it, so it returns to the mail pane.
  // Writing `setView(null)` in the first effect would make the door a no-op on the
  // very view the app already starts in — a signal that fires and changes nothing,
  // which is the "looks configured, does nothing" shape this file's own comments
  // keep refusing.
  useEffect(() => {
    if (pendingSettingsSection !== null) {
      setView("settings");
    }
  }, [pendingSettingsSection]);

  useEffect(() => {
    if (returnToWorkspaceNonce > 0) {
      setView(null);
    }
  }, [returnToWorkspaceNonce]);

  // The active Session's `cwd`, read through the ONE module that owns that
  // derivation. It is the TRANSCRIPT's folder — the base every relative
  // External-open resolves against — and a Mail Session's own cwd is the
  // tenant's (ADR 0132), which is exactly why this is the Session's row and not
  // a mode-wide constant.
  const spaceCwd = useActiveSpaceCwd();
  const mailSidecarOpen = useAppMode((s) => s.mailSidecarOpen);
  const toggleMailSidecar = useAppMode((s) => s.toggleMailSidecar);
  const activeMailSessionId = useMailAi((s) => s.activeMailSessionId);
  const mailAssistantWorking = useSessions((s) =>
    activeMailSessionId ? Boolean(s.inTurn[activeMailSessionId]) : false,
  );

  return (
    <div
      className={cn(
        "flex h-screen w-screen flex-col overflow-hidden bg-frame text-foreground",
        isMaximized ? "rounded-none" : "rounded-xl",
      )}
    >
      {/* Frameless window chrome (the window is `decorations: false` in
          tauri.conf.json, so this bar replaces the native titlebar).
          BROWSER-STYLE: the WHOLE bar is the drag region
          (`data-tauri-drag-region="deep"` on the container): Tauri's
          drag-region script honors a BARE attribute only on the element
          a mousedown lands on DIRECTLY — the bar's children (the logo
          segment, the action buttons) would be dead zones. "deep" extends
          the region to the whole subtree, so the bar's empty areas drag
          the window (double-click maximizes / restores) while the inner
          buttons (interactive elements without the attribute) still block
          it and stay clickable. The left segment's width is the sidebar's
          width (`LEFT_PANE_WIDTH`, the sidebar is permanent).

          THE BAR HOLDS THE MAIL ACTIONS AND THE WINDOW CONTROLS. The mode
          switcher's segments are gone with the modes, and the Settings door
          moved into `LeftSidebarShell`'s strip. */}
      <div
        data-tauri-drag-region="deep"
        className="flex h-9 shrink-0 items-center bg-frame pt-1 pr-2"
        data-testid="chrome-bar"
      >
        {onboardingOpen ? (
          <div className="flex h-full flex-1 items-center pl-5">
            <FulcrumLogo className="h-4 w-4 text-foreground" />
          </div>
        ) : (
          <>
            <div className="flex h-full shrink-0 items-center pl-5">
              <FulcrumLogo className="h-4 w-4 text-foreground" />
            </div>
            {/* THE MAIL ACTIONS LEFT THIS BAR.
                It held the word "Mail", Search, Compose, and Sync. All four are
                gone: the logo beside it already says what the app is, Compose
                lives in the sidebar where the primary action belongs, and Sync
                now sits beside it there rather than being a fourth thing to look
                for up here. What remains in this bar is the logo, the mode
                switcher's row below it, the side-pane toggle and the window
                controls. */}
            <div data-testid="mail-chrome-header" className="min-w-0 flex-1" />
            {view === null ? (
              <button
                type="button"
                data-testid="mail-assistant-toggle"
                aria-label={
                  mailSidecarOpen ? "Close Mail Assistant" : "Open Mail Assistant"
                }
                aria-pressed={mailSidecarOpen}
                title="Mail Assistant (⌘J)"
                onClick={toggleMailSidecar}
                className={cn(
                  "relative mr-1 flex h-7 w-7 shrink-0 cursor-pointer items-center justify-center rounded-md transition-colors",
                  mailSidecarOpen
                    ? "bg-m3-tertiary-container text-m3-on-tertiary-container"
                    : "text-foreground-subtle hover:bg-surface-hover hover:text-foreground",
                )}
              >
                <Bot className="size-4" />
                {mailAssistantWorking ? (
                  <span
                    aria-hidden="true"
                    className="absolute right-1 top-1 size-1.5 rounded-full bg-primary"
                  />
                ) : null}
              </button>
            ) : null}
          </>
        )}
        <WindowControls />
      </div>
      {/* Why BOOT failed, and the way back — a sibling of the banner above, at the
          same root, for the reason recorded there (a surface that unmounts with the
          workspace cannot announce a failure that is present in every view). It
          renders `null` while boot is healthy, so a launch that resolves gains no
          permanent element. */}
      <BootErrorBanner onRetry={requestBootRetry} />
      {/* The four `mail:*` event listeners, mounted OUTSIDE the view ternary
          for the same reason `BootErrorBanner` above is: the surface that
          used to own them (`MailWorkspace`) sits in the ternary's else-branch,
          so a trip to Settings unlistened all four and returning to Mail never
          re-subscribed — `loadedOnce` was already true, so nothing re-read
          either. A missed `mail:draft-ready` is never replayed, so an agent's
          prepared draft simply never opened. Renders `null`; needs no provider
          (it reads the mail store through `getState()` inside the callbacks). */}
      <MailEventBridge />
      <div className="flex min-h-0 flex-1" data-testid="content-row">
        {/* The active Session's folder for every **External open** of a
            relative path (ADR 0051), provided HERE rather than inside a pane
            because the surfaces that need it are NOT all inside the mail pane:
            the subagent transcript sheet (`SubagentDetailHost`) lives in the
            else-branch and `SubagentModals` is a sibling of that whole ternary,
            so only a provider OUTSIDE the ternary covers both — and while
            Settings is open the surfaces that remain (the overlay's cards) are
            still covered. Without a provider `useSpaceCwd()` is `null` and
            `external_open` refuses a relative path — the safe direction, but a
            dead surface. */}
        <SpaceCwdProvider cwd={spaceCwd}>
          {onboardingOpen ? (
            <OnboardingFlow onFinish={() => setView(null)} />
          ) : (
            <>
              {/* The permanent left pane: the Settings strip plus the Settings
                  sidebar or the Mail sidebar. PERMANENT (spec D2), hence mounted
                  ABOVE the ternary rather than in its else-branch. */}
              <LeftSidebarShell
                currentView={view}
                onToggleSettings={() =>
                  setView((current) => (current === null ? "settings" : null))
                }
              >
                {view === "settings" ? (
                  <SettingsSidebar
                    section={settingsSection}
                    onSelectSection={setSettingsSection}
                    platform={platform}
                    onJumpToSetting={handleJumpToSetting}
                  />
                ) : (
                  <MailSidebar />
                )}
              </LeftSidebarShell>
              {view === "settings" ? (
                <SettingsPage
                  embedded
                  section={settingsSection}
                  onSelectSection={setSettingsSection}
                  platform={platform}
                  highlightedSetting={highlightedSetting}
                  onReturnToWorkspace={() => setView(null)}
                />
              ) : (
                <MailWorkspace />
              )}
            </>
          )}
          {/* The child-gate overlay host: the half of every child's gates that
              the transcript structurally cannot render. A SIBLING of the whole
              settings ternary, not a child of `SidePane`/`SubagentDetailHost`:
              those live in the else-branch and render NOTHING while Settings is
              open, which would strand the gates it owns. A `fixed` overlay, so
              its position in this flex row does not affect layout.
              `sheetMounted` is the one fact that split gives it: the sheet above
              unmounts with this ternary while the overlay does not. */}
          <SubagentModals
            sheetMounted={view !== "settings" && !onboardingOpen}
          />
        </SpaceCwdProvider>
      </div>
    </div>
  );
}

export default App;
