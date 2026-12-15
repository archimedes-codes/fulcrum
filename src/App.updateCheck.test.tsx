import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render } from "@testing-library/react";

import App from "./App";
import {
  AUTO_CHECK_KEY,
  BOOT_DELAY_MS,
  CHECK_INTERVAL_MS,
  LAST_CHECK_KEY,
  resetUpdateStore,
  setAutoCheck,
} from "./lib/updateStore";
import { checkUpdate } from "./lib/update";

/**
 * The App-level half of the 12-hour background check (ADR 0121).
 *
 * The store's own cadence is pinned in `lib/updateStore.test.ts`. What this file
 * pins is the WIRING: that `App` starts the check on boot when the preference is
 * ON, starts nothing when it is OFF, and cancels the timer on unmount. It lives in
 * its own file because `App.test.tsx` is baselined at its exact size.
 *
 * The mock surface mirrors `App.workflows.test.tsx` — the smallest working set for
 * mounting `App` — with the update seam spied on directly.
 */
vi.mock("./lib/update", () => ({
  checkUpdate: vi.fn(),
  installUpdate: vi.fn(),
  relaunchApp: vi.fn(),
  listenUpdateProgress: vi.fn(),
}));

vi.mock("./lib/tauri", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("./lib/tauri");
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
    listTools: ok([]),
    getSettings: ok({}),
    saveSettings: ok(undefined),
    getBoard: ok([]),
    getBoardStrict: ok(false),
    getAutoGuards: ok({ maxSteps: null, ceilingUsd: null }),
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
    // THE FOUR MAIL LISTENERS (`MailEventBridge`, mounted at the `App` root
    // outside the mode/view ternary). Required for the same reason as every entry
    // above: this factory spreads `importActual`, so an un-mocked `listen*` reaches
    // the REAL `listen()`, which rejects in jsdom and prints an unhandled rejection
    // per test here.
    listenMailSyncUpdated: ok(() => {}),
    listenMailAccountStatus: ok(() => {}),
    listenMailOutboxUpdated: ok(() => {}),
    listenMailDraftReady: ok(() => {}),
    // `useMailNewMailAlert`, mounted at the `App` root beside `MailEventBridge`.
    // Same rule, and it is the reason this line is here and not a "fix" inside the
    // hook: the hook's own test mocks `../lib/tauri` by ITS module path, which does
    // not cover this file, so mounting it here with no entry below is exactly the
    // un-mocked `listen*` the comment above warns about.
    listenMailNewMail: ok(() => {}),
    attentionArm: ok(undefined),
    attentionDisarm: ok(undefined),
    externalOpen: ok(undefined),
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
    outerPosition: { get: vi.fn().mockResolvedValue({ x: 0, y: 0 }) },
    outerSize: { get: vi.fn().mockResolvedValue({ width: 800, height: 600 }) },
  }),
  currentMonitor: vi.fn().mockResolvedValue(null),
}));

const mockedCheck = vi.mocked(checkUpdate);
const NOW = Date.parse("2026-11-30T12:00:00Z");

/** Let pending promise chains reach their next `await`. */
async function flush(): Promise<void> {
  for (let i = 0; i < 10; i += 1) {
    await act(async () => {
      await Promise.resolve();
    });
  }
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
  localStorage.clear();
  resetUpdateStore();
  mockedCheck.mockReset();
  mockedCheck.mockResolvedValue({ state: "upToDate" });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("App — the 12-hour background update check (ADR 0121)", () => {
  it("runs a silent check shortly after boot when the preference is on and a check is due", async () => {
    render(<App />);
    await flush();
    // Nothing before the settle delay: boot is not contended.
    expect(mockedCheck).not.toHaveBeenCalled();

    await act(async () => {
      vi.advanceTimersByTime(BOOT_DELAY_MS);
    });
    await flush();
    expect(mockedCheck).toHaveBeenCalledTimes(1);
  });

  it("makes no request at all when the user has switched the automatic check off", async () => {
    setAutoCheck(false);
    render(<App />);
    await flush();
    await act(async () => {
      vi.advanceTimersByTime(BOOT_DELAY_MS + CHECK_INTERVAL_MS * 2);
    });
    await flush();
    expect(mockedCheck).not.toHaveBeenCalled();
  });

  it("skips the boot check when a check already answered inside the last 12 hours", async () => {
    localStorage.setItem(LAST_CHECK_KEY, String(NOW - 60 * 60 * 1000));
    render(<App />);
    await flush();
    await act(async () => {
      vi.advanceTimersByTime(BOOT_DELAY_MS);
    });
    await flush();
    expect(mockedCheck).not.toHaveBeenCalled();
  });

  it("re-checks on the 12-hour timer while the app is running", async () => {
    localStorage.setItem(LAST_CHECK_KEY, String(NOW));
    render(<App />);
    await flush();

    await act(async () => {
      vi.advanceTimersByTime(CHECK_INTERVAL_MS - 1);
    });
    await flush();
    expect(mockedCheck).not.toHaveBeenCalled();

    await act(async () => {
      vi.advanceTimersByTime(1);
    });
    await flush();
    expect(mockedCheck).toHaveBeenCalledTimes(1);
  });

  it("cancels the check and its timer on unmount", async () => {
    const view = render(<App />);
    await flush();
    view.unmount();

    await act(async () => {
      vi.advanceTimersByTime(BOOT_DELAY_MS + CHECK_INTERVAL_MS * 2);
    });
    await flush();
    expect(mockedCheck).not.toHaveBeenCalled();
  });

  it("starts the check when the switch is turned on while the app is running", async () => {
    setAutoCheck(false);
    render(<App />);
    await flush();
    // Turning it on live starts the boot check, without a restart.
    await act(async () => {
      setAutoCheck(true);
    });
    await flush();
    await act(async () => {
      vi.advanceTimersByTime(BOOT_DELAY_MS);
    });
    await flush();
    expect(mockedCheck).toHaveBeenCalledTimes(1);
  });

  it("stops the timer when the switch is turned off while the app is running", async () => {
    localStorage.setItem(LAST_CHECK_KEY, String(NOW));
    render(<App />);
    await flush();
    await act(async () => {
      setAutoCheck(false);
    });
    await flush();
    await act(async () => {
      vi.advanceTimersByTime(CHECK_INTERVAL_MS);
    });
    await flush();
    expect(mockedCheck).not.toHaveBeenCalled();
  });

  it("reads the preference from storage, so a fresh launch honours an earlier opt-out", async () => {
    localStorage.setItem(AUTO_CHECK_KEY, "false");
    render(<App />);
    await flush();
    await act(async () => {
      vi.advanceTimersByTime(BOOT_DELAY_MS);
    });
    await flush();
    expect(mockedCheck).not.toHaveBeenCalled();
  });
});
