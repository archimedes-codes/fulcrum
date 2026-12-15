import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  AUTO_CHECK_KEY,
  BOOT_DELAY_MS,
  CHECK_INTERVAL_MS,
  LAST_CHECK_KEY,
  OFFER_PENDING_KEY,
  getAutoCheck,
  getLastCheckedAt,
  getPhase,
  getUpdatePending,
  isCheckDue,
  resetUpdateStore,
  restartApp,
  runCheck,
  runInstall,
  setAutoCheck,
  startAutoUpdateCheck,
  subscribe,
} from "./updateStore";
import { checkUpdate, installUpdate, listenUpdateProgress, relaunchApp, type CheckOutcome } from "./update";

/** An answer that finds a newer version (the offer the boot check must restore). */
const AVAILABLE_OUTCOME: CheckOutcome = {
  state: "available",
  version: "0.2.0",
  notes: "Fixed a thing.",
  date: null,
  releaseUrl: null,
};


// The Rust seam is mocked WHOLESALE (the `UpdateSection.test.tsx` pattern): what
// these cases pin is the store's state machine, not the wire names — those are
// pinned in `update.test.ts`.
vi.mock("./update", () => ({
  checkUpdate: vi.fn(),
  installUpdate: vi.fn(),
  relaunchApp: vi.fn(),
  listenUpdateProgress: vi.fn(),
}));

const mockedCheck = vi.mocked(checkUpdate);
const mockedInstall = vi.mocked(installUpdate);
const mockedRelaunch = vi.mocked(relaunchApp);
const mockedListen = vi.mocked(listenUpdateProgress);

const NOW = Date.parse("2026-11-30T12:00:00Z");
const HOUR = 60 * 60 * 1000;

/** Let the store's pending promise chains run to their next `await`. */
async function flushPromises(): Promise<void> {
  for (let i = 0; i < 10; i += 1) {
    await Promise.resolve();
  }
}

/** A promise the test settles by hand (the in-flight window). */
function deferred<T>(): { promise: Promise<T>; resolve: (value: T) => void; reject: (reason: unknown) => void } {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
  localStorage.clear();
  resetUpdateStore();
  mockedCheck.mockReset();
  mockedInstall.mockReset();
  mockedRelaunch.mockReset();
  mockedListen.mockReset();
  mockedListen.mockResolvedValue(vi.fn());
});

afterEach(() => {
  vi.useRealTimers();
});

describe("the store triad", () => {
  it("starts idle, with no pending update and no recorded check", () => {
    expect(getPhase()).toEqual({ kind: "idle" });
    expect(getUpdatePending()).toBe(false);
    expect(getLastCheckedAt()).toBeNull();
  });

  it("notifies subscribers on change, and an unsubscribed listener hears nothing more", async () => {
    const listener = vi.fn();
    const unsubscribe = subscribe(listener);
    mockedCheck.mockResolvedValue({ state: "upToDate" });

    await runCheck({ silent: false });
    expect(listener).toHaveBeenCalled();

    unsubscribe();
    const calls = listener.mock.calls.length;
    setAutoCheck(false);
    expect(listener.mock.calls.length).toBe(calls);
  });

  it("recording a check notifies, so the 'last checked' line re-renders even when the phase did not move", async () => {
    mockedCheck.mockResolvedValue({ state: "upToDate" });
    await runCheck({ silent: false });
    const listener = vi.fn();
    const off = subscribe(listener);
    // Silent up-to-date from `upToDate` writes no new phase, but it DOES move
    // `lastCheckedAt` — and a subscriber that renders that timestamp must hear it.
    vi.setSystemTime(NOW + HOUR);
    await runCheck({ silent: true });
    off();
    expect(listener).toHaveBeenCalled();
    expect(getLastCheckedAt()).toBe(NOW + HOUR);
  });
});

describe("the 12-hour cadence (isCheckDue)", () => {
  it("pins the constants the plan names", () => {
    expect(CHECK_INTERVAL_MS).toBe(12 * HOUR);
    expect(BOOT_DELAY_MS).toBe(5_000);
    expect(LAST_CHECK_KEY).toBe("fulcrum:lastUpdateCheckAt");
    expect(AUTO_CHECK_KEY).toBe("fulcrum:autoCheckUpdates");
  });

  it("is due when no check has ever been recorded", () => {
    expect(isCheckDue()).toBe(true);
  });

  it("is not due inside the 12-hour window", () => {
    localStorage.setItem(LAST_CHECK_KEY, String(NOW - (CHECK_INTERVAL_MS - 1_000)));
    expect(isCheckDue()).toBe(false);
  });

  it("is due once exactly 12 hours have elapsed", () => {
    localStorage.setItem(LAST_CHECK_KEY, String(NOW - CHECK_INTERVAL_MS));
    expect(isCheckDue()).toBe(true);
  });

  it("is due when the recorded time is in the future (a clock that moved back)", () => {
    // A future stamp would otherwise suppress checks until the clock caught up —
    // possibly for days. An untrustworthy record counts as no record.
    localStorage.setItem(LAST_CHECK_KEY, String(NOW + HOUR));
    expect(isCheckDue()).toBe(true);
  });

  it("takes an explicit instant, so the arithmetic can be pinned", () => {
    localStorage.setItem(LAST_CHECK_KEY, String(NOW));
    expect(isCheckDue(NOW + CHECK_INTERVAL_MS - 1)).toBe(false);
    expect(isCheckDue(NOW + CHECK_INTERVAL_MS)).toBe(true);
  });
});

describe("the auto-check preference", () => {
  it("is ON when nothing has been stored (existing installs participate by default)", () => {
    expect(getAutoCheck()).toBe(true);
  });

  it("persists an opt-out, notifies subscribers, and reads back", () => {
    const listener = vi.fn();
    const off = subscribe(listener);
    setAutoCheck(false);
    off();
    expect(localStorage.getItem(AUTO_CHECK_KEY)).toBe("false");
    expect(getAutoCheck()).toBe(false);
    expect(listener).toHaveBeenCalledTimes(1);

    setAutoCheck(true);
    expect(getAutoCheck()).toBe(true);
  });
});

describe("runCheck — manual (the button)", () => {
  it("shows checking while the request is in flight, then up to date, and records the check", async () => {
    const pending = deferred<{ state: "upToDate" }>();
    mockedCheck.mockReturnValue(pending.promise);

    const run = runCheck({ silent: false });
    expect(getPhase()).toEqual({ kind: "checking" });

    pending.resolve({ state: "upToDate" });
    await run;
    expect(getPhase()).toEqual({ kind: "upToDate" });
    expect(getLastCheckedAt()).toBe(NOW);
  });

  it("an available answer carries its notes, and a missing release URL reads as null", async () => {
    mockedCheck.mockResolvedValue({
      state: "available",
      version: "0.2.0",
      notes: "Fixed a thing.",
      date: null,
    });
    await runCheck({ silent: false });
    expect(getPhase()).toEqual({
      kind: "available",
      version: "0.2.0",
      notes: "Fixed a thing.",
      releaseUrl: null,
      error: null,
    });
    expect(getUpdatePending()).toBe(true);
  });

  it("keeps a release URL the endpoint supplied", async () => {
    const url = "https://github.com/acme/fulcrum/releases/tag/v0.2.0";
    mockedCheck.mockResolvedValue({
      state: "available",
      version: "0.2.0",
      notes: null,
      date: null,
      releaseUrl: url,
    });
    await runCheck({ silent: false });
    expect(getPhase()).toMatchObject({ kind: "available", releaseUrl: url });
  });

  it("a failed check says the server was unreachable, carries the typed code, and records nothing", async () => {
    // The conflation `CheckOutcome` exists to prevent: a rejected check is never
    // an answer, so it must not stamp `lastCheckedAt` (which would suppress the
    // retry for 12 hours).
    mockedCheck.mockRejectedValue("release-not-found");
    await runCheck({ silent: false });
    const phase = getPhase();
    expect(phase.kind).toBe("checkFailed");
    expect(phase.kind === "checkFailed" ? phase.error : "").toContain("release-not-found");
    expect(getLastCheckedAt()).toBeNull();
    expect(getUpdatePending()).toBe(false);
  });

  it("a manual up-to-date answer replaces an update that was on offer", async () => {
    mockedCheck.mockResolvedValueOnce({ state: "available", version: "0.2.0", notes: null, date: null });
    await runCheck({ silent: false });
    mockedCheck.mockResolvedValueOnce({ state: "upToDate" });
    await runCheck({ silent: false });
    expect(getPhase()).toEqual({ kind: "upToDate" });
  });

  it("remembers that an offer is pending, so the next launch can restore it", async () => {
    mockedCheck.mockResolvedValueOnce(AVAILABLE_OUTCOME);
    await runCheck({ silent: false });
    expect(localStorage.getItem(OFFER_PENDING_KEY)).toBe("true");
  });

  it("forgets the pending offer once a check answers up to date", async () => {
    localStorage.setItem(OFFER_PENDING_KEY, "true");
    mockedCheck.mockResolvedValueOnce({ state: "upToDate" });
    await runCheck({ silent: false });
    expect(localStorage.getItem(OFFER_PENDING_KEY)).toBeNull();
  });
});


describe("runCheck — silent (the 12-hour timer)", () => {
  it("never shows checking, not even while the request is in flight", async () => {
    const pending = deferred<{ state: "upToDate" }>();
    mockedCheck.mockReturnValue(pending.promise);
    const seen: string[] = [];
    const off = subscribe(() => seen.push(getPhase().kind));

    const run = runCheck({ silent: true });
    expect(getPhase()).toEqual({ kind: "idle" });
    pending.resolve({ state: "upToDate" });
    await run;
    off();
    expect(seen).not.toContain("checking");
  });

  it("a failed silent check is swallowed: no failure line, no recorded check", async () => {
    mockedCheck.mockRejectedValue("network:timeout");
    await runCheck({ silent: true });
    expect(getPhase()).toEqual({ kind: "idle" });
    expect(getLastCheckedAt()).toBeNull();
  });

  it("a silent up-to-date answer from idle is recorded", async () => {
    mockedCheck.mockResolvedValue({ state: "upToDate" });
    await runCheck({ silent: true });
    expect(getPhase()).toEqual({ kind: "upToDate" });
    expect(getLastCheckedAt()).toBe(NOW);
  });

  it("a silent up-to-date answer does NOT hide an update already on offer", async () => {
    mockedCheck.mockResolvedValueOnce({ state: "available", version: "0.2.0", notes: "Notes.", date: null });
    await runCheck({ silent: false });
    mockedCheck.mockResolvedValueOnce({ state: "upToDate" });
    await runCheck({ silent: true });
    expect(getPhase()).toMatchObject({ kind: "available", version: "0.2.0" });
  });

  it("a silent check that finds the same version preserves an install failure already on screen", async () => {
    // The background timer must not erase the install-failure alert the user is
    // looking at: it re-confirms the same offer, so the failure still applies.
    mockedCheck.mockResolvedValueOnce({ state: "available", version: "0.2.0", notes: "Notes.", date: null });
    await runCheck({ silent: false });
    mockedInstall.mockRejectedValueOnce("install-failed");
    await runInstall("0.2.0", "Notes.", null);
    expect(getPhase()).toMatchObject({ kind: "available", error: expect.stringContaining("install-failed") });

    mockedCheck.mockResolvedValueOnce({ state: "available", version: "0.2.0", notes: "Notes.", date: null });
    await runCheck({ silent: true });
    expect(getPhase()).toMatchObject({
      kind: "available",
      version: "0.2.0",
      error: expect.stringContaining("install-failed"),
    });
  });

  it("a silent check that finds a different version does not carry the old install failure over", async () => {
    // The preserved error belongs to THIS version's failed install. A newer
    // offer is a new situation, so the old failure must not follow it.
    mockedCheck.mockResolvedValueOnce({ state: "available", version: "0.2.0", notes: "Notes.", date: null });
    await runCheck({ silent: false });
    mockedInstall.mockRejectedValueOnce("install-failed");
    await runInstall("0.2.0", "Notes.", null);

    mockedCheck.mockResolvedValueOnce({ state: "available", version: "0.3.0", notes: null, date: null });
    await runCheck({ silent: true });
    expect(getPhase()).toMatchObject({ kind: "available", version: "0.3.0", error: null });
  });

  it("a silent check that finds an update offers it, even after an earlier failure", async () => {
    mockedCheck.mockRejectedValueOnce("release-not-found");
    await runCheck({ silent: false });
    mockedCheck.mockResolvedValueOnce({ state: "available", version: "0.2.0", notes: null, date: null });
    await runCheck({ silent: true });
    expect(getPhase()).toMatchObject({ kind: "available", version: "0.2.0" });
  });

  it("a silent up-to-date answer clears an earlier failure line", async () => {
    mockedCheck.mockRejectedValueOnce("release-not-found");
    await runCheck({ silent: false });
    mockedCheck.mockResolvedValueOnce({ state: "upToDate" });
    await runCheck({ silent: true });
    expect(getPhase()).toEqual({ kind: "upToDate" });
  });

  it("does not run at all while an install is in flight or downloaded", async () => {
    mockedInstall.mockResolvedValueOnce(undefined);
    await runInstall("0.2.0", null, null);
    expect(getPhase()).toEqual({ kind: "downloaded", version: "0.2.0" });

    await runCheck({ silent: true });
    expect(mockedCheck).not.toHaveBeenCalled();
  });
});

describe("the in-flight guards", () => {
  it("a manual click while a silent check is in flight joins it: shows checking, and starts no second request", async () => {
    // The background check can be mid-flight when the user clicks. Dropping the
    // click would show nothing; joining it shows progress and reports the result.
    const pending = deferred<{ state: "upToDate" }>();
    mockedCheck.mockReturnValue(pending.promise);
    void runCheck({ silent: true });

    const manual = runCheck({ silent: false });
    expect(getPhase()).toEqual({ kind: "checking" });
    expect(mockedCheck).toHaveBeenCalledTimes(1);

    pending.resolve({ state: "upToDate" });
    await manual;
    expect(getPhase()).toEqual({ kind: "upToDate" });
    expect(getLastCheckedAt()).toBe(NOW);
  });

  it("a silent check that fails is reported to the manual click that joined it", async () => {
    // The silent path swallows its own errors. A click that joined it must not
    // be left with a blank result, so the failure is reported to THAT click.
    const pending = deferred<{ state: "upToDate" }>();
    mockedCheck.mockReturnValue(pending.promise);
    void runCheck({ silent: true });

    const manual = runCheck({ silent: false });
    pending.reject("network:timeout");
    await manual;
    expect(getPhase()).toMatchObject({ kind: "checkFailed" });
    expect(getLastCheckedAt()).toBeNull();
  });

  it("a second check while one is in flight starts no second request", async () => {
    mockedCheck.mockReturnValue(new Promise(() => {}));
    void runCheck({ silent: false });
    void runCheck({ silent: false });
    void runCheck({ silent: true });
    await flushPromises();
    expect(mockedCheck).toHaveBeenCalledTimes(1);
  });

  it("no check starts while an install is in flight", async () => {
    mockedInstall.mockReturnValue(new Promise(() => {}));
    void runInstall("0.2.0", null, null);
    await flushPromises();
    void runCheck({ silent: false });
    expect(mockedCheck).not.toHaveBeenCalled();
  });

  it("a check that lands after an install starts does not overwrite the installing phase", async () => {
    // The user clicks Install while a manual check is still in flight. The check
    // answers with a different version; that answer must not repaint the screen
    // over the install that is now underway.
    const check = deferred<CheckOutcome>();
    mockedCheck.mockReturnValue(check.promise);
    const install = deferred<void>();
    mockedInstall.mockReturnValue(install.promise);

    const run = runCheck({ silent: false });
    expect(getPhase()).toEqual({ kind: "checking" });

    const installRun = runInstall("0.2.0", "Notes.", null);
    expect(getPhase()).toEqual({ kind: "installing", version: "0.2.0", progress: null });

    check.resolve({ state: "available", version: "0.3.0", notes: null, date: null });
    await run;
    expect(getPhase()).toEqual({ kind: "installing", version: "0.2.0", progress: null });
    // The endpoint did answer, so the check still counts for the cadence.
    expect(getLastCheckedAt()).toBe(NOW);

    install.resolve(undefined);
    await installRun;
    expect(getPhase()).toEqual({ kind: "downloaded", version: "0.2.0" });
  });

  it("a check that fails after an install starts does not overwrite the installing phase", async () => {
    const check = deferred<CheckOutcome>();
    mockedCheck.mockReturnValue(check.promise);
    mockedInstall.mockReturnValue(new Promise(() => {}));

    const run = runCheck({ silent: false });
    void runInstall("0.2.0", null, null);
    check.reject("network:timeout");
    await run;
    expect(getPhase()).toEqual({ kind: "installing", version: "0.2.0", progress: null });
    // A rejected check is not an answer, so it must not stamp the cadence.
    expect(getLastCheckedAt()).toBeNull();
  });
});

describe("runInstall (the user's click)", () => {
  it("paints installing BEFORE the await, then lands on downloaded (macOS/Linux)", async () => {
    const pending = deferred<void>();
    mockedInstall.mockReturnValue(pending.promise);

    const run = runInstall("0.2.0", "Notes.", null);
    expect(getPhase()).toEqual({ kind: "installing", version: "0.2.0", progress: null });

    pending.resolve(undefined);
    await run;
    expect(getPhase()).toEqual({ kind: "downloaded", version: "0.2.0" });
  });

  it("the progress subscription is released once the install settles", async () => {
    const unlisten = vi.fn();
    mockedListen.mockResolvedValue(unlisten);
    mockedInstall.mockResolvedValue(undefined);
    await runInstall("0.2.0", null, null);
    expect(unlisten).toHaveBeenCalledTimes(1);
  });

  it("forwards progress frames into the installing phase", async () => {
    let frame: ((payload: { downloaded: number; total: number | null }) => void) | undefined;
    mockedListen.mockImplementation(async (callback) => {
      frame = callback;
      return () => {};
    });
    const pending = deferred<void>();
    mockedInstall.mockReturnValue(pending.promise);

    void runInstall("0.2.0", null, null);
    await flushPromises();
    frame?.({ downloaded: 4096, total: 8192 });
    expect(getPhase()).toEqual({
      kind: "installing",
      version: "0.2.0",
      progress: { downloaded: 4096, total: 8192 },
    });
  });

  it("a rejected install returns to available with the reason, keeping its notes and release URL", async () => {
    const url = "https://github.com/acme/fulcrum/releases/tag/v0.2.0";
    mockedInstall.mockRejectedValue("install-failed");
    await runInstall("0.2.0", "Fixed.", url);
    expect(getPhase()).toEqual({
      kind: "available",
      version: "0.2.0",
      notes: "Fixed.",
      releaseUrl: url,
      error: expect.stringContaining("install-failed"),
    });
  });

  it("a second install while one is in flight starts no second download", async () => {
    mockedInstall.mockReturnValue(new Promise(() => {}));
    void runInstall("0.2.0", null, null);
    void runInstall("0.2.0", null, null);
    await flushPromises();
    expect(mockedInstall).toHaveBeenCalledTimes(1);
  });
});

describe("restartApp", () => {
  it("paints restarting, and relaunches one beat later (relaunch never returns)", async () => {
    restartApp();
    expect(getPhase()).toEqual({ kind: "restarting" });
    expect(mockedRelaunch).not.toHaveBeenCalled();
    vi.advanceTimersByTime(300);
    expect(mockedRelaunch).toHaveBeenCalledTimes(1);
  });
});

describe("startAutoUpdateCheck — the boot check and the timer", () => {
  it("checks silently at boot, after the settle delay, when a check is due", async () => {
    mockedCheck.mockResolvedValue({ state: "upToDate" });
    const stop = startAutoUpdateCheck();

    vi.advanceTimersByTime(BOOT_DELAY_MS - 1);
    expect(mockedCheck).not.toHaveBeenCalled();

    vi.advanceTimersByTime(1);
    await flushPromises();
    expect(mockedCheck).toHaveBeenCalledTimes(1);
    stop();
  });

  it("skips the boot check when a check already ran inside the last 12 hours", async () => {
    localStorage.setItem(LAST_CHECK_KEY, String(NOW - HOUR));
    const stop = startAutoUpdateCheck();
    vi.advanceTimersByTime(BOOT_DELAY_MS);
    await flushPromises();
    expect(mockedCheck).not.toHaveBeenCalled();
    stop();
  });

  it("re-checks at boot inside the 12-hour window when the last answer carried an offer", async () => {
    // The offer lives only in memory. A relaunch inside the cadence would otherwise
    // start at `idle` and hide the update the last run had found.
    localStorage.setItem(LAST_CHECK_KEY, String(NOW - HOUR));
    localStorage.setItem(OFFER_PENDING_KEY, "true");
    mockedCheck.mockResolvedValue(AVAILABLE_OUTCOME);
    const stop = startAutoUpdateCheck();
    vi.advanceTimersByTime(BOOT_DELAY_MS);
    await flushPromises();
    expect(mockedCheck).toHaveBeenCalledTimes(1);
    expect(getUpdatePending()).toBe(true);
    stop();
  });


  it("re-checks silently every 12 hours while running", async () => {
    localStorage.setItem(LAST_CHECK_KEY, String(NOW - HOUR));
    mockedCheck.mockResolvedValue({ state: "upToDate" });
    const stop = startAutoUpdateCheck();

    vi.advanceTimersByTime(CHECK_INTERVAL_MS - 1);
    await flushPromises();
    expect(mockedCheck).not.toHaveBeenCalled();

    vi.advanceTimersByTime(1);
    await flushPromises();
    expect(mockedCheck).toHaveBeenCalledTimes(1);
    stop();
  });

  it("the cancel function stops both the boot check and the timer", async () => {
    mockedCheck.mockResolvedValue({ state: "upToDate" });
    const stop = startAutoUpdateCheck();
    stop();
    vi.advanceTimersByTime(CHECK_INTERVAL_MS + BOOT_DELAY_MS);
    await flushPromises();
    expect(mockedCheck).not.toHaveBeenCalled();
  });
});

describe("resetUpdateStore", () => {
  it("a check that outlives a reset does not clear the guard of a newer check", async () => {
    // The stale run finishes AFTER a reset and a fresh run has started. Its
    // `finally` must not release the newer run's guard, or a third check could
    // start while the second is still in flight.
    const stale = deferred<{ state: "upToDate" }>();
    mockedCheck.mockReturnValueOnce(stale.promise);
    void runCheck({ silent: false });

    resetUpdateStore();
    const fresh = deferred<{ state: "upToDate" }>();
    mockedCheck.mockReturnValueOnce(fresh.promise);
    void runCheck({ silent: false });
    expect(mockedCheck).toHaveBeenCalledTimes(2);

    stale.resolve({ state: "upToDate" });
    await flushPromises();
    // The fresh check is still in flight, so a third must NOT start.
    void runCheck({ silent: true });
    expect(mockedCheck).toHaveBeenCalledTimes(2);

    fresh.resolve({ state: "upToDate" });
  });

  it("returns to idle, releases an in-flight guard, and tells subscribers", async () => {
    mockedCheck.mockReturnValue(new Promise(() => {}));
    void runCheck({ silent: false });
    expect(getPhase().kind).toBe("checking");

    const listener = vi.fn();
    const off = subscribe(listener);
    resetUpdateStore();
    off();
    expect(getPhase()).toEqual({ kind: "idle" });
    expect(listener).toHaveBeenCalled();

    mockedCheck.mockResolvedValue({ state: "upToDate" });
    await runCheck({ silent: false });
    expect(mockedCheck).toHaveBeenCalledTimes(2);
  });
});
