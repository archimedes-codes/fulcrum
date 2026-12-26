import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { AppSettings } from "@/lib/tauri";
import { PALETTES } from "@/lib/palettes";
import { useMail } from "@/store/mail";
import AppearanceSection from "./AppearanceSection";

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

/** A full `AppSettings` document. The section reads `theme`, `palette`, `font`,
 *  `spinnerStyle` and `emptyStateAnimation`; the rest are inert here. */
function settingsWith(overrides: Partial<AppSettings> = {}): AppSettings {
  return {
    theme: "dark",
    palette: null,
    paneLayout: {},
    defaultTrustNewSpaces: false,
    defaultModel: null,
    defaultThinkingLevel: null,
    enabledTools: [],
    providers: [],
    mcpServers: {},
    font: { sizePx: 14, uiFamily: null, codeFamily: null },
    spinnerStyle: null,
    emptyStateAnimation: null,
    ...overrides,
  } as unknown as AppSettings;
}

function renderSection(
  overrides: Partial<AppSettings> = {},
  onSave = vi.fn(),
) {
  render(
    <AppearanceSection settings={settingsWith(overrides)} onSave={onSave} />,
  );
  return { onSave };
}

function paletteGroup(): HTMLElement {
  return screen.getByRole("radiogroup", { name: "Palette" });
}

function paletteCard(label: string): HTMLElement {
  return within(paletteGroup()).getByRole("radio", { name: label });
}

describe("AppearanceSection — Palette row", () => {
  it("renders the Palette as a radiogroup of cards, not a select", () => {
    renderSection();
    expect(paletteGroup()).toBeTruthy();
    // The old trigger is gone: the Palette no longer answers to a combobox.
    expect(screen.queryByRole("combobox", { name: "Palette" })).toBeNull();
  });

  it("offers every registered Palette, in registry order", () => {
    renderSection();
    const labels = within(paletteGroup())
      .getAllByRole("radio")
      .map((radio) => radio.getAttribute("aria-label"));
    expect(labels).toEqual(PALETTES.map((palette) => palette.label));
  });

  it("keeps the row label and the byte-identical description", () => {
    renderSection();
    expect(screen.getByText("Palette")).toBeTruthy();
    expect(
      screen.getByText(
        "Which hues the app wears. Following the Theme setting is each palette's own choice: Dracula is dark-only — it overrides the Theme setting (including System).",
      ),
    ).toBeTruthy();
  });

  it("checks the stored palette's card", () => {
    renderSection({ palette: "rose-pine" });
    expect(paletteCard("Rosé Pine").getAttribute("aria-checked")).toBe("true");
    expect(paletteCard("Default").getAttribute("aria-checked")).toBe("false");
  });

  it("checks the Default card for a null palette", () => {
    renderSection({ palette: null });
    expect(paletteCard("Default").getAttribute("aria-checked")).toBe("true");
  });

  it("checks the Default card for an off-list palette, never leaving the group blank", () => {
    renderSection({ palette: "solarized" as AppSettings["palette"] });
    expect(paletteCard("Default").getAttribute("aria-checked")).toBe("true");
  });

  it("saves the chosen Palette's id through onSave, as a partial patch", () => {
    const { onSave } = renderSection({ palette: null });
    fireEvent.click(paletteCard("Everforest"));
    expect(onSave).toHaveBeenCalledTimes(1);
    expect(onSave).toHaveBeenCalledWith({ palette: "everforest" });
  });

  it("saves null when the Default card is chosen (the default sentinel)", () => {
    const { onSave } = renderSection({ palette: "dracula" });
    fireEvent.click(paletteCard("Default"));
    expect(onSave).toHaveBeenCalledTimes(1);
    expect(onSave).toHaveBeenCalledWith({ palette: null });
  });

  it("never saves the Palette it was already on", () => {
    const { onSave } = renderSection({ palette: "ayu" });
    fireEvent.click(paletteCard("Ayu"));
    expect(onSave).not.toHaveBeenCalled();
  });

  it("previews each palette in the Theme's mode, so a dark-only Palette pins dark under light", () => {
    renderSection({ theme: "light" });
    const dracula = paletteGroup().querySelector(
      '[data-palette-preview="dracula"]',
    );
    const everforest = paletteGroup().querySelector(
      '[data-palette-preview="everforest"]',
    );
    expect(dracula!.getAttribute("data-preview-mode")).toBe("dark");
    expect(everforest!.getAttribute("data-preview-mode")).toBe("light");
  });

  it("states the dark-only pin on the Dracula card", () => {
    renderSection({ theme: "light" });
    const dracula = paletteCard("Dracula");
    expect(within(dracula).getByText("Dark only")).toBeTruthy();
  });
});

describe("AppearanceSection — Thinking spinner row", () => {
  function spinnerGroup(): HTMLElement {
    return screen.getByRole("radiogroup", { name: "Thinking spinner" });
  }

  it("offers a Random option alongside every braille variant and saves 'random'", () => {
    const { onSave } = renderSection({ spinnerStyle: "pendulum" });
    const randomBtn = within(spinnerGroup()).getByRole("radio", {
      name: "Random",
    });
    expect(randomBtn.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(randomBtn);
    expect(onSave).toHaveBeenCalledTimes(1);
    expect(onSave).toHaveBeenCalledWith({ spinnerStyle: "random" });
  });

  it("checks Random and unchecks fixed variants when spinnerStyle is 'random'", () => {
    renderSection({ spinnerStyle: "random" });
    const group = spinnerGroup();
    expect(
      within(group).getByRole("radio", { name: "Random" }).getAttribute("aria-checked"),
    ).toBe("true");
    expect(
      within(group).getByRole("radio", { name: "Typing" }).getAttribute("aria-checked"),
    ).toBe("false");
  });
});

describe("AppearanceSection — other rows are unchanged", () => {
  it("keeps the Theme setting as a select, still saving the theme", () => {
    const { onSave } = renderSection({ theme: "dark" });
    expect(screen.getByRole("combobox", { name: "Theme" })).toBeTruthy();
    expect(screen.queryByRole("combobox", { name: "Palette" })).toBeNull();
    expect(onSave).not.toHaveBeenCalled();
  });

  it("omits Empty-session animation and exposes Thread list quick actions", () => {
    renderSection();
    expect(screen.queryByText("Empty-session animation")).toBeNull();
    expect(screen.getByText("Thread list quick actions")).toBeTruthy();
  });

  it("renders nothing while settings are not loaded", () => {
    const { container } = render(
      <AppearanceSection settings={null} onSave={vi.fn()} />,
    );
    expect(container.innerHTML).toBe("");
  });
});
