import { describe, expect, it } from "vitest";
import type { AppView } from "./appView";

/**
 * THE ENUMERATION PIN for `App`'s content-area view union.
 *
 * A `satisfies Record<AppView, true>` object literal is checked by the compiler,
 * not by vitest: it reddens `tsc` when an arm is ADDED without a key here, and
 * when an arm's key is REMOVED from the union. That is the whole value of this
 * file, and it is why the assertions below are trivial — a file with zero `it`
 * blocks is a file vitest reports as failed, not as passed.
 *
 * What this file CANNOT do is prove `App` routes every arm. `App`'s ternary keeps
 * the mail pane as its implicit `else`, so a widened union with no arm paints the
 * mail pane with a green build; a prop a component ignores is not a type error
 * either. Those need runtime pins, and they belong wherever the surface is
 * rendered — not in a `lib/` module that imports nothing.
 *
 * The union has ONE member now (`"settings"`). `"workspace"` — the coding
 * transcript — plus `"board"`, `"workflows"` and `"scratchpad"` went with the
 * Spaces and Chat modes, which is the entire reason this pin still has work to
 * do: an enumeration of one is an enumeration that a second arm can widen
 * silently.
 */
const ALL_VIEWS = {
  settings: true,
} satisfies Record<AppView, true>;

const VIEW_NAMES = Object.keys(ALL_VIEWS).sort();

describe("the App view union", () => {
  it("enumerates the one arm the app routes", () => {
    expect(VIEW_NAMES).toEqual(["settings"]);
  });

  it("has no excess key — every name here is a real arm", () => {
    // A name that is NOT in the union is a key this pin invented, and the
    // `satisfies` above is what reddens it. This assertion names the mistake
    // instead of leaving a bare type error to be guessed at.
    const arms: AppView[] = ["settings"];
    for (const name of VIEW_NAMES) {
      expect(arms).toContain(name);
    }
  });
});
