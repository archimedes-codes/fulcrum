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

/**
 * THE FOCUS SEAM. Installed ONCE per file and then driven by return value.
 *
 * Not `vi.spyOn` per call: `focused()` after `unfocused()` would wrap an
 * ALREADY-SPied method, and the `afterEach` restore would unwind only the outer
 * one — leaving a frozen gate behind for later tests in this file, which is the
 * leak this repo's `attentionFocusSignal.ts` header warns about in the other
 * direction. One spy, `mockReturnValue` per case.
 */
const focusSpy = vi.spyOn(document, "hasFocus");

/** Pretend the window holds focus (the person is looking at Fulcrum). */
function focused(): void {
  focusSpy.mockReturnValue(true);
}

/** Pretend the window does NOT hold focus (the person is elsewhere — the only
 *  moment an alert can announce anything, per ADR 0038). */
function unfocused(): void {
  focusSpy.mockReturnValue(false);
}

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

afterEach(() => {
  cleanup();
  // Reset the shared spy rather than restoring it: it is installed at module
  // scope so every case in this file drives the SAME stub (see the seam above).
  // jsdom's own `hasFocus()` is `false`, so this puts the file back to the
  // unfocused default rather than to a spied state.
  focusSpy.mockReset();
  focusSpy.mockReturnValue(false);
});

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
    // The cue is gated on the window being UNFOCUSED (ADR 0038's rule, applied to
    // mail): a sound while the person is looking at the window announces nothing.
    unfocused();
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
    unfocused();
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
    unfocused();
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

  /**
   * THE FOCUS GATE — the half of the user's rule that is NOT the mute switch.
   *
   * ADR 0038 made an Attention alert DROP when the window holds focus, because a
   * sound that announces something the person is already looking at announces
   * nothing. Mail used to ignore that: the cue fired for every arrival, so mail
   * that landed while the person was reading Fulcrum still made a noise in their
   * face. The pin is the ABSENCE of a cue while focused — the same shape as the
   * mute pin, and for the same reason: a gate that fails open is a sound nobody
   * asked for.
   */
  it("plays NOTHING while the window is focused — mail is not announced in your face", async () => {
    focused();
    renderHook(() => useMailNewMailAlert());
    await vi.waitFor(() => expect(handler).toBeDefined());

    emit(1);

    expect(playAlertCue).not.toHaveBeenCalled();
  });

  /**
   * AND THE GATE IS READ AT EVENT TIME, NOT AT MOUNT — the same trap the settings
   * read below is pinned against. A captured focus flag would freeze the gate for
   * the app's whole run: read at mount while focused, the cue would never play
   * again; read at mount while unfocused, it would play in the person's face
   * forever.
   */
  it("re-reads focus per event, so the gate follows the window", async () => {
    unfocused();
    renderHook(() => useMailNewMailAlert());
    await vi.waitFor(() => expect(handler).toBeDefined());

    emit(1);
    expect(playAlertCue).toHaveBeenCalledTimes(1);

    // The person comes back to the window; the next arrival must be silent.
    focused();
    emit(2);
    expect(playAlertCue).toHaveBeenCalledTimes(1);

    // And away again — the gate is live, not a one-shot latch.
    unfocused();
    emit(3);
    expect(playAlertCue).toHaveBeenCalledTimes(2);
  });

  /**
   * `none` IS SILENCE, end to end through the hook.
   *
   * The player's own no-clamping rule is pinned in `lib/alertSound.test.ts`; what
   * is pinned here is that the hook hands that id over RATHER THAN substituting a
   * default. A `?? "pop"` or a `|| DEFAULT` in this hook would re-introduce the
   * exact bug this change closes — a sound the person turned off.
   */
  /**
   * ⚠ THE EMPTY STRING IS THE CASE THAT ACTUALLY CATCHES SUBSTITUTION — and a
   * `none`-only pin does NOT. Measured while writing this: `?? "pop"` and
   * `|| "pop"` BOTH pass a `"none"` assertion untouched, because `"none"` is a
   * truthy string that neither operator replaces. The bug those operators would
   * introduce is reachable through a hand-edited `settings.json` holding `""`, so
   * that is the value pinned here.
   *
   * The no-clamping rule is `lib/alertSound.ts`'s (pinned in its own file), and
   * what this hook must not do is stand between the document and that lookup.
   */
  it("passes the stored id through VERBATIM — `none` and the empty string — substituting nothing", async () => {
    unfocused();
    renderHook(() => useMailNewMailAlert());
    await vi.waitFor(() => expect(handler).toBeDefined());

    // `"none"`: the explicit silence in the dropdown. Truthy, so it proves the
    // happy path only — kept because it is the value a person actually picks.
    useSettings.setState({
      settings: {
        attentionAlertsEnabled: true,
        attentionAlertSound: "none",
      } as never,
    });
    emit(1);
    expect(playAlertCue).toHaveBeenCalledWith("none");

    // `""`: a hand-edited file. `|| "pop"` and `?? "pop"` BOTH rewrite this one,
    // so it is the pin with teeth — it reddens on either operator.
    useSettings.setState({
      settings: {
        attentionAlertsEnabled: true,
        attentionAlertSound: "",
      } as never,
    });
    emit(2);
    expect(playAlertCue).toHaveBeenCalledWith("");
    expect(playAlertCue).not.toHaveBeenCalledWith("pop");
    expect(playAlertCue).toHaveBeenCalledTimes(2);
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