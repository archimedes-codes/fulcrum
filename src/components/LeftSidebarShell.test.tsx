import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";

import LeftSidebarShell from "./LeftSidebarShell";

const PROPS = {
  currentView: "settings" as const,
  onToggleSettings: vi.fn(),
};

/**
 * The shell's ONLY layout claim is the order of its two children, so that is all
 * this file asserts. Which segment is pressed is `ModeSwitcher`'s claim and is
 * pinned in `ModeSwitcher.test.tsx`; nothing here re-tests it.
 */
describe("LeftSidebarShell — the mode switcher's position", () => {
  it("renders the mode switcher ABOVE the sidebar body, not below it", () => {
    render(
      <LeftSidebarShell {...PROPS}>
        <div data-testid="sidebar-body">body</div>
      </LeftSidebarShell>,
    );
    const body = screen.getByTestId("sidebar-body");
    const aside = body.closest("aside");
    const kids = Array.from(aside?.children ?? []);
    const switcherIndex = kids.findIndex(
      (el) => el.getAttribute("data-testid") === "mode-switcher",
    );
    // The body is wrapped in the shell's own flex column, so match the DIRECT
    // child that CONTAINS it rather than the test id itself.
    const bodyIndex = kids.findIndex((el) => el.contains(body));
    expect(switcherIndex).toBeGreaterThanOrEqual(0);
    expect(bodyIndex).toBeGreaterThanOrEqual(0);
    // The switcher sits directly under the chrome bar (the drag region + app icon
    // live in `App`, ABOVE this `aside`), so it is the FIRST thing in the sidebar.
    expect(switcherIndex).toBe(0);
    expect(switcherIndex).toBeLessThan(bodyIndex);
  });

  it("keeps the switcher OUTSIDE the scroller, so it can never scroll away", () => {
    // ADR 0095's structural guarantee, and the reason the switcher is a SIBLING
    // of the body rather than a child of it: moving it to the top must not
    // quietly place it inside the pane's `overflow-y-auto`.
    render(
      <LeftSidebarShell {...PROPS}>
        <div className="flex-1 overflow-y-auto" data-testid="sidebar-body">
          body
        </div>
      </LeftSidebarShell>,
    );
    const switcher = screen.getByTestId("mode-switcher");
    expect(
      switcher.closest('[data-testid="sidebar-body"]'),
    ).toBeNull();
    expect(switcher.parentElement?.tagName).toBe("ASIDE");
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
});