import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";

import LeftSidebarShell from "./LeftSidebarShell";

const PROPS = {
  settingsOpen: true,
  onToggleSettings: vi.fn(),
};

/**
 * The shell's ONLY layout claims are the ORDER of its two children and the
 * Settings door's behaviour, so that is all this file asserts. The mode switcher
 * it used to render above the body is gone with the Spaces and Chat modes, and
 * what replaced it is the one button that survived — the Settings door, which was
 * a segment of that switcher.
 */
describe("LeftSidebarShell — the settings strip's position", () => {
  it("renders the settings strip ABOVE the sidebar body, not below it", () => {
    render(
      <LeftSidebarShell {...PROPS}>
        <div data-testid="sidebar-body">body</div>
      </LeftSidebarShell>,
    );
    const body = screen.getByTestId("sidebar-body");
    const aside = body.closest("aside");
    const kids = Array.from(aside?.children ?? []);
    const stripIndex = kids.findIndex(
      (el) => el.getAttribute("data-testid") === "left-pane-strip",
    );
    // The body is wrapped in the shell's own flex column, so match the DIRECT
    // child that CONTAINS it rather than the test id itself.
    const bodyIndex = kids.findIndex((el) => el.contains(body));
    expect(stripIndex).toBeGreaterThanOrEqual(0);
    expect(bodyIndex).toBeGreaterThanOrEqual(0);
    // The strip sits directly under the chrome bar (the drag region + app icon
    // live in `App`, ABOVE this `aside`), so it is the FIRST thing in the sidebar.
    expect(stripIndex).toBe(0);
    expect(stripIndex).toBeLessThan(bodyIndex);
  });

  it("keeps the strip OUTSIDE the scroller, so it can never scroll away", () => {
    // ADR 0095's structural guarantee, and the reason the strip is a SIBLING of
    // the body rather than a child of it: it must not quietly land inside the
    // body's `overflow-y-auto`.
    render(
      <LeftSidebarShell {...PROPS}>
        <div className="flex-1 overflow-y-auto" data-testid="sidebar-body">
          body
        </div>
      </LeftSidebarShell>,
    );
    const strip = screen.getByTestId("left-pane-strip");
    expect(strip.closest('[data-testid="sidebar-body"]')).toBeNull();
    expect(strip.parentElement?.tagName).toBe("ASIDE");
  });

  it("disables text selection across the left sidebar so click-dragging does not highlight labels", () => {
    render(
      <LeftSidebarShell {...PROPS}>
        <div data-testid="sidebar-body">body</div>
      </LeftSidebarShell>,
    );
    const aside = screen.getByTestId("sidebar-body").closest("aside");
    expect(aside?.className).toContain("select-none");
  });

  it("the Settings button reports the current view and calls the handler", () => {
    const onToggleSettings = vi.fn();
    const { rerender } = render(
      <LeftSidebarShell
        settingsOpen
        onToggleSettings={onToggleSettings}
      >
        <div data-testid="sidebar-body">body</div>
      </LeftSidebarShell>,
    );
    const button = screen.getByRole("button", { name: "Settings" });
    expect(button.getAttribute("aria-pressed")).toBe("true");

    fireEventClick(button);
    expect(onToggleSettings).toHaveBeenCalledTimes(1);

    // The OTHER arm: the mail pane is up, so the strip is unpressed.
    rerender(
      <LeftSidebarShell settingsOpen={false} onToggleSettings={onToggleSettings}>
        <div data-testid="sidebar-body">body</div>
      </LeftSidebarShell>,
    );
    expect(
      screen.getByRole("button", { name: "Settings" }).getAttribute("aria-pressed"),
    ).toBe("false");
  });
});

/** A direct click, so the case does not depend on `fireEvent`'s import shape. */
function fireEventClick(el: HTMLElement): void {
  el.dispatchEvent(new MouseEvent("click", { bubbles: true }));
}