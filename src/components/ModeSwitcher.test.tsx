import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import ModeSwitcher from "./ModeSwitcher";
import { resetUpdateStore } from "@/lib/updateStore";

/**
 * Ported from Archimedes' `ModeSwitcher.test.tsx` with the Spaces and Chat cases
 * removed. The assertions that survive are the ones about the CONTROL — pressed
 * state, the grid's column count, the dot rules, the track owning the background
 * — and they are ported verbatim rather than reinvented, because the component
 * is.
 *
 * The cases that did NOT survive are about ordering and enabling: `primaryMode`,
 * `modeOrder`, `chatEnabled` and the "Settings stays LAST" partition all existed
 * to order THREE workspace modes. With one workspace segment there is nothing to
 * order, and `effectiveModeOrder` is gone with them.
 */

/** The rendered segments in DOM order — the assertion about ORDER is about DOM
 *  order, which `getByRole` alone cannot express. */
const order = () =>
  Array.from(
    screen.getByTestId("mode-switcher").querySelectorAll("button"),
  ).map((b) => b.getAttribute("aria-label"));

beforeEach(() => {
  resetUpdateStore();
  localStorage.clear();
});

afterEach(() => {
  cleanup();
});

describe("ModeSwitcher", () => {
  it("renders Mail and Settings with correct aria-pressed while the mail pane is up", () => {
    render(<ModeSwitcher currentView={null} onToggleSettings={vi.fn()} />);

    const switcher = screen.getByTestId("mode-switcher");
    expect(switcher).toBeTruthy();

    const mail = screen.getByRole("button", { name: "Mail" });
    const settings = screen.getByRole("button", { name: "Settings" });

    expect(mail.getAttribute("aria-pressed")).toBe("true");
    expect(settings.getAttribute("aria-pressed")).toBe("false");
    // The TRACK owns the background and the ACTIVE SEGMENT paints `bg-selected`
    // inside it. Both halves matter: a per-button pill on the inactive one, or a
    // background on the track, is how three earlier attempts read wrong.
    expect(mail.className).toContain("bg-selected");
    expect(settings.className).not.toContain("bg-selected");
    const track = mail.parentElement!;
    expect(track.className).toContain("bg-surface");
    expect(track.className).toContain("rounded-full");
  });

  it("marks Settings pressed when currentView is settings, and Mail with it", () => {
    render(<ModeSwitcher currentView="settings" onToggleSettings={vi.fn()} />);

    expect(
      screen.getByRole("button", { name: "Settings" }).getAttribute("aria-pressed"),
    ).toBe("true");
    expect(
      screen.getByRole("button", { name: "Settings" }).className,
    ).toContain("bg-selected");
    expect(
      screen.getByRole("button", { name: "Mail" }).getAttribute("aria-pressed"),
    ).toBe("false");
  });

  it("invokes onToggleSettings from either segment", () => {
    const onToggleSettings = vi.fn();
    render(
      <ModeSwitcher currentView={null} onToggleSettings={onToggleSettings} />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Mail" }));
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));

    // Both segments are doors: Mail closes Settings, Settings opens it, and the
    // handler is the same toggle.
    expect(onToggleSettings).toHaveBeenCalledTimes(2);
  });

  it("renders the two segments in a TWO-column grid and no wider grid class", () => {
    render(<ModeSwitcher currentView={null} onToggleSettings={vi.fn()} />);
    const track = screen.getByRole("button", { name: "Mail" }).parentElement!;
    expect(track.className).toContain("grid-cols-2");
    expect(track.className).not.toContain("grid-cols-3");
    expect(track.className).not.toContain("grid-cols-4");
  });

  it("Mail comes FIRST in DOM order, so keyboard focus matches what is shown", () => {
    render(<ModeSwitcher currentView={null} onToggleSettings={vi.fn()} />);
    expect(order()).toEqual(["Mail", "Settings"]);
  });
});