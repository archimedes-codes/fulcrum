import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";

import GeneralSection from "./GeneralSection";
import type { AppSettings } from "@/lib/tauri";
import { useMail } from "@/store/mail";
import { makeSettings } from "@/test/fixtures/settings";

const renderSection = (settings: Partial<AppSettings> = {}) => {
  const onSave = vi.fn();
  render(<GeneralSection settings={makeSettings(settings)} onSave={onSave} />);
  return onSave;
};

beforeEach(() => {
  useMail.setState({
    ...useMail.getInitialState(),
    loadedOnce: true,
    loadInitial: vi.fn().mockResolvedValue(undefined),
    saveSettings: vi.fn().mockResolvedValue(undefined),
  });
});

afterEach(() => {
  cleanup();
});

describe("GeneralSection — mode controls moved out of General", () => {
  it("does not duplicate mode visibility toggles or Primary mode in General", () => {
    renderSection({ mailModeEnabled: true, chatEnabled: true });
    expect(
      screen.queryByRole("switch", { name: "Show Mail in the mode switcher" }),
    ).toBeNull();
    expect(
      screen.queryByRole("switch", { name: "Show Chat in the mode switcher" }),
    ).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Primary mode" })).toBeNull();
  });
});

describe("GeneralSection — the hide-to-tray switch (D5)", () => {
  it("renders from the stored value, OFF on a default document", () => {
    renderSection();
    const control = screen.getByRole("switch", {
      name: "Hide to tray instead of quitting",
    });
    expect(control.getAttribute("aria-checked")).toBe("false");
    cleanup();
    renderSection({ closeToTray: true });
    expect(
      screen
        .getByRole("switch", { name: "Hide to tray instead of quitting" })
        .getAttribute("aria-checked"),
    ).toBe("true");
  });

  it("saves closeToTray — and ONLY closeToTray — when flipped", () => {
    const onSave = renderSection({ closeToTray: false });
    fireEvent.click(
      screen.getByRole("switch", { name: "Hide to tray instead of quitting" }),
    );
    expect(onSave).toHaveBeenCalledTimes(1);
    expect(onSave).toHaveBeenCalledWith({ closeToTray: true });

    cleanup();
    const offSaver = renderSection({ closeToTray: true });
    fireEvent.click(
      screen.getByRole("switch", { name: "Hide to tray instead of quitting" }),
    );
    expect(offSaver).toHaveBeenCalledTimes(1);
    expect(offSaver).toHaveBeenCalledWith({ closeToTray: false });
  });

  it("says what turning it on does and where the way back is", () => {
    renderSection();
    const row = screen
      .getByRole("switch", { name: "Hide to tray instead of quitting" })
      .closest(".border-t");
    expect(row).toBeTruthy();
    const text = row!.textContent ?? "";
    expect(text).toContain("hides it to the system tray");
    expect(text).toContain("tray's menu");
  });
});

describe("GeneralSection — the start-at-login switch (card #106)", () => {
  it("renders OFF on a default document — autostart is opt-in", () => {
    renderSection();
    const control = screen.getByRole("switch", { name: "Start at login" });
    expect(control.getAttribute("aria-checked")).toBe("false");
  });

  it("turns startAtLogin ON — and sends ONLY startAtLogin — when flipped on", () => {
    const onSave = renderSection({ startAtLogin: false });
    fireEvent.click(screen.getByRole("switch", { name: "Start at login" }));
    expect(onSave).toHaveBeenCalledTimes(1);
    expect(onSave).toHaveBeenCalledWith({ startAtLogin: true });
  });

  it("turns startAtLogin OFF — and sends ONLY startAtLogin — when flipped off", () => {
    const onSave = renderSection({ startAtLogin: true });
    fireEvent.click(screen.getByRole("switch", { name: "Start at login" }));
    expect(onSave).toHaveBeenCalledTimes(1);
    expect(onSave).toHaveBeenCalledWith({ startAtLogin: false });
  });
});

describe("GeneralSection — the settings-absent case", () => {
  it("renders nothing while the document is still loading", () => {
    const { container } = render(
      <GeneralSection settings={null} onSave={vi.fn()} />,
    );
    expect(container.innerHTML).toBe("");
  });
});
