import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, act } from "@testing-library/react";
import { createElement } from "react";
import { listenAttentionAlertClicked, raiseAttentionWindow } from "../lib/tauri";
import { useAppMode } from "../store/appMode";
import { useMail } from "../store/mail";
import { useMailSnooze } from "../store/mailSnooze";
import { useSessions } from "../store/sessions";
import {
  getAttentionFocusRequest,
  setAttentionFocusRequest,
} from "../lib/attentionFocusSignal";
import { useAttentionAlertClick } from "./useAttentionAlertClick";

/**
 * The APP-SCOPED Attention-alert click listener, tested through the hook that
 * owns it (the `useAppShortcuts.test.ts` host pattern: the hook needs a mounted
 * component for its effect to attach).
 *
 * ## THE HOST IS EMPTY NOW, AND THAT IS THE TEST'S SUBJECT
 *
 * The host used to own a `view` state, because the hook's ONE argument was
 * `App`'s `setView` — `view` is `useState` in `App`, not store state, so nothing
 * outside a component could supply a real setter. THE ARGUMENT IS GONE: with the
 * Spaces/Chat cut there is no navigation left for a click to perform, so
 * `useAttentionAlertClick()` takes no arguments and the host owns nothing.
 * `useAttentionAlertClick()` is still a HOOK, and still needs a mounted
 * component for its effect to attach, which is why the host is still here.
 *
 * Every case drives the callback the hook handed to the registration mock —
 * that closure IS what the webview invokes per `attention-alert-clicked` event.
 *
 * MOCKS THE BARREL BY PATH, which is what moves
 * `src/lib/tauriBarrel.test.ts`'s mocker census (that file counts them; the
 * orchestrator moves the number — this file may not edit it).
 */

// The `importActual` seam (AGENTS.md): this factory spreads the real barrel, so
// any export NOT listed here resolves to the REAL wrapper, which reaches
// `invoke`/`listen` and rejects in jsdom (`window.__TAURI_INTERNALS__` is
// undefined). `listenAttentionAlertClicked` (the hook's registration) and
// `raiseAttentionWindow` (its best-effort raise) are the two this hook touches.
// `loadHistory` is NOT mocked any more: it was there because the hook called the
// real `openSession`, whose transcript fetch would otherwise hit the real
// `invoke` and print a `failed to load history` line per case. The hook makes no
// store call at all now, so there is no fetch to silence.
vi.mock("../lib/tauri", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("../lib/tauri");
  return {
    ...actual,
    listenAttentionAlertClicked: vi.fn().mockResolvedValue(() => {}),
    raiseAttentionWindow: vi.fn().mockResolvedValue(undefined),
  };
});

/** The hook needs a mounted component; it owns no state, so it renders nothing. */
function Host() {
  useAttentionAlertClick();
  return createElement("div", { "data-testid": "host" });
}

function renderHost() {
  return render(createElement(Host));
}

function clickCallback(): (payload: { token: string }) => void {
  const call = vi.mocked(listenAttentionAlertClicked).mock.calls.slice(-1)[0];
  if (!call) throw new Error("no registration call captured");
  return call[0] as (payload: { token: string }) => void;
}

let selectAccountMock: ReturnType<typeof vi.fn>;
let selectThreadMock: ReturnType<typeof vi.fn>;

beforeEach(() => {
  setAttentionFocusRequest(null);
  vi.clearAllMocks();
  vi.mocked(raiseAttentionWindow).mockResolvedValue(undefined);
  selectAccountMock = vi.fn().mockResolvedValue(undefined);
  selectThreadMock = vi.fn().mockResolvedValue(undefined);
  useAppMode.setState({ returnToWorkspaceNonce: 0 });
  useMailSnooze.setState({ snoozedViewActive: false });
  useMail.setState({
    ...useMail.getInitialState(),
    activeAccountId: "acct-1",
    selectAccount: selectAccountMock as unknown as (
      accountId: string,
    ) => Promise<void>,
    selectThread: selectThreadMock as unknown as (
      threadId: string | null,
    ) => Promise<void>,
  });
  useSessions.setState({
    sessions: [],
    historySessions: [],
    archivedSessions: [],
    activeSessionId: null,
    closeReasons: {},
    messages: {},
  });
});

describe("useAttentionAlertClick (the app-scoped attention-alert click listener)", () => {
  it("registers once per mount and awaits the pending registration on unmount (the StrictMode double-mount shape)", async () => {
    const unlisten = vi.fn();
    vi.mocked(listenAttentionAlertClicked).mockResolvedValue(unlisten);
    const { unmount } = renderHost();
    expect(listenAttentionAlertClicked).toHaveBeenCalledTimes(1);

    // `listen()` is async, so the cleanup must await the pending registration
    // before unlistening: React StrictMode re-runs the effect in dev, and a
    // stale listener that never gets unregistered doubles every event. This
    // case pins the cleanup's SHAPE (await-then-unlisten, swallowing a
    // rejection); the idempotency of the double CONSUMPTION is pinned in
    // `MessageList.scroll.test.tsx`'s same-nonce case.
    await act(async () => {
      unmount();
      await Promise.resolve();
    });
    expect(unlisten).toHaveBeenCalledTimes(1);
  });

  it("a mail token raises the window, leaves Settings/Snoozed, and opens the thread", async () => {
    useMailSnooze.setState({ snoozedViewActive: true });
    renderHost();

    act(() => {
      clickCallback()({ token: "mail:acct-1:thread-9" });
    });
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(raiseAttentionWindow).toHaveBeenCalledTimes(1);
    expect(getAttentionFocusRequest()).toEqual({
      sessionId: "mail:acct-1:thread-9",
      nonce: expect.any(Number),
    });
    expect(useAppMode.getState().returnToWorkspaceNonce).toBe(1);
    expect(useMailSnooze.getState().snoozedViewActive).toBe(false);
    expect(selectAccountMock).not.toHaveBeenCalled();
    expect(selectThreadMock).toHaveBeenCalledWith("thread-9");
    expect(useSessions.getState().activeSessionId).toBeNull();
  });

  it("switches account before selecting the thread when activeAccountId differs", async () => {
    const order: string[] = [];
    selectAccountMock.mockImplementation(async (id: string) => {
      useMail.setState({ activeAccountId: id });
      order.push(`account:${id}`);
    });
    selectThreadMock.mockImplementation(async (id: string) => {
      order.push(`thread:${id}`);
    });
    useMail.setState({ activeAccountId: "acct-other" });
    renderHost();

    act(() => {
      clickCallback()({ token: "mail:acct-2:thread-42" });
    });
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(order).toEqual(["account:acct-2", "thread:thread-42"]);
  });

  it("cancels a stale cross-account click when a second notification is clicked while selectAccount is in flight", async () => {
    let resolveFirst!: () => void;
    let resolveSecond!: () => void;
    const firstSwitch = new Promise<void>((r) => {
      resolveFirst = r;
    });
    const secondSwitch = new Promise<void>((r) => {
      resolveSecond = r;
    });

    selectAccountMock.mockImplementation(async (id: string) => {
      useMail.setState({ activeAccountId: id });
      if (id === "acct-2") {
        await firstSwitch;
      } else if (id === "acct-3") {
        await secondSwitch;
      }
    });

    useMail.setState({ activeAccountId: "acct-1" });
    renderHost();

    act(() => {
      clickCallback()({ token: "mail:acct-2:thread-stale" });
      clickCallback()({ token: "mail:acct-3:thread-fresh" });
    });

    // Second switch finishes first, then the stale first switch resolves later.
    await act(async () => {
      resolveSecond();
      await Promise.resolve();
      await Promise.resolve();
    });
    await act(async () => {
      resolveFirst();
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(useMail.getState().activeAccountId).toBe("acct-3");
    expect(selectThreadMock).toHaveBeenCalledTimes(1);
    expect(selectThreadMock).toHaveBeenCalledWith("thread-fresh");
  });

  it("is a safe no-op for a disconnected account when loadedOnce is true", async () => {
    useMail.setState({
      loadedOnce: true,
      activeAccountId: "acct-1",
      accounts: [
        {
          id: "acct-1",
          provider: "fastmailJmap",
          authKind: "oauth",
          email: "one@example.com",
          displayName: "One",
          jmapAccountId: "jmap-1",
          status: "idle",
          lastError: null,
          lastSyncedAt: null,
          credentialBackend: "keyring",
        },
      ],
    });
    renderHost();

    act(() => {
      clickCallback()({ token: "mail:acct-disconnected:thread-99" });
    });
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });

    expect(selectAccountMock).not.toHaveBeenCalled();
    expect(selectThreadMock).not.toHaveBeenCalled();
    expect(useMail.getState().activeAccountId).toBe("acct-1");
  });

  it("swallows a stale/deleted thread selection error with console.warn", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    selectThreadMock.mockRejectedValue(new Error("thread not found"));
    try {
      renderHost();

      act(() => {
        clickCallback()({ token: "mail:acct-1:deleted-thread" });
      });
      await act(async () => {
        await Promise.resolve();
        await Promise.resolve();
      });

      expect(warn).toHaveBeenCalledTimes(1);
    } finally {
      warn.mockRestore();
    }
  });

  it("a session token raises the window and raises the signal WITHOUT navigating", async () => {
    renderHost();

    act(() => {
      clickCallback()({ token: "s-live" });
    });
    await act(async () => {
      await Promise.resolve();
    });

    expect(raiseAttentionWindow).toHaveBeenCalledTimes(1);
    expect(getAttentionFocusRequest()).toEqual({
      sessionId: "s-live",
      nonce: expect.any(Number),
    });
    // THE PIN THAT SAYS THE NAVIGATION IS GONE. `openSession` used to run here,
    // and with it a `loadHistory` fetch and a `activeSessionId` write. A
    // session-shaped token names a Space session (`lib/attention.ts` mints the
    // token from the session's id), and no transcript exists to navigate to any
    // more — so the selection must NOT move.
    expect(useSessions.getState().activeSessionId).toBeNull();
  });

  it("a repeat click on the SAME token re-raises the signal with a fresh nonce", async () => {
    renderHost();

    act(() => {
      clickCallback()({ token: "mail:acct-1:thread-9" });
    });
    await act(async () => {
      await Promise.resolve();
    });
    const first = getAttentionFocusRequest();

    act(() => {
      clickCallback()({ token: "mail:acct-1:thread-9" });
    });
    await act(async () => {
      await Promise.resolve();
    });
    const second = getAttentionFocusRequest();

    expect(second?.sessionId).toBe(first?.sessionId);
    // The nonce is what makes the second click's one-shot scroll fire at all:
    // two identical `sessionId`s with one nonce would let the transcript's
    // effect see no change and never scroll.
    expect(second?.nonce).not.toBe(first?.nonce);
  });

  it("a refused raise is a log line only — the signal still lands", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    vi.mocked(raiseAttentionWindow).mockRejectedValue(new Error("no window"));
    try {
      renderHost();

      act(() => {
        clickCallback()({ token: "mail:acct-1:thread-9" });
      });
      await act(async () => {
        await Promise.resolve();
      });

      // `console.warn`, not `console.error`: `useAttentionAlert.ts` uses `error`
      // for armed-COMMAND failures (`attention_arm`/`attention_disarm`
      // rejections), and a best-effort raise that refused is a state the app
      // handled correctly. Crying red for it would make a real arm failure
      // indistinguishable from a window that was already focused.
      expect(warn).toHaveBeenCalledTimes(1);
      expect(getAttentionFocusRequest()).not.toBeNull();
    } finally {
      warn.mockRestore();
    }
  });

  it("clears a stale request rather than reusing it (the signal is one-shot)", async () => {
    // The signal is a request, not a subscription: a transcript consumes it and
    // it is gone. This pins that the hook's second click does not quietly inherit
    // the first click's nonce.
    setAttentionFocusRequest({ sessionId: "stale", nonce: 1 });
    renderHost();

    act(() => {
      clickCallback()({ token: "mail:acct-1:thread-9" });
    });
    await act(async () => {
      await Promise.resolve();
    });

    const request = getAttentionFocusRequest();
    expect(request?.sessionId).toBe("mail:acct-1:thread-9");
    expect(request?.nonce).not.toBe(1);
  });
});
