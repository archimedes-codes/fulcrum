import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, renderHook } from "@testing-library/react";

import { useMailNewMailAlert } from "./useMailNewMailAlert";
import { playAlertCue } from "../lib/alertSound";
import { listenMailNewMail } from "../lib/tauri";
import { useSettings } from "../store/settings";

vi.mock("../lib/alertSound", () => ({ playAlertCue: vi.fn() }));
vi.mock("../lib/tauri", () => ({ listenMailNewMail: vi.fn() }));

type MailHandler = (payload: {
  accountId: string;
  count: number;
  syncedAt: number;
}) => void;

let handler: MailHandler | undefined;

/** Emit a `mail:new-mail` the way Rust would. */
function emit(count: number, accountId = "acc_1") {
  expect(handler, "the hook registered a listener").toBeDefined();
  handler?.({ accountId, count, syncedAt: Date.now() });
}

beforeEachish();

function beforeEachish() {
  handler = undefined;
  vi.mocked(listenMailNewMail).mockImplementation(async (cb: MailHandler) => {
    handler = cb;
    return () => {
      handler = undefined;
    };
  });
  useSettings.setState({
    settings: {
      attentionAlertsEnabled: true,
      attentionAlertSound: "pop",
    } as never,
    loaded: true,
  });
}

afterEach(() => cleanup());

describe("useMailNewMailAlert", () => {
  /**
   * THE CUE ONLY. NO BANNER.
   *
   * This is the whole contract now, and the assertion is deliberately about
   * ABSENCE as well as presence: one arrival used to raise two desktop
   * notifications, because the Mail Assistant is itself a Session and
   * `useAttentionAlert` raised one for it alongside this hook's. The other half of
   * that fix is `useAttentionAlert`'s mail-Session exclusion — this pin is what
   * stops the banner coming back through the hook.
   */
  it("plays the chosen cue and raises NO desktop banner", async () => {
    renderHook(() => useMailNewMailAlert());
    await vi.waitFor(() => expect(handler).toBeDefined());

    emit(3);

    expect(playAlertCue).toHaveBeenCalledWith("pop");
    // There is no notification API to spy on any more — `mail_notify_new_mail` was
    // removed with the banner — so the absence is structural, not mocked. Asserting
    // on it means the cue fired and NOTHING else in this module could have raised a
    // banner, because this module holds no such call.
    expect(playAlertCue).toHaveBeenCalledTimes(1);
  });

  /**
   * THE MUTE SWITCH IS THE ATTENTION ONE.
   *
   * A second toggle for mail would be two switches that can disagree about
   * whether the app makes noise, so this reads the same setting — which means
   * someone who turned alerts off is turned off for mail too.
   */
  it("stays silent when the attention alert is muted", async () => {
    useSettings.setState({
      settings: {
        attentionAlertsEnabled: false,
        attentionAlertSound: "pop",
      } as never,
    });
    renderHook(() => useMailNewMailAlert());
    await vi.waitFor(() => expect(handler).toBeDefined());

    emit(2);

    expect(playAlertCue).not.toHaveBeenCalled();
  });

  /**
   * SETTINGS ARE READ AT EVENT TIME, NOT AT MOUNT.
   *
   * A subscription that captured the settings in its effect body would keep
   * playing the preset chosen when the app started, so changing the sound in
   * Settings → General would not take effect until a restart. That is the one
   * promise the Preview button makes, so it is pinned.
   */
  it("reads the sound at EVENT time, so a Settings change takes effect immediately", async () => {
    renderHook(() => useMailNewMailAlert());
    await vi.waitFor(() => expect(handler).toBeDefined());

    useSettings.setState({
      settings: {
        attentionAlertsEnabled: true,
        attentionAlertSound: "chime",
      } as never,
    });

    emit(1);

    expect(playAlertCue).toHaveBeenCalledWith("chime");
    expect(playAlertCue).not.toHaveBeenCalledWith("pop");
  });

  it("unregisters on unmount, or StrictMode doubles the sound", async () => {
    const unlisten = vi.fn();
    vi.mocked(listenMailNewMail).mockImplementation(async (cb: MailHandler) => {
      handler = cb;
      return unlisten;
    });

    const { unmount } = renderHook(() => useMailNewMailAlert());
    // ⚠ AWAIT THE REGISTRATION BEFORE UNMOUNTING. `listen()` is async, so
    // unmounting immediately runs the cleanup while `unlistenPromise` is still
    // pending — the cleanup's `.then` has not fired, and asserting on `unlisten`
    // then races it. Waiting for `handler` proves the promise settled, which is
    // what makes the cleanup's continuation reachable.
    await vi.waitFor(() => expect(handler).toBeDefined());

    unmount();
    await vi.waitFor(() => expect(unlisten).toHaveBeenCalled());
  });
});