import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import BootErrorBanner from "./BootErrorBanner";
import { listSessions, sessionRecency } from "../lib/tauri";
import { useAppBoot } from "../store/appBoot";
import { resetStores } from "../test/resetStores";

/**
 * THE BOOT FAILURE SURFACE — the banner `App` mounts beside `NewSessionErrorBanner`.
 *
 * `getByTestId`, NEVER `getByRole("alert")`, and that is a rule rather than a
 * preference: `IpcErrorLine.tsx`'s own header warns that a second `IpcErrorLine`
 * in one tree makes a `getByRole("alert")` throw on multiple matches, and this
 * banner renders one. `App.test.tsx`'s
 * "the user can read the reason while the Settings page is up" case already says
 * the same thing about its own banner ("the workspace's own surfaces can carry
 * live regions too, and this asserts WHICH node speaks") — this file inherits
 * that reasoning for the node it owns.
 */
vi.mock("../lib/tauri", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("../lib/tauri");
  return {
    ...actual,
    listSessions: vi.fn().mockResolvedValue([]),
    sessionRecency: vi.fn().mockResolvedValue([]),
  };
});

beforeEach(() => {
  resetStores();
  vi.mocked(listSessions).mockReset().mockResolvedValue([]);
  vi.mocked(sessionRecency).mockReset().mockResolvedValue([]);
});

describe("BootErrorBanner (the labelled reason boot failed)", () => {
  it("renders NOTHING while boot has not failed — no empty alert region in the tree", () => {
    // The shape `IpcErrorLine.test.tsx` establishes for a falsy error, and the
    // reason no `{error && …}` guard is needed at this call site: `IpcErrorLine`
    // returns `null` itself, so the wrapper renders nothing at all.
    const { container } = render(<BootErrorBanner />);
    expect(container.firstChild).toBeNull();
    expect(screen.queryByTestId("boot-error")).toBeNull();
  });

  it("names the failure once the store carries one", () => {
    useAppBoot.setState({ error: "the spaces table is locked" });
    render(<BootErrorBanner />);
    expect(screen.getByTestId("boot-error")).toBeTruthy();
    expect(screen.getByTestId("boot-error").textContent).toContain(
      "the spaces table is locked",
    );
  });

  it("carries the failure in a `role=\"alert\"` — the live region a screen reader hears", () => {
    useAppBoot.setState({ error: "the spaces table is locked" });
    render(<BootErrorBanner />);
    // ONE assertion inside this file's own isolated tree, where the multiple-match
    // hazard above cannot arise. The point is that the reason is ANNOUNCED, not
    // merely painted: the failure `IpcErrorLine` exists for.
    expect(screen.getByRole("alert").textContent).toContain(
      "the spaces table is locked",
    );
  });

  it("offers a retry, and clicking it runs the boot fetch ONCE", () => {
    useAppBoot.setState({ error: "disk on fire" });
    render(<BootErrorBanner />);
    const retry = screen.getByTestId("boot-retry");
    expect(retry.getAttribute("aria-label")).toMatch(/retry/i);
    fireEvent.click(retry);
    expect(listSessions).toHaveBeenCalledTimes(1);
    expect(sessionRecency).toHaveBeenCalledTimes(1);
  });

  it("the retry goes through `retryBoot`, so a store-level retry and this button cannot diverge", async () => {
    // The end-to-end half: a hand-seeded `error` is cleared by the REAL action,
    // which is what makes the banner disappear. A banner whose button called a
    // local `set({ error: null })` would pass the click-count assertion above and
    // still leave the store lying.
    //
    // `act` around the click because the handler is a FIRE-AND-FORGET action:
    // `retryBoot` clears `error` synchronously and then awaits the trio, so the
    // store write lands outside React's batching unless the click is wrapped. The
    // assertions after it are synchronous on purpose — asserting the banner is
    // GONE cannot be written as `findByTestId`, which would wait for the very node
    // the fix removes.
    useAppBoot.setState({ error: "disk on fire" });
    render(<BootErrorBanner />);
    act(() => {
      fireEvent.click(screen.getByTestId("boot-retry"));
    });
    expect(listSessions).toHaveBeenCalledTimes(1);
    expect(useAppBoot.getState().error).toBeNull();
    expect(screen.queryByTestId("boot-error")).toBeNull();
    expect(screen.queryByTestId("boot-retry")).toBeNull();
  });

  it("a retry that FAILS AGAIN keeps the banner up, with the new reason", async () => {
    // The reason the store clears `error` at the TOP of the run rather than only on
    // success: a repeat of the same sentence must still be a fresh announcement,
    // and a different one must replace it. TWO `act` flushes, because the run's
    // observable shape is clear-then-fail: the first settles the `error: null` set
    // (the banner goes away) and the second lands the rejection's `set`.
    vi.mocked(sessionRecency).mockRejectedValue("disk on fire");
    useAppBoot.setState({ error: "an earlier reason" });
    render(<BootErrorBanner />);
    act(() => {
      fireEvent.click(screen.getByTestId("boot-retry"));
    });
    await act(async () => {
      await Promise.resolve();
    });
    expect(screen.getByTestId("boot-error").textContent).toContain(
      "disk on fire",
    );
  });

  it("renders NOTHING when boot succeeds, so a healthy launch gains no strip", () => {
    // The negative half of "mounted at the app root": the component never
    // unmounts, so it must not grow a permanent element for the 99% of launches
    // whose boot resolves. No retry button either — a control for a failure that
    // has not happened is the same affordance-less dead end this banner exists to
    // remove, mirrored.
    render(<BootErrorBanner />);
    expect(screen.queryByTestId("boot-error")).toBeNull();
    expect(screen.queryByTestId("boot-retry")).toBeNull();
  });

  it("a caller's `onRetry` WINS, so `App` can re-arm the local flag it owns", () => {
    // The prop's whole reason to exist: `App`'s retry has to do TWO things — run
    // the store's fetch and raise the nonce that re-runs the mount effect owning
    // `bootSpacesLoaded` — and a store action cannot raise another component's
    // state. Pinned here because the DEFAULT is the store action, so a wiring
    // mistake at the call site would be invisible otherwise: the button would
    // still work, just not completely.
    const onRetry = vi.fn();
    useAppBoot.setState({ error: "disk on fire" });
    render(<BootErrorBanner onRetry={onRetry} />);
    act(() => {
      fireEvent.click(screen.getByTestId("boot-retry"));
    });
    expect(onRetry).toHaveBeenCalledTimes(1);
    // And the store's own action did NOT run behind it — the prop REPLACES the
    // default rather than wrapping it, which is what makes `App`'s nonce the single
    // trigger for the whole run.
    expect(listSessions).not.toHaveBeenCalled();
  });
});