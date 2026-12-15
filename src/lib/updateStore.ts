/**
 * The updater's SHARED store — the one process-level holder of the update phase.
 *
 * It used to live at module scope inside `UpdateSection.tsx`, which made it a
 * private detail of one Settings arm. Two things now read the same truth from
 * outside that arm: the Settings door and the Updates menu entry carry the
 * "update available" dot (ADR 0121), and `App` runs the 12-hour background check
 * whether or not Settings is mounted. A phase that only a mounted component can
 * see cannot drive either, so the store moved here.
 *
 * The shape is deliberately the bare React external-store triad: a mutable
 * `phase`, a `Set` of listeners, and `subscribe`/`get` for
 * `useSyncExternalStore` (the idiom `lib/newSpaceDialogState.ts` shares). The
 * in-flight guards (`checkRun` for a check, `installInFlight` for an install)
 * protect the state they sit beside; a guard that dies with a component guards
 * nothing, and the install guard is the front door to the Rust `InstallClaim`,
 * which refuses a second install regardless.
 *
 * Writes are safe while no component is mounted: the install closure keeps
 * calling `setPhase` after its section is gone, and notifying an empty listener
 * set is the no-op it should be. Unmounting never cancels the bookkeeping, which
 * is the property the store exists to provide.
 *
 * THE BACKGROUND CHECK (ADR 0121) is the second kind of caller. It is SILENT:
 * it never paints `checking`, never paints a failure, and records a timestamp
 * only when the endpoint actually answered. An offline boot must look exactly
 * like no check happened. Only the user's click may surface `checkFailed`.
 * Download and install stay strictly manual — nothing here ever downloads.
 */

import { describeIpcError } from "./ipcError";
import { checkUpdate, installUpdate, listenUpdateProgress, relaunchApp, type UpdateProgress } from "./update";

/**
 * The updater's phases (ADR 0053's three-way check result, drawn).
 *
 * `checkFailed` is a SEPARATE phase from `upToDate` and must stay one: the
 * plugin swallows a non-2xx from the update endpoint into `ReleaseNotFound`, so
 * a 404 — which is exactly what a repository with no published release returns —
 * reaches here as a typed rejection. Fold it into "up to date" and every
 * installed client with a broken endpoint reports itself current forever.
 *
 * `installing` is terminal on Windows: the Rust command exits the process once
 * the NSIS installer is launched, so nothing after that `await` is ever
 * observed. `downloaded` exists for the platforms that DO return (macOS/Linux),
 * where the app is still running on the OLD binary and the user has to relaunch.
 *
 * `available.releaseUrl` is the GitHub release page, or `null` when the endpoint
 * is not a GitHub release URL (ADR 0121). It is never a failure.
 */
export type Phase =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "upToDate" }
  | {
      kind: "available";
      version: string;
      notes: string | null;
      releaseUrl: string | null;
      error: string | null;
    }
  | { kind: "checkFailed"; error: string }
  | { kind: "installing"; version: string; progress: UpdateProgress | null }
  | { kind: "downloaded"; version: string }
  | { kind: "restarting" };

/** The silent background check's cadence (ADR 0121). */
export const CHECK_INTERVAL_MS = 12 * 60 * 60 * 1000;

/** How long after launch the first background check waits, so boot is not contended. */
export const BOOT_DELAY_MS = 5_000;

/** The `localStorage` key for the instant of the last answered check. */
export const LAST_CHECK_KEY = "fulcrum:lastUpdateCheckAt";

/** The `localStorage` key for the opt-out. Absent means ON. */
export const AUTO_CHECK_KEY = "fulcrum:autoCheckUpdates";

/**
 * The `localStorage` key that remembers an offer was on the table when the last
 * run closed. The offer itself lives only in memory, so a relaunch inside the
 * 12-hour window would otherwise start at `idle` and hide the update. Present
 * means "re-check at boot even inside the cadence"; the endpoint then answers
 * with the truth, so a stale flag costs one request, never a wrong answer.
 */
export const OFFER_PENDING_KEY = "fulcrum:updateOfferPending";


const IDLE: Phase = { kind: "idle" };

/**
 * The phases a SILENT check may run from. Anything else (a check or install in
 * progress, a download waiting on a restart, the restart itself) is a state the
 * background check must never overwrite.
 */
const SILENT_OK: ReadonlySet<Phase["kind"]> = new Set(["idle", "upToDate", "available", "checkFailed"]);

let phase: Phase = IDLE;
/**
 * The check in flight, if any. A manual click that arrives mid-flight joins this
 * promise rather than being dropped, so it can wait for and report the result.
 */
let checkRun: Promise<void> | null = null;
/**
 * Whether the in-flight check reports its failure to the user. True for a manual
 * click, and flipped on when a manual click joins a silent check.
 */
let checkReportsToUser = false;
let installInFlight = false;
/**
 * The last answered check, as recorded THIS run. `null` means "not recorded this
 * run", and the persisted value is the answer then — so a fresh process reads
 * its cadence from storage, exactly as a restart should.
 */
let lastChecked: number | null = null;
const listeners = new Set<() => void>();

/** Records whether an offer is on the table, for the next launch's boot check. */
function recordOfferPending(pending: boolean): void {
  try {
    if (pending) localStorage.setItem(OFFER_PENDING_KEY, "true");
    else localStorage.removeItem(OFFER_PENDING_KEY);
  } catch {
    // Storage unavailable: the boot check falls back to the 12-hour cadence alone.
  }
}

/** Reads the persisted last-check instant. A malformed or absent value is "never". */
function readLastChecked(): number | null {
  try {
    const raw = localStorage.getItem(LAST_CHECK_KEY);
    if (raw === null) return null;
    const value = Number(raw);
    return Number.isFinite(value) ? value : null;
  } catch {
    return null;
  }
}

/** Records an answered check: the in-memory copy, and the persisted one for the next launch. */
function recordChecked(at: number): void {
  lastChecked = at;
  try {
    localStorage.setItem(LAST_CHECK_KEY, String(at));
  } catch {
    // Storage unavailable: the in-memory copy still gates this session.
  }
  notify();
}

/** Reads the current phase (the `useSyncExternalStore` snapshot). */
export function getPhase(): Phase {
  return phase;
}

/** Subscribes to changes; the returned fn is the unsubscribe. */
export function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** Fans out to every listener. A copy: a listener that unsubscribes mid-fan-out must not skip a sibling. */
function notify(): void {
  for (const listener of [...listeners]) listener();
}

/** Writes the phase and notifies — the only writer of `phase` in this module. */
function setPhase(next: Phase | ((current: Phase) => Phase)): void {
  phase = typeof next === "function" ? next(phase) : next;
  notify();
}

/** The instant of the last check that ANSWERED (a rejected check does not count). */
export function getLastCheckedAt(): number | null {
  return lastChecked ?? readLastChecked();
}

/** Whether an offer is on the table: the dot, and the install button, both key off this. */
export function getUpdatePending(): boolean {
  return phase.kind === "available" || phase.kind === "downloaded";
}

/**
 * Whether the user has the background check enabled (default ON, ADR 0121).
 *
 * Read straight from storage, not from memory: the toggle lives in the
 * Settings page, and a `localStorage` read is the single source the boot effect
 * and the Settings row both agree on.
 */
export function getAutoCheck(): boolean {
  try {
    return localStorage.getItem(AUTO_CHECK_KEY) !== "false";
  } catch {
    return true;
  }
}

/** Persists the opt-out and notifies, so the App effect and the Settings row both hear it. */
export function setAutoCheck(enabled: boolean): void {
  try {
    localStorage.setItem(AUTO_CHECK_KEY, enabled ? "true" : "false");
  } catch {
    // Storage refused the write: the preference reads back as it was. The App
    // effect and the Settings row both read storage, so they stay in agreement.
  }
  notify();
}

/** Whether the last run closed with an offer on the table (see `OFFER_PENDING_KEY`). */
function offerPendingAtBoot(): boolean {
  try {
    return localStorage.getItem(OFFER_PENDING_KEY) === "true";
  } catch {
    return false;
  }
}

/**
 * Whether a silent check is due at `now`.
 *
 * A recorded instant in the FUTURE is not trusted: a clock that moved backwards
 * would otherwise suppress checks until it caught up, possibly for days. An
 * untrustworthy record counts as no record.
 */
export function isCheckDue(now: number = Date.now()): boolean {
  const last = getLastCheckedAt();
  if (last === null || last > now) return true;
  return now - last >= CHECK_INTERVAL_MS;
}

/**
 * Asks the endpoint whether there is anything newer.
 *
 * `silent` is the background path (ADR 0121): it never paints `checking`, never
 * paints `checkFailed`, and swallows its own errors. It may also only run from
 * the phases in `SILENT_OK`, so a background check cannot overwrite an install
 * or a download that is already underway.
 *
 * A manual check (the button) always reports what it found, including a failure.
 * If a silent check is already in flight, a manual check JOINS it: it paints
 * `checking`, awaits the same request, and reports the result — so the click is
 * never silently dropped. Joining a silent check flips it to report to the user.
 */
export function runCheck(opts: { silent: boolean }): Promise<void> {
  if (installInFlight) return Promise.resolve();
  if (checkRun) {
    if (!opts.silent) {
      checkReportsToUser = true;
      setPhase({ kind: "checking" });
    }
    return checkRun;
  }
  if (opts.silent && !SILENT_OK.has(phase.kind)) return Promise.resolve();

  checkReportsToUser = !opts.silent;
  if (!opts.silent) setPhase({ kind: "checking" });
  const run: Promise<void> = performCheck().finally(() => {
    // Identity-checked: a run that outlives `resetUpdateStore` must not clear
    // a newer run's guard.
    if (checkRun === run) checkRun = null;
  });
  checkRun = run;
  return run;
}

/**
 * Whether an install has begun and not yet settled back to an offer. While this
 * holds, the phase belongs to the install, and no check outcome may overwrite it.
 */
function installIsUnderway(): boolean {
  return installInFlight || phase.kind === "installing" || phase.kind === "downloaded" || phase.kind === "restarting";
}

/**
 * The request and its outcome. Reads `checkReportsToUser` when the answer lands,
 * so a manual click that joins mid-flight is honoured.
 *
 * If an install began while the request was in flight, the outcome is still
 * recorded (a check that answered counts for the cadence), but it never paints
 * over `installing` / `downloaded` / `restarting`. The install owns the phase.
 */
async function performCheck(): Promise<void> {
  try {
    const outcome = await checkUpdate();
    // The endpoint answered, so the check counts for the cadence whatever the answer.
    recordChecked(Date.now());
    if (installIsUnderway()) return;
    if (outcome.state === "upToDate") {
      // The endpoint says nothing is newer, so no offer is pending for the next launch.
      recordOfferPending(false);
      // A silent "nothing new" must not hide an update the user has already been
      // shown (a stale answer from a later check must not erase an earlier offer).
      if (checkReportsToUser || phase.kind === "idle" || phase.kind === "checkFailed") {
        setPhase({ kind: "upToDate" });
      }
    } else {
      recordOfferPending(true);
      setPhase((current) => ({
        kind: "available",
        version: outcome.version,
        notes: outcome.notes,
        releaseUrl: outcome.releaseUrl ?? null,
        // A silent re-check of the offer the user is already looking at must not
        // erase that offer's install failure. A new version, or a check the user
        // is waiting on, starts clean.
        error:
          !checkReportsToUser && current.kind === "available" && current.version === outcome.version
            ? current.error
            : null,
      }));
    }
  } catch (error) {
    // A rejected check is not an answer, so it records nothing. A failure that
    // lands during an install must not paint `checkFailed` over the install.
    if (!checkReportsToUser || installIsUnderway()) return;
    // The typed code (`release-not-found`, `network:…`) is the diagnostic; the
    // sentence is the human half. Not a "you are current".
    setPhase({ kind: "checkFailed", error: describeIpcError(error) });
  }
}

/**
 * Downloads and installs `version` — the user's click, and never the timer.
 *
 * On Windows the promise NEVER resolves (the installer exits the process), so
 * `installing` is painted BEFORE the await and is the last state the user sees
 * there. On macOS/Linux it lands on `downloaded` and waits for an explicit restart.
 */
export async function runInstall(
  version: string,
  notes: string | null,
  releaseUrl: string | null,
): Promise<void> {
  if (installInFlight) return;
  installInFlight = true;
  setPhase({ kind: "installing", version, progress: null });
  let unlisten: (() => void) | null = null;
  try {
    // Subscribe before downloading, so the first chunk has somewhere to land. The
    // subscription belongs to THIS closure, not to any mounted component.
    unlisten = await listenUpdateProgress((progress) => {
      setPhase((current) => (current.kind === "installing" ? { ...current, progress } : current));
    });
    await installUpdate();
    setPhase({ kind: "downloaded", version });
  } catch (error) {
    // A Linux deb/pkexec failure can land here AFTER a complete download. Back to
    // `available` with the reason — retryable, and deliberately not the
    // check-failed sentence (the server was reachable).
    setPhase({
      kind: "available",
      version,
      notes,
      releaseUrl,
      error: describeIpcError(error),
    });
  } finally {
    installInFlight = false;
    unlisten?.();
  }
}

/**
 * Relaunches into the freshly installed build. Paints `restarting` first and
 * defers the call one beat, because `relaunch_app` never returns — a synchronous
 * call would take the process down before that state reached the screen.
 */
export function restartApp(): void {
  setPhase({ kind: "restarting" });
  window.setTimeout(() => {
    void relaunchApp();
  }, 300);
}

/**
 * Starts the background check: once after the boot delay if a check is due, and
 * then every 12 hours while the app runs. Returns the cancel function.
 *
 * Called from `App` only while the auto-check preference is ON, so a disabled
 * install makes no request at all.
 */
export function startAutoUpdateCheck(): () => void {
  const boot = window.setTimeout(() => {
    // An offer the last run left pending is checked at boot even inside the
    // cadence, so the Install affordance returns without waiting out the window.
    if (isCheckDue() || offerPendingAtBoot()) void runCheck({ silent: true });
  }, BOOT_DELAY_MS);
  const every = window.setInterval(() => {
    void runCheck({ silent: true });
  }, CHECK_INTERVAL_MS);
  return () => {
    window.clearTimeout(boot);
    window.clearInterval(every);
  };
}

/**
 * Back to `idle` with no in-flight guards and no recorded check.
 *
 * No production caller — a real process gets a fresh module on every launch,
 * which is exactly what this emulates. Tests need it because the store holds
 * state across renders and cases.
 */
export function resetUpdateStore(): void {
  phase = IDLE;
  checkRun = null;
  checkReportsToUser = false;
  installInFlight = false;
  lastChecked = null;
  // Notify, but do NOT clear the listener set: a subscriber that is still mounted
  // must re-read the idle snapshot, and dropping it would detach a live component
  // silently. An unmounted component has already unsubscribed on its own.
  notify();
}
