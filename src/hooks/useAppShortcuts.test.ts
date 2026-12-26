import { beforeEach, describe, expect, it } from "vitest";
import { render, fireEvent, screen } from "@testing-library/react";
import { createElement, type ReactNode } from "react";
import { useAppMode } from "../store/appMode";
import { useAppShortcuts } from "./useAppShortcuts";

/**
 * The app-wide ⌘J chord, tested through the hook that owns it.
 *
 * EVERY dispatch here targets a REAL ELEMENT (a `textarea`, an `input` inside a
 * `role="dialog"`, a `contenteditable="false"` div), never `window`. That is the
 * whole point of this file: the guard reads `e.target`, and a dispatch on
 * `window` gives `e.target === window`, so the guard clause is never even
 * reached — the old suite dispatched that way and therefore pinned nothing
 * about the guard while appearing to.
 *
 * The host component exists for the same reason: the hook must run inside a
 * rendered component for its effect to attach. A host that takes `children` lets
 * the target element live INSIDE the React tree (RTL cleans it up, so nothing
 * leaks into the next case) rather than being hand-appended to `document.body`
 * and hand-removed. (`createElement`, not JSX: this file is `.ts`, and the
 * transform rejects JSX there.)
 *
 * `fireEvent.keyDown` returns `false` iff a handler called `preventDefault`, so
 * every case asserts the return value too. It is the only assertion that can
 * tell "the chord was ignored" from "the chord fired and its action happened to
 * be a no-op" — and for a TOGGLE that distinction is the entire test: a toggle
 * that ran twice reads as no change at all.
 *
 * ⌘N and ⌘O were tested here and are GONE with the Spaces mode: ⌘N started a
 * coding Session in the selected Space, ⌘O opened the Open Space dialog. Their
 * cases are not rewritten onto ⌘J, because the thing they pinned — "a caret in a
 * text field must not kill the chord" — IS still pinned below, by the very first
 * case, which is the one that matters.
 */

/** The hook needs a mounted component; `children` are the key targets. */
function Host({ children }: { children?: ReactNode }) {
  useAppShortcuts();
  return createElement("div", { "data-testid": "host" }, children);
}

/** Render the hook's host around one target element, inside the React tree. */
function renderHost(children: ReactNode): void {
  render(createElement(Host, null, children));
}

const TARGET = "chord-target";

beforeEach(() => {
  // The store is MODULE-scoped: it outlives every case, and a leaked
  // `mailSidecarOpen: true` would make the next case's "starts closed"
  // assertion pass for the wrong reason.
  useAppMode.setState(useAppMode.getInitialState(), true);
});

describe("useAppShortcuts (the ⌘J chord, app-wide)", () => {
  it("⌘J on a focused textarea toggles the sidecar", () => {
    // THE case the old suite never covered: the composer IS a textarea, nothing
    // ever blurs it, and the old guard treated "caret in a text field" as "not
    // our key" — so after ONE keystroke the chord was dead for the rest of the
    // session. A `Cmd`/`Ctrl` chord is an app command, not text editing.
    renderHost(createElement("textarea", { "data-testid": TARGET }));
    const composer = screen.getByTestId(TARGET);
    composer.focus();
    expect(document.activeElement).toBe(composer);
    // `false` = the handler called `preventDefault`, i.e. the chord WAS taken.
    expect(fireEvent.keyDown(composer, { key: "j", metaKey: true })).toBe(false);
    expect(useAppMode.getState().mailSidecarOpen).toBe(true);
  });

  it('⌘J on an <input> inside role="dialog" does nothing', () => {
    // The guard stands aside ONLY inside an open modal — and it must reach the
    // field by ANCESTRY: Radix moves focus INSIDE the content, so the target is
    // the `input`, not the dialog. Hence `closest`, not `target ===`.
    renderHost(
      createElement(
        "div",
        { role: "dialog", "aria-label": "Remove provider?" },
        createElement("input", { "data-testid": TARGET }),
      ),
    );
    const input = screen.getByTestId(TARGET);
    input.focus();
    expect(fireEvent.keyDown(input, { key: "j", metaKey: true })).toBe(true);
    expect(useAppMode.getState().mailSidecarOpen).toBe(false);
  });

  it('⌘J on an <input> inside role="alertdialog" does nothing', () => {
    // The half a `[role="dialog"]`-only selector SILENTLY fails: Radix's
    // AlertDialog renders `role="alertdialog"`, which does NOT match
    // `[role="dialog"]`, and the Settings remove-confirmations ARE AlertDialogs —
    // so ⌘J under a "Remove provider?" confirm would toggle a sidecar behind the
    // confirmation the user is answering.
    renderHost(
      createElement(
        "div",
        { role: "alertdialog", "aria-label": "Remove provider?" },
        createElement("input", { "data-testid": TARGET }),
      ),
    );
    const input = screen.getByTestId(TARGET);
    input.focus();
    expect(fireEvent.keyDown(input, { key: "j", metaKey: true })).toBe(true);
    expect(useAppMode.getState().mailSidecarOpen).toBe(false);
  });

  it('⌘J targeted at a contenteditable="false" element fires', () => {
    // MOVED from `SpacesList.test.tsx` rather than dropped: per HTML,
    // `contenteditable=""` and a bare `contenteditable` BOTH mean editable, so a
    // guard matching the attribute's PRESENCE would also match `="false"`, which
    // is not editable at all. This hook claims no text-field rule at all, so the
    // behaviour holds — and this pins that it still does.
    renderHost(
      createElement("div", {
        "data-testid": TARGET,
        contentEditable: false,
      }),
    );
    expect(
      fireEvent.keyDown(screen.getByTestId(TARGET), { key: "j", metaKey: true }),
    ).toBe(false);
    expect(useAppMode.getState().mailSidecarOpen).toBe(true);
  });

  it("⌘J ignores auto-repeat, Ctrl+Shift+J and Ctrl+Alt+J", () => {
    renderHost(createElement("textarea", { "data-testid": TARGET }));
    const composer = screen.getByTestId(TARGET);
    // Auto-repeat fires a fresh `keydown` per repeat, and each SEQUENTIAL repeat
    // would toggle the sidecar back — the store has no in-flight guard to absorb
    // that, because a toggle is not a request. Held-key repeat is ignored outright.
    expect(
      fireEvent.keyDown(composer, { key: "j", metaKey: true, repeat: true }),
    ).toBe(true);
    // Shift/Alt combinations belong to somebody else (a terminal, a window
    // manager, the browser) — not ours to claim.
    expect(
      fireEvent.keyDown(composer, { key: "j", ctrlKey: true, shiftKey: true }),
    ).toBe(true);
    expect(
      fireEvent.keyDown(composer, { key: "j", ctrlKey: true, altKey: true }),
    ).toBe(true);
    expect(useAppMode.getState().mailSidecarOpen).toBe(false);
  });

  it("a bare key with no modifier does nothing", () => {
    renderHost(createElement("textarea", { "data-testid": TARGET }));
    const composer = screen.getByTestId(TARGET);
    // Typing `j` in the composer must stay typing.
    expect(fireEvent.keyDown(composer, { key: "j" })).toBe(true);
    expect(useAppMode.getState().mailSidecarOpen).toBe(false);
  });

  it("⌘J with nothing focused toggles it (the `document.body` target)", () => {
    // The real-world "nothing focused yet": `document.body` matches neither a
    // text field nor a dialog, so the chord is taken.
    render(createElement(Host));
    expect(fireEvent.keyDown(document.body, { key: "j", ctrlKey: true })).toBe(
      false,
    );
    expect(useAppMode.getState().mailSidecarOpen).toBe(true);
  });

  it("⌘J works in the one mode the client has", () => {
    // The old suite had a case per mode ("ignored in spaces, works in mail").
    // There is ONE mode now, so the assertion is that the mode guard the hook
    // used to read is GONE rather than that it happens to pass: ⌘J fires from
    // whatever `mode` is, and `"mail"` is the only value it can be.
    useAppMode.getState().setMode("mail");
    renderHost(createElement("textarea", { "data-testid": TARGET }));
    const target = screen.getByTestId(TARGET);
    expect(fireEvent.keyDown(target, { key: "j", metaKey: true })).toBe(false);
    expect(useAppMode.getState().mailSidecarOpen).toBe(true);
    // Ctrl is an accepted modifier too, and the second press toggles back.
    expect(fireEvent.keyDown(target, { key: "j", ctrlKey: true })).toBe(false);
    expect(useAppMode.getState().mailSidecarOpen).toBe(false);
  });

  it('⌘J inside [data-testid="mail-composer"] stands aside for Composer AI', () => {
    renderHost(
      createElement(
        "section",
        { "data-testid": "mail-composer" },
        createElement("textarea", { "data-testid": TARGET }),
      ),
    );
    const body = screen.getByTestId(TARGET);
    body.focus();
    expect(fireEvent.keyDown(body, { key: "j", metaKey: true })).toBe(true);
    expect(fireEvent.keyDown(body, { key: "j", ctrlKey: true })).toBe(true);
    expect(useAppMode.getState().mailSidecarOpen).toBe(false);
  });
});
