import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import App from "./App";
import { useAppMode } from "./store/appMode";
import { useSettings } from "./store/settings";
import { makeSettings } from "./test/fixtures/settings";
import { resetStores } from "./test/resetStores";
import { setAttentionFocusRequest } from "./lib/attentionFocusSignal";

vi.mock("./lib/tauri", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("./lib/tauri");
  const { makeSettings } = await import("./test/fixtures/settings");
  const ok = <T,>(value: T) => vi.fn().mockResolvedValue(value);
  return {
    ...actual,
    listSessions: ok([]),
    listSpaces: ok([]),
    sessionRecency: ok([]),
    listSkills: ok([]),
    listAgentDefinitionsForSpace: ok([]),
    listAgentDefinitionReports: ok([]),
    listSpaceListing: ok({ entries: [], truncated: false }),
    listCompletionEntries: ok({ entries: [], truncated: false }),
    listModels: ok([]),
    listKnownProviders: ok([]),
    listTools: ok([]),
    getSettings: ok(makeSettings()),
    saveSettings: ok(undefined),
    loadHistory: ok({ rows: [], hasMore: false, todos: null }),
    getBoard: ok([]),
    getBoardStrict: ok(false),
    setBoardStrict: ok(false),
    getAutoGuards: ok({ maxSteps: null, ceilingUsd: null }),
    setAutoGuards: ok({ maxSteps: null, ceilingUsd: null }),
    listenSessionUpdate: ok(() => {}),
    listenSessionClosed: ok(() => {}),
    listenSessionStalled: ok(() => {}),
    listenSessionTitled: ok(() => {}),
    listenPermissionRequest: ok(() => {}),
    listenInteractiveRequest: ok(() => {}),
    listenInteractiveRequestClose: ok(() => {}),
    listenInteractiveEvent: ok(() => {}),
    listenSubagentSessionStarted: ok(() => {}),
    listenSubagentClosed: ok(() => {}),
    listenAttentionAlertClicked: ok(() => {}),
    // ADR 0133's cue listener, mounted at the `App` root: it needs a mock in the SAME commit that mounts it (AGENTS.md's rule — an un-mocked `listen*` runs a real `listen()` in jsdom, and `vitest run` exits non-zero on the unhandled rejection while every test still reports as passed).
    listenAttentionAlertSound: ok(() => {}),
    raiseAttentionWindow: ok(undefined),
    listenWindowState: ok(() => {}),
    attentionArm: ok(undefined),
    attentionDisarm: ok(undefined),
    externalOpen: ok(undefined),
    mailListAccounts: ok([]),
    mailListIdentities: ok([]),
    mailGetSettings: ok({
      undoSendSecs: 8,
      translationModel: null,
      syncDays: 90,
      maxBootstrapThreads: 500,
      blobCacheMb: 256,
    }),
    mailListMailboxes: ok([]),
    mailListThreads: ok([]),
    mailGetThread: ok(null),
    mailSearch: ok([]),
    mailMutateMessages: ok(undefined),
    mailSaveDraft: ok({ draftEmailId: "d1", threadId: "t1" }),
    mailQueueSend: ok(null),
    mailCancelSend: ok(true),
    mailListOutbox: ok([]),
    mailListSnoozes: ok([]),
    mailSnoozeThread: ok(null),
    mailUnsnoozeThread: ok(undefined),
    mailSyncNow: ok(undefined),
    mailDownloadAttachment: ok({ filePath: "/tmp/a", bytes: [] }),
    listenMailSyncUpdated: ok(() => {}),
    listenMailAccountStatus: ok(() => {}),
    listenMailOutboxUpdated: ok(() => {}),
    listenMailDraftReady: ok(() => {}),
    // `useMailNewMailAlert`, mounted at the `App` root beside `MailEventBridge`.
    // Same rule as the four above: this factory spreads `importActual`, so an
    // un-mocked `listen*` reaches the REAL `listen()` and prints an unhandled
    // rejection per test here. The hook's own test file mocks `../lib/tauri` by
    // ITS module path, which does not cover this one.
    listenMailNewMail: ok(() => {}),
    getWindowState: ok({
      isTiled: false,
      isMaximized: false,
      isFullscreen: false,
      native: false,
    }),
  };
});

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    minimize: vi.fn(),
    toggleMaximize: vi.fn(),
    close: vi.fn(),
    isMaximized: vi.fn().mockResolvedValue(false),
    isFullscreen: vi.fn().mockResolvedValue(false),
    onResized: vi.fn().mockResolvedValue(() => {}),
    onMoved: vi.fn().mockResolvedValue(() => {}),
    outerPosition: vi.fn().mockResolvedValue({ x: 0, y: 0 }),
    outerSize: vi.fn().mockResolvedValue({ width: 800, height: 600 }),
  }),
  currentMonitor: vi.fn().mockResolvedValue(null),
}));

import {
  listenMailAccountStatus,
  listenMailDraftReady,
  listenMailOutboxUpdated,
  listenMailSyncUpdated,
  mailGetThread,
  mailListAccounts,
  mailListMailboxes,
  mailListThreads,
} from "./lib/tauri";

/** The four unlisten functions the boot-registered mail listeners hand back, so
 *  the round-trip case below can assert they are NEVER called. */
const mailUnlistens = {
  sync: vi.fn(),
  accountStatus: vi.fn(),
  outbox: vi.fn(),
  draftReady: vi.fn(),
};

beforeEach(() => {
  vi.clearAllMocks();
  resetStores();
  setAttentionFocusRequest(null);
  // `vi.clearAllMocks()` clears CALLS, not implementations, so a
  // `mockResolvedValue` a case sets would otherwise leak into the next case in
  // this file. These four are the ones the round-trip case overrides; each is put
  // back to exactly what the mock factory gave it.
  vi.mocked(mailListAccounts).mockResolvedValue([]);
  vi.mocked(mailListMailboxes).mockResolvedValue([]);
  vi.mocked(mailListThreads).mockResolvedValue([]);
  vi.mocked(mailGetThread).mockResolvedValue(null);
  vi.mocked(listenMailSyncUpdated).mockResolvedValue(mailUnlistens.sync);
  vi.mocked(listenMailAccountStatus).mockResolvedValue(
    mailUnlistens.accountStatus,
  );
  vi.mocked(listenMailOutboxUpdated).mockResolvedValue(mailUnlistens.outbox);
  vi.mocked(listenMailDraftReady).mockResolvedValue(mailUnlistens.draftReady);
});

afterEach(() => {
  cleanup();
});

async function renderBootedApp() {
  render(<App />);
  await act(async () => {
    await Promise.resolve();
  });
}

/** Boot with a SEEDED settings document.
 *
 *  `App` never fetches the document itself: `useSettingsDocument` (the only
 *  fetcher) is mounted by `SettingsPage` and `OnboardingFlow`, and the boot seed
 *  is `main.tsx`'s `loadAndApplySettings()`, which a `render(<App />)` test never
 *  runs. So writing the `getSettings` mock leaves the store `null` and `App`
 *  renders from its loading fallbacks. Anything that needs a REAL setting in
 *  force has to put it in the store. */
async function bootWithSettings(
  overrides: Parameters<typeof makeSettings>[0] = {},
): Promise<void> {
  useSettings.getState().setSettings(makeSettings(overrides));
  await renderBootedApp();
}

describe("App — the mail client (the only mode)", () => {
  // THE MODE SWITCHER IS GONE. `AppMode` has one member and `App` opens in Mail,
  // so the two cases this file used to lead with — "click Mail to enter it" and
  // "click Spaces to leave it" — have no control to click any more. What SURVIVES
  // is the half they were really about: the four `mail:*` listeners live in
  // `MailEventBridge`, mounted at `App`'s root OUTSIDE the view ternary, so a trip
  // to Settings must not unlist them.
  const bootWithMail = () => bootWithSettings({ mailModeEnabled: true });

  it("delivers a mail:sync-updated that arrives while Mail is UNMOUNTED, and the thread list shows it after the round trip", async () => {
    // THE ROUND TRIP THE FINDING DESCRIBES. The four listeners used to be owned by
    // `MailWorkspace`, so this exact sequence — enter Mail, leave to Spaces, a sync
    // lands, come back — lost the event permanently: the teardown had unlistened,
    // and `loadedOnce` was already true so nothing re-read. The bridge now holds
    // the registration for the app's lifetime and the workspace re-reads on remount.
    vi.mocked(mailListAccounts).mockResolvedValue([
      {
        id: "acc_1",
        provider: "fastmailJmap",
        authKind: "oauth",
        email: "alice@fastmail.com",
        displayName: "Alice",
        jmapAccountId: "u1",
        status: "idle",
        lastError: null,
        lastSyncedAt: 1,
        credentialBackend: "keyring",
      },
    ]);
    vi.mocked(mailListMailboxes).mockResolvedValue([]);
    vi.mocked(mailGetThread).mockResolvedValue(null);
    vi.mocked(mailListThreads).mockResolvedValue([
      {
        id: "t1",
        accountId: "acc_1",
        subject: "Quarterly roadmap",
        snippet: "Let us review Q4 milestones",
        participants: [{ name: "Carol", email: "carol@example.com" }],
        lastReceivedAt: 1,
        messageCount: 1,
        unreadCount: 1,
        isFlagged: false,
        hasAttachments: false,
        smartCategory: "people",
        mailboxIds: [],
        spaceLinks: [],
      },
    ]);

    await bootWithMail();
    // Mail is the mode `App` opens in — there is no segment to click.
    expect(screen.getByTestId("mail-workspace")).toBeTruthy();
    expect(screen.getByText("Quarterly roadmap")).toBeTruthy();

    // Leave Mail for Settings. The workspace unmounts; the bridge does not.
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await act(async () => {
      await Promise.resolve();
    });
    expect(screen.queryByTestId("mail-workspace")).toBeNull();

    // New mail lands while nothing mail-shaped is mounted. The callback the bridge
    // registered on boot is the one that has to take it.
    const syncCallback = vi.mocked(listenMailSyncUpdated).mock.calls[0]![0];
    vi.mocked(mailListThreads).mockResolvedValue([
      {
        id: "t2",
        accountId: "acc_1",
        subject: "Nightly index rebuild",
        snippet: "Rebuilt 4,112 rows",
        participants: [{ name: "CI Bot", email: "ci@example.com" }],
        lastReceivedAt: 2,
        messageCount: 1,
        unreadCount: 1,
        isFlagged: false,
        hasAttachments: false,
        smartCategory: "notifications",
        mailboxIds: [],
        spaceLinks: [],
      },
    ]);
    await act(async () => {
      syncCallback({ accountId: "acc_1", syncedAt: Date.now() });
      await Promise.resolve();
    });

    // Back to Mail: the thread that arrived while Mail was away is on screen.
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    await act(async () => {
      await Promise.resolve();
    });
    expect(screen.getByText("Nightly index rebuild")).toBeTruthy();
    expect(screen.queryByText("Quarterly roadmap")).toBeNull();
    // And still exactly one registration for each event.
    expect(listenMailSyncUpdated).toHaveBeenCalledTimes(1);
  });

  it("Settings replaces the mail panes and toggling it back restores them", async () => {
    await bootWithMail();
    expect(screen.getByTestId("mail-workspace")).toBeTruthy();
    expect(screen.getByTestId("mail-sidebar")).toBeTruthy();

    // Open Settings: SettingsSidebar replaces MailSidebar inside
    // LeftSidebarShell (no double sidebar) and SettingsPage replaces MailWorkspace.
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    expect(
      screen.getByRole("navigation", { name: "Settings sections" }),
    ).toBeTruthy();
    expect(screen.queryByTestId("mail-workspace")).toBeNull();
    expect(screen.queryByTestId("mail-sidebar")).toBeNull();
    expect(
      screen.getByRole("button", { name: "Settings" }).getAttribute("aria-pressed"),
    ).toBe("true");

    // Toggle Settings off: the mail panes come back.
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    expect(
      screen.queryByRole("navigation", { name: "Settings sections" }),
    ).toBeNull();
    expect(screen.getByTestId("mail-workspace")).toBeTruthy();
    expect(screen.getByTestId("mail-sidebar")).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Settings" }).getAttribute("aria-pressed"),
    ).toBe("false");
  });

  it("opens Settings when pendingSettingsSection is set and returns to the mail pane when returnToWorkspaceNonce increments", async () => {
    await bootWithMail();

    act(() => {
      useAppMode.getState().requestSettingsSection("email");
    });
    expect(
      screen.getByRole("navigation", { name: "Settings sections" }),
    ).toBeTruthy();

    // `returnToWorkspace` is the OLDER of the two store signals and its name is a
    // fossil — the coding workspace it named is gone, so it now means "back to the
    // mail pane". The assertion is the same shape it always was: the overlay leaves.
    act(() => {
      useAppMode.getState().requestReturnToWorkspace();
    });
    expect(
      screen.queryByRole("navigation", { name: "Settings sections" }),
    ).toBeNull();
    expect(screen.getByTestId("mail-workspace")).toBeTruthy();
    expect(screen.queryByTestId("mail-session-sidecar")).toBeNull();

    // Top chrome bar bot icon toggles the Mail Assistant sidecar open and closed.
    const toggle = screen.getByTestId("mail-assistant-toggle");
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(toggle);
    expect(screen.getByTestId("mail-session-sidecar")).toBeTruthy();
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(toggle);
    expect(screen.getByTestId("mail-workspace")).toBeTruthy();
    expect(screen.queryByTestId("mail-session-sidecar")).toBeNull();
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
  });

});
