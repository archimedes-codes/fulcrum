import { beforeEach, describe, expect, it } from "vitest";
import {
  useAppMode,
  type AppMode,
} from "./appMode";
import { resetStores } from "../test/resetStores";

/**
 * The MEMBER PIN for the `AppMode` union — the compile-time ratchet
 * `src/lib/appView.test.ts` holds over `AppView` and `AppMode` did NOT have.
 *
 * WHY THIS EXISTS. `AppMode` had NO member pin anywhere in the tree (no
 * `satisfies Record<AppMode, true>`, unlike `AppView`'s), so widening it from
 * two members to three was caught only where a widened type happens to be
 * REQUIRED — and nowhere else. The one that matters was `ModeSwitcher`'s column
 * count, a BINARY ternary (`segments.length === 2 ? "grid-cols-2" :
 * "grid-cols-3"`) that would have rendered four buttons in a three-column grid
 * with a green `tsc` and a plausible DOM. `ModeSwitcher` is GONE with the Spaces
 * and Chat modes, and the green-build blind spot it was catching went with it —
 * but the pin is worth MORE now, not less, for a different reason.
 *
 * THE UNION HAS ONE MEMBER. A `satisfies Record<AppMode, true>` object that
 * spells `"mail"` is the only thing in the tree that says so at COMPILE time:
 * without it, a second mode added to the union would widen `App`'s `mode ===
 * "mail"` guard to a comparison that still compiles, and nothing would notice.
 * That is the same argument `lib/appView.ts`'s header makes for keeping a
 * one-member UNION rather than deleting it, and this file is its ratchet.
 *
 * The runtime assertions below are the trivial half, kept because a file with
 * zero `it` blocks is a file vitest reports as failed, not as passed.
 */
const ALL_MODES = {
  mail: true,
} satisfies Record<AppMode, true>;

const MODE_NAMES = Object.keys(ALL_MODES).sort();

beforeEach(() => {
  resetStores();
});

describe("the AppMode union", () => {
  it("enumerates the one mode the client has", () => {
    // Spelled out as a sorted list rather than only a length, so a failure names
    // the member that appeared or vanished instead of reporting `1 !== 2`.
    expect(MODE_NAMES).toEqual(["mail"]);
  });

  it("has exactly one member", () => {
    // The count is the second half of the pin above: `ALL_MODES` is
    // `satisfies Record<AppMode, true>`, so a widened union is a COMPILE error
    // here, and this assertion is the runtime record of how many members that
    // compile-time object spells.
    expect(MODE_NAMES).toHaveLength(1);
  });
});

describe("useAppMode", () => {
  it("initialises with mail mode, closed sidecar, null pendingSettingsSection, and 0 returnToWorkspaceNonce", () => {
    const state = useAppMode.getState();
    expect(state.mode).toBe("mail");
    expect(state.mailSidecarOpen).toBe(false);
    expect(state.pendingSettingsSection).toBeNull();
    expect(state.returnToWorkspaceNonce).toBe(0);
  });

  it("setMode still accepts the one mode, and is the seam a second one would return to", () => {
    // THE ACTION SURVIVES THE UNION IT SETS. `setMode` is kept because the TYPE
    // is kept: the day a second mode returns, the change lands in the union and
    // every caller of `setMode` keeps compiling. What is GONE is the launch
    // machinery that made the action non-obvious — `modeChosen` and
    // `applyLaunchMode` existed to tell "the user clicked Spaces" from "nobody
    // clicked anything", because both read `"spaces"`. With one mode there is no
    // ambiguity to track, so this is now a plain setter pinned to a no-op.
    useAppMode.getState().setMode("mail");
    expect(useAppMode.getState().mode).toBe("mail");
  });

  it("sets and toggles mailSidecarOpen", () => {
    useAppMode.getState().setMailSidecarOpen(true);
    expect(useAppMode.getState().mailSidecarOpen).toBe(true);
    useAppMode.getState().toggleMailSidecar();
    expect(useAppMode.getState().mailSidecarOpen).toBe(false);
    useAppMode.getState().toggleMailSidecar();
    expect(useAppMode.getState().mailSidecarOpen).toBe(true);
  });

  it("sets and clears pendingSettingsSection", () => {
    useAppMode.getState().requestSettingsSection("email");
    expect(useAppMode.getState().pendingSettingsSection).toBe("email");
    useAppMode.getState().clearPendingSettingsSection();
    expect(useAppMode.getState().pendingSettingsSection).toBeNull();
  });

  it("increments returnToWorkspaceNonce on each requestReturnToWorkspace call", () => {
    useAppMode.getState().requestReturnToWorkspace();
    expect(useAppMode.getState().returnToWorkspaceNonce).toBe(1);
    useAppMode.getState().requestReturnToWorkspace();
    expect(useAppMode.getState().returnToWorkspaceNonce).toBe(2);
  });

  it("is restored by resetStores()", () => {
    useAppMode.getState().setMode("mail");
    useAppMode.getState().setMailSidecarOpen(true);
    useAppMode.getState().requestSettingsSection("email");
    useAppMode.getState().requestReturnToWorkspace();

    resetStores();

    expect(useAppMode.getState()).toEqual(useAppMode.getInitialState());
    expect(useAppMode.getState().mode).toBe("mail");
    expect(useAppMode.getState().mailSidecarOpen).toBe(false);
    expect(useAppMode.getState().pendingSettingsSection).toBeNull();
    expect(useAppMode.getState().returnToWorkspaceNonce).toBe(0);
  });
});

