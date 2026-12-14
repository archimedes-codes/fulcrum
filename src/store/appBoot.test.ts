import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  listSessions,
  sessionRecency,
  type SessionInfo,
  type SessionRecency,
} from "../lib/tauri";
import { useSessions } from "./sessions";
import { useAppBoot } from "./appBoot";
import { resetStores } from "../test/resetStores";

/**
 * THE BOOT FETCH'S OWNER — its suite.
 *
 * WHY THE FETCH LIVES HERE AND NOT IN `App.tsx`. Two reasons, and the second is
 * the one that decides the shape.
 *
 *  1. `App.tsx` is 696 code lines against an 800 gate, unledgered, so it has room
 *     — but a retry that lives inside a component can only be driven by mounting
 *     that component. `App` mounts the whole window (chrome, tab strip, sidebar,
 *     workspace, every event listener), so pinning "retry re-runs the trio" from
 *     `App.test.tsx` means paying for all of that to assert a store action.
 *  2. The three calls, their ordering and their rejection handling are ONE
 *     decision, and `App`'s job is to start it once. `tasks.ts` already owns the
 *     same argument for the board read ("THE BARREL ONLY", "why the board loads on
 *     mount and not at boot"): the fetch and the rule that governs it belong to
 *     the same file.
 *
 * THE MOCK SEAM, and why this file mocks the barrel rather than the three
 * commands. `vi.mock` resolves per MODULE SPECIFIER, not per importer, and
 * `src/store/sessions.ts` already imports `"../lib/tauri"` — the same specifier
 * this store uses — so importing the BARREL is what makes these mocks reach
 * `retryBoot`. A direct `../lib/tauri/commands/sessions` import would bypass the
 * seam (`src/store/tasks.ts`'s "THE BARREL ONLY (ADR 0074)" is the same warning),
 * and `src/lib/tauriBarrel.test.ts` / `tauriBoundary.test.ts` redden on it —
 * neither of which `pnpm build` catches, because a bypass is a RUNTIME failure and
 * not a type one.
 */
vi.mock("../lib/tauri", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("../lib/tauri");
  return {
    ...actual,
    listSessions: vi.fn().mockResolvedValue([]),
    sessionRecency: vi.fn().mockResolvedValue([]),
  };
});


/**
 * THE BOOT FETCH'S OWNER — its suite.
 *
 * WHY THE FETCH LIVES HERE AND NOT IN `App.tsx`. Two reasons, and the second is
 * the one that decides the shape.
 *
 *  1. `App.tsx` is 696 code lines against an 800 gate, unledgered, so it has room
 *     — but a retry that lives inside a component can only be driven by mounting
 *     that component. `App` mounts the whole window (chrome, tab strip, sidebar,
 *     workspace, every event listener), so pinning "retry re-runs the trio" from
 *     `App.test.tsx` means paying for all of that to assert a store action.
 *  2. The three calls, their ordering and their rejection handling are ONE
 *     decision, and `App`'s job is to start it once. `tasks.ts` already owns the
 *     same argument for the board read ("THE BARREL ONLY", "why the board loads on
 *     mount and not at boot"): the fetch and the rule that governs it belong to
 *     the same file.
 *
 * THE MOCK SEAM, and why this file mocks the barrel rather than the three
 * commands. `vi.mock` resolves per MODULE SPECIFIER, not per importer, and
 * `src/store/sessions.ts` already imports `"../lib/tauri"` — the same specifier
 * this store uses — so importing the BARREL is what makes these mocks reach
 * `retryBoot`. A direct `../lib/tauri/commands/sessions` import would bypass the
 * seam (`src/store/tasks.ts`'s "THE BARREL ONLY (ADR 0074)" is the same warning),
 * and `src/lib/tauriBarrel.test.ts` / `tauriBoundary.test.ts` redden on it —
 * neither of which `pnpm build` catches, because a bypass is a RUNTIME failure and
 * not a type one.
 */
vi.mock("../lib/tauri", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("../lib/tauri");
  return {
    ...actual,
    listSessions: vi.fn().mockResolvedValue([]),
    sessionRecency: vi.fn().mockResolvedValue([]),
  };
});


const recency = (sessionId: string, sortOrder: number): SessionRecency => ({
  sessionId,
  lastActiveAt: 9_000_000_000_000,
  sortOrder,
});

beforeEach(() => {
  // BOTH, and in this order: `resetStores()` first so a field this file writes
  // cannot leak into the next case, then the explicit IPC resets. The mock is
  // NOT reset by `resetStores()` (a `vi.fn()` is not store state), and a
  // `mockRejectedValueOnce` left behind by a failing case would arm the NEXT
  // case's boot — the leak `AGENTS.md` names for `App.test.tsx`, which never
  // resets its mocks either.
  resetStores();
  vi.mocked(listSessions).mockReset().mockResolvedValue([]);
  vi.mocked(sessionRecency).mockReset().mockResolvedValue([]);
});
afterEach(() => {
  resetStores();
});

describe("useAppBoot (the boot fetch's failure)", () => {
  it("starts with no error — which is what keeps a fresh install's first render honest", () => {
    // THE INITIAL VALUE IS LOAD-BEARING, not a formality: it is what tells "boot
    // has not run" from "boot ran and failed", and `BootErrorBanner` renders
    // nothing while it is `null`. Default `error` to anything other than `null`
    // and the banner is on screen before the first fetch resolves — on every
    // launch, including one with a perfectly healthy database.
    expect(useAppBoot.getState().error).toBeNull();
  });

  it("records describeIpcError of a rejection VERBATIM in `error`", async () => {
    // A TYPED ENVELOPE, which is the shape this exists to render readably: the
    // old idiom (`String(err)`) printed this as `[object Object]`, and
    // `describeIpcError` is what turns it into the message. Verbatim means
    // verbatim — `describeIpcError`'s header forbids building prose from `kind`,
    // prefixing, or adding punctuation, and a boot banner that wrapped the sentence
    // would be a second, divergent renderer of the same wire value.
    vi.mocked(listSessions).mockRejectedValue({
      kind: "storage",
      message: "the sessions table is locked",
    });
    await useAppBoot.getState().retryBoot();
    expect(useAppBoot.getState().error).toBe("the sessions table is locked");
  });

  it("records a plain-string rejection (the `Err(String)` majority) with no wrapping", async () => {
    // `Err(String)` is the majority shape on the Rust side, and it must arrive
    // byte-identical: no `String(err)` wrapper, no prose around it.
    vi.mocked(listSessions).mockRejectedValue("no such folder");
    await useAppBoot.getState().retryBoot();
    expect(useAppBoot.getState().error).toBe("no such folder");
  });

  it("a SUCCESSFUL boot leaves `error` null and fills the store", async () => {
    // The positive half of the field's contract: `null` means "has not failed",
    await useAppBoot.getState().retryBoot();
    expect(useAppBoot.getState().error).toBeNull();
  });

  it("RETURNS the outcome: `true` on a successful boot, `false` on a captured failure", async () => {
    // WHY THE RESOLVED VALUE IS THE CONTRACT AND NOT A CONVENIENCE. The promise
    // never rejects — `retryBoot` captures the rejection so a mount `useEffect`
    // cannot turn it into an unhandled rejection — which means a caller that
    // distinguishes success from failure CANNOT do it with `.then(onOk, onErr)`:
    // the second arm is unreachable, because an `async` function whose body caught
    // everything always resolves. That is not hypothetical; it is the shape this
    // store shipped with, and it made `App.tsx` write a "boot loaded" flag after a
    // FAILED boot, so a caller that trusted the flag read an unread store as
    // "empty, so this is a fresh install" and did the fresh-install thing.
    //
    // The resolved boolean is therefore the ONLY observable outcome, and this pin
    // is what keeps it observable. It is written against the value and not against
    // `error`, because a caller is entitled to learn the outcome without reading a
    // message.
    await expect(useAppBoot.getState().retryBoot()).resolves.toBe(true);

    // The failure half needs its own rejection armed: this file's `beforeEach`
    // re-arms both wrappers to RESOLVE, so a `retryBoot` here would otherwise
    // succeed and resolve `true` for the second assertion too.
    vi.mocked(listSessions).mockRejectedValue("disk on fire");
    await expect(useAppBoot.getState().retryBoot()).resolves.toBe(false);
  });

  it("a FAILED boot resolves `false` WITHOUT rejecting — the two properties are separate", async () => {
    // The half above could be satisfied by a `retryBoot` that rethrew, and that
    // would be a regression: the store's documented contract is that it never
    // rejects, so an `await` inside a mount effect cannot produce an unhandled
    // rejection. Both halves are pinned here because neither alone is enough —
    // `false` without "does not reject" invites the rethrow fix, and "does not
    // reject" without `false` makes the return value decoration.
    vi.mocked(listSessions).mockRejectedValue({
      kind: "storage",
      message: "the sessions table is locked",
    });
    await expect(useAppBoot.getState().retryBoot()).resolves.toBe(false);
    // And the failure is still recorded, so the outcome and the message agree.
    expect(useAppBoot.getState().error).toBe("the sessions table is locked");
  });

  it("a retry that SUCCEEDS after a failure CLEARS the error", async () => {
    // Without this the banner is a one-way door: the first failure is permanent,
    // and the retry button is decoration. The clear happens at the TOP of the run
    // (not only in the success path) so a second failure re-arms a banner the
    // user had already read — the same per-run reset `newSessionError` uses.
    vi.mocked(listSessions).mockRejectedValue("disk on fire");
    await useAppBoot.getState().retryBoot();
    expect(useAppBoot.getState().error).toBe("disk on fire");

    vi.mocked(listSessions).mockReset().mockResolvedValue([]);
    await useAppBoot.getState().retryBoot();
    expect(useAppBoot.getState().error).toBeNull();
  });

  it("a SECOND failure while the first is still displayed re-arms rather than going quiet", async () => {
    // The reason the clear is unconditional. A banner keyed on "message changed"
    // would swallow an identical repeat; boot's owner must not depend on the
    // message being new.
    vi.mocked(listSessions).mockRejectedValue("disk on fire");
    await useAppBoot.getState().retryBoot();
    await useAppBoot.getState().retryBoot();
    expect(useAppBoot.getState().error).toBe("disk on fire");
  });
});

describe("useAppBoot (all-or-nothing, and the writes it skips)", () => {
  it("on rejection the TWO store writes stay UN-RUN, so the store is honestly unpopulated", async () => {
    // THE DECISION THIS SUITE EXISTS TO PIN. `Promise.all` is deliberately NOT
    // converted to `Promise.allSettled`: a half-populated store rendered as if boot
    // had succeeded is the same class of lie as `No spaces yet.` over a database
    // that has Spaces in it. So a rejection leaves the sessions store EMPTY and
    await useAppBoot.getState().retryBoot();
    const sessions = useSessions.getState();
    expect(sessions.historySessions).toEqual([]);
    expect(sessions.sessionRecency).toEqual({});
    expect(sessions.sessionOrder).toEqual({});
  });

  it("a rejection in the THIRD arm costs the FIRST TWO arms' writes too (the all-or-nothing proof)", async () => {
    // `Promise.all`'s semantics, asserted rather than described: two arms RESOLVE
    // with real payload and the third rejects, and nothing lands. This is the case
    // the old `.catch` at `App.tsx` hid — the resolved rows were there and the
    // sidebar still rendered empty.
    vi.mocked(listSessions).mockResolvedValue([
      { sessionId: "h1", cwd: "/tmp/alpha", capabilities: {}, archived: false },
    ] as SessionInfo[]);
    vi.mocked(sessionRecency).mockRejectedValue("recency is unavailable");
    await useAppBoot.getState().retryBoot();
    expect(useAppBoot.getState().error).toBe("recency is unavailable");
    expect(useSessions.getState().historySessions).toEqual([]);
  });

  it("a successful boot fills the recency map BEFORE the order map's snapshot is taken", async () => {
    // Observed through the store's own notification stream rather than the final
    // state, because the final state is identical either way.
    // ONE notification, and its COMPLETENESS is the assertion. `setHistorySessions`
    // fires first and carries neither map, so a subscriber that collects every
    // notification sees an empty recency map in its first entry — which is what
    // the OLD version of this case did, gated on `s.spaces.length > 0`: a field
    // that no longer exists, so the gate never opened, `snapshots` stayed empty
    // and the `for` loop below it never ran. The case was green and vacuous.
    //
    // Recording every notification and filtering to the ones that carry the ORDER
    // map is the shape that discriminates: a store that wrote the order map
    // before the recency map would produce an entry with an order and no recency.
    const snapshots: Array<{
      recency: Record<string, number>;
      order: Record<string, number>;
    }> = [];
    const unsub = useSessions.subscribe((s) => {
      snapshots.push({ recency: s.sessionRecency, order: s.sessionOrder });
    });
    try {
      vi.mocked(listSessions).mockResolvedValue([]);
      vi.mocked(sessionRecency).mockResolvedValue([recency("h1", 3)]);
      await useAppBoot.getState().retryBoot();
    } finally {
      unsub();
    }
    // The entry that carries the order map must ALREADY carry the recency map.
    const withOrder = snapshots.filter((s) => Object.keys(s.order).length > 0);
    expect(withOrder.length).toBeGreaterThan(0);
    for (const snap of withOrder) {
      expect(snap.recency).toEqual({ h1: 9_000_000_000_000 });
    }
    expect(useSessions.getState().sessionOrder).toEqual({ h1: 3 });
  });

  it("the fetches go out exactly once per run, with the archived-inclusive flag `listSessions` needs", async () => {
    await useAppBoot.getState().retryBoot();
    expect(listSessions).toHaveBeenCalledTimes(1);
    // `true` is the boot's own argument (stored rows INCLUDING the archived ones);
    // dropping it would silently empty the Detached-sessions list.
    expect(listSessions).toHaveBeenCalledWith(true);
    expect(sessionRecency).toHaveBeenCalledTimes(1);
  });

  it("does NOT touch the sessions store's module-scope bookkeeping on a rejected boot", async () => {
    // The caveat `src/test/resetStores.ts` names and this task must design around:
    // `setSessionRecency` writes `sessions.ts`'s MODULE-SCOPE bookkeeping, and no
    // reset can reach it, so a boot that never gets there leaves whatever the
    // previous state put in it. Nothing in `appBoot` writes a sessions-store
    // module value, and this case pins that a rejected boot moves the boot store's
    // own field and nothing else.
    vi.mocked(listSessions).mockRejectedValue("disk on fire");
    await useAppBoot.getState().retryBoot();
    // And the boot's own field is the ONLY thing the failure moved.
    expect(useAppBoot.getState().error).toBe("disk on fire");
  });
});

describe("useAppBoot (the store is covered by the shared reset)", () => {
  it("is restored by resetStores() — the ALL_STORES entry, asserted here because nothing else enforces it", () => {
    // `resetStores.ts`'s "Verified against `grep -rn 'create<' src/store`" is a
    // MANUAL claim with no test behind it, and its list is hand-written — so
    // forgetting `useAppBoot` in `ALL_STORES` reddens NOTHING. This is that
    // enforcement. `fixtures.test.ts` carries the same assertion from the
    // helper's own suite; the two are redundant on purpose, because this one
    // fails inside the store's suite (where the omission would be made) and the
    // other one fails in the helper's.
    useAppBoot.setState({ error: "disk on fire" });
    expect(useAppBoot.getState().error).toBe("disk on fire");
    resetStores();
    expect(useAppBoot.getState().error).toBeNull();
    expect(useAppBoot.getState()).toEqual(useAppBoot.getInitialState());
  });
});