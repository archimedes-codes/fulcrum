/**
 * `App`'s content-area **view union** — the ONE declaration of it.
 *
 * It used to be `"workspace" | "settings" | "board" | "workflows" |
 * "scratchpad"`: five arms, of which four were the Spaces/Chat surfaces (the
 * Task board, the Workflows canvas and the Chat tenant's scratchpad) and one
 * was the coding workspace's transcript. All four of those are gone with their
 * modes, so the union is what is left of the app's navigation.
 *
 * ## Why this module exists and what it deliberately is not
 *
 * A pure type, no store, no components, no runtime import of any kind —
 * `src/lib/layerBoundary.test.ts` forbids a `lib/` module RUNTIME-importing
 * `store/` or `components/`, and a file with zero imports satisfies it by
 * construction.
 *
 * ## WHY A ONE-MEMBER UNION IS STILL A UNION
 *
 * Because the alternative is worse in a way that is not visible from here. The
 * tempting move with one member left is to delete the type and let `App`'s
 * `view` be inferred as the string literal `"settings"` — which is exactly the
 * inference that makes a SECOND view a silent widening: the `view === "settings"`
 * test would keep compiling because a comparison against a literal narrows
 * nothing. Naming the union keeps the value set in ONE place and makes every
 * consumer's comparison checkable against it.
 *
 * `App` keeps the mail pane as its implicit `else` (`null` in its state, not a
 * member here), so a widening without a matching arm is NOT a `tsc` error — it
 * paints the mail pane with a green build. The pins on `App`'s arms are what
 * catch that, not this declaration.
 */
export type AppView = "settings";
