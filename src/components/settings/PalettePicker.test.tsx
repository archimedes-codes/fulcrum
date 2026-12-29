import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { AppSettings } from "@/lib/tauri";
import { PALETTES, type PaletteId } from "@/lib/palettes";
import PalettePicker, { previewClassNames } from "./PalettePicker";

afterEach(() => {
  cleanup();
});

/** The radiogroup the picker renders. */
function group(): HTMLElement {
  return screen.getByRole("radiogroup", { name: "Palette" });
}

/** The card (role=radio) for one Palette, by its visible label. */
function card(label: string): HTMLElement {
  return within(group()).getByRole("radio", { name: label });
}

describe("previewClassNames", () => {
  // The exact class list each preview frame carries. The order is pinned because
  // the plan's contract names it: the `dark` token first (dark mode only), then the
  // default-mode class, then the palette's own class. Light NEVER carries a bare
  // `dark` token — a light preview that did would paint the dark reading.
  it.each([
    ["default", "dark", "dark theme-default-dark"],
    ["default", "light", "theme-default-light"],
    ["dracula", "dark", "dark theme-default-dark theme-dracula-dark"],
    ["everforest", "light", "theme-default-light theme-everforest-light"],
  ] as const)(
    "%s in %s mode → %j",
    (paletteId, mode, expected) => {
      expect(previewClassNames(paletteId, mode)).toBe(expected);
    },
  );

  it("never carries a bare `dark` token in light mode, for any Palette", () => {
    for (const palette of PALETTES) {
      const classes = previewClassNames(palette.id, "light").split(" ");
      expect(classes, `${palette.id} light`).not.toContain("dark");
    }
  });

  it("dedupes, so a repeated token is never emitted twice", () => {
    // `theme-default-dark` and the palette class are distinct for every registered
    // Palette, but the dedupe is part of the contract: the join must never repeat a
    // token, whatever the registry holds.
    for (const palette of PALETTES) {
      for (const mode of ["light", "dark"] as const) {
        const classes = previewClassNames(palette.id, mode).split(" ");
        expect(new Set(classes).size, `${palette.id} ${mode}`).toBe(classes.length);
      }
    }
  });
});

describe("PalettePicker", () => {
  const noop = () => {};

  it("renders one radio per registered Palette, in registry order", () => {
    render(<PalettePicker theme="dark" palette={null} onChange={noop} />);
    const labels = within(group())
      .getAllByRole("radio")
      .map((radio) => radio.getAttribute("aria-label"));
    expect(labels).toEqual(PALETTES.map((palette) => palette.label));
  });

  it("is a radiogroup, labelled 'Palette' by default", () => {
    render(<PalettePicker theme="dark" palette={null} onChange={noop} />);
    expect(group()).toBeTruthy();
  });

  it("honours an explicit aria-label", () => {
    render(
      <PalettePicker
        theme="dark"
        palette={null}
        onChange={noop}
        ariaLabel="Colour scheme"
      />,
    );
    expect(screen.getByRole("radiogroup", { name: "Colour scheme" })).toBeTruthy();
  });

  it("checks the Default card for a null palette, and no other", () => {
    render(<PalettePicker theme="dark" palette={null} onChange={noop} />);
    for (const palette of PALETTES) {
      const expected = palette.id === "default" ? "true" : "false";
      expect(card(palette.label).getAttribute("aria-checked"), palette.label).toBe(
        expected,
      );
    }
  });

  it("checks the stored palette's card", () => {
    render(<PalettePicker theme="dark" palette="everforest" onChange={noop} />);
    expect(card("Everforest").getAttribute("aria-checked")).toBe("true");
    expect(card("Default").getAttribute("aria-checked")).toBe("false");
  });

  it("falls back to the Default card for an off-list palette, never a blank selection", () => {
    // A hand-edited `"solarized"` resolves to the Default palette (`paletteFor`),
    // so the Default card is the one the user reads as active — an unchecked group
    // would misreport what is on screen.
    render(
      <PalettePicker
        theme="dark"
        palette={"solarized" as AppSettings["palette"]}
        onChange={noop}
      />,
    );
    expect(card("Default").getAttribute("aria-checked")).toBe("true");
    const checked = within(group())
      .getAllByRole("radio")
      .filter((radio) => radio.getAttribute("aria-checked") === "true");
    expect(checked).toHaveLength(1);
  });

  it("calls onChange with the clicked Palette's id when a different card is picked", () => {
    const onChange = vi.fn();
    render(<PalettePicker theme="dark" palette={null} onChange={onChange} />);
    fireEvent.click(card("Everforest"));
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenCalledWith("everforest");
  });

  it("saves null when the Default card is picked (the default sentinel)", () => {
    const onChange = vi.fn();
    render(<PalettePicker theme="dark" palette="dracula" onChange={onChange} />);
    fireEvent.click(card("Default"));
    expect(onChange).toHaveBeenCalledTimes(1);
    expect(onChange).toHaveBeenCalledWith(null);
  });

  it("saves every non-default Palette as itself, never a fallback id", () => {
    // The measured failure this picker must not repeat: a two-arm save rule that
    // named the options it knew wrote `"dracula"` for a third Palette. Every
    // non-default card saves its OWN id.
    for (const palette of PALETTES.filter((p) => p.id !== "default")) {
      const onChange = vi.fn();
      const { unmount } = render(
        <PalettePicker theme="dark" palette={null} onChange={onChange} />,
      );
      fireEvent.click(card(palette.label));
      expect(onChange, palette.label).toHaveBeenCalledWith(palette.id);
      unmount();
    }
  });

  it("does not call onChange when the already-selected card is clicked", () => {
    const onChange = vi.fn();
    render(<PalettePicker theme="dark" palette="everforest" onChange={onChange} />);
    fireEvent.click(card("Everforest"));
    expect(onChange).not.toHaveBeenCalled();
  });

  it("marks only the selected card with a check icon", () => {
    render(<PalettePicker theme="dark" palette="catppuccin" onChange={noop} />);
    const checks = group().querySelectorAll("[data-palette-check]");
    expect(checks).toHaveLength(1);
    expect(card("Catppuccin").querySelector("[data-palette-check]")).toBeTruthy();
  });

  it("gives each card a live, aria-hidden preview frame scoped to its palette", () => {
    render(<PalettePicker theme="light" palette={null} onChange={noop} />);
    for (const palette of PALETTES) {
      const frame = group().querySelector(
        `[data-palette-preview="${palette.id}"]`,
      );
      expect(frame, palette.id).toBeTruthy();
      expect(frame!.getAttribute("aria-hidden"), palette.id).toBe("true");
    }
  });

  it("paints each preview with the light reading in light mode, including Alucard for Dracula", () => {
    render(<PalettePicker theme="light" palette={null} onChange={noop} />);
    const dracula = group().querySelector('[data-palette-preview="dracula"]');
    expect(dracula!.getAttribute("data-preview-mode")).toBe("light");
    const everforest = group().querySelector(
      '[data-palette-preview="everforest"]',
    );
    expect(everforest!.getAttribute("data-preview-mode")).toBe("light");
  });

  it("uses the dark reading for every preview when the theme is dark", () => {
    render(<PalettePicker theme="dark" palette={null} onChange={noop} />);
    for (const palette of PALETTES) {
      const frame = group().querySelector(
        `[data-palette-preview="${palette.id}"]`,
      );
      expect(frame!.getAttribute("data-preview-mode"), palette.id).toBe("dark");
    }
  });

  it("keeps the preview decorative: no dark: utilities anywhere inside the scoped previews", () => {
    // The reviewer's finding: scope the scan to the preview frames and their
    // descendants. A `dark:` utility inside a preview would resolve against the
    // APP's `.dark` class, not the palette's, so the preview would lie about its
    // reading. Scoping the query keeps the check to the previews themselves.
    render(<PalettePicker theme="dark" palette={null} onChange={noop} />);
    const scoped = group().querySelectorAll(
      "[data-palette-preview], [data-palette-preview] [class]",
    );
    expect(scoped.length).toBeGreaterThan(0);
    for (const node of Array.from(scoped)) {
      const className = node.getAttribute("class") ?? "";
      expect(className, className).not.toMatch(/(^|\s)dark:/);
    }
  });

  it("keeps the preview text-free, so the card's label is the only text", () => {
    render(<PalettePicker theme="dark" palette={null} onChange={noop} />);
    for (const palette of PALETTES) {
      const frame = group().querySelector(
        `[data-palette-preview="${palette.id}"]`,
      );
      expect(frame!.textContent, palette.id).toBe("");
    }
  });

  it("keeps the footer label OUTSIDE the scoped preview frame", () => {
    // The footer must read in the APP's own tokens, so it sits beside the frame,
    // not inside it.
    render(<PalettePicker theme="dark" palette={null} onChange={noop} />);
    const frame = group().querySelector('[data-palette-preview="everforest"]');
    expect(frame!.textContent).toBe("");
    expect(within(card("Everforest")).getByText("Everforest")).toBeTruthy();
    expect(frame!.contains(within(card("Everforest")).getByText("Everforest"))).toBe(
      false,
    );
  });

  it("labels Dracula as Alucard in light mode with no 'Dark only' badge", () => {
    render(<PalettePicker theme="light" palette={null} onChange={noop} />);
    const alucard = card("Alucard");
    expect(within(alucard).queryByText("Dark only")).toBeNull();
    expect(alucard.getAttribute("aria-describedby")).toBeNull();
  });

  it("does not mark a two-reading Palette as dark-only", () => {
    render(<PalettePicker theme="light" palette={null} onChange={noop} />);
    const everforest = card("Everforest");
    expect(within(everforest).queryByText("Dark only")).toBeNull();
    expect(everforest.getAttribute("aria-describedby")).toBeNull();
  });

  describe("keyboard (WAI-ARIA radio group)", () => {
    it("puts only the selected card in the tab order", () => {
      render(<PalettePicker theme="dark" palette="everforest" onChange={noop} />);
      for (const palette of PALETTES) {
        const expected = palette.id === "everforest" ? "0" : "-1";
        expect(card(palette.label).getAttribute("tabindex"), palette.label).toBe(
          expected,
        );
      }
    });

    it("moves focus and selects the next card on ArrowRight", () => {
      const onChange = vi.fn();
      render(<PalettePicker theme="dark" palette="everforest" onChange={onChange} />);
      const everforest = card("Everforest");
      everforest.focus();
      fireEvent.keyDown(everforest, { key: "ArrowRight" });
      const next = PALETTES[PALETTES.findIndex((p) => p.id === "everforest") + 1];
      expect(document.activeElement).toBe(card(next.label));
      expect(onChange).toHaveBeenCalledWith(next.id);
    });

    it("moves to the previous card on ArrowLeft, and ArrowDown/ArrowUp mirror the horizontal keys", () => {
      const onChange = vi.fn();
      render(<PalettePicker theme="dark" palette="everforest" onChange={onChange} />);
      const idx = PALETTES.findIndex((p) => p.id === "everforest");
      const prev = PALETTES[idx - 1];
      const next = PALETTES[idx + 1];

      fireEvent.keyDown(card("Everforest"), { key: "ArrowLeft" });
      expect(onChange).toHaveBeenLastCalledWith(prev.id === "default" ? null : prev.id);

      fireEvent.keyDown(card("Everforest"), { key: "ArrowDown" });
      expect(onChange).toHaveBeenLastCalledWith(next.id);

      fireEvent.keyDown(card("Everforest"), { key: "ArrowUp" });
      expect(onChange).toHaveBeenLastCalledWith(prev.id === "default" ? null : prev.id);
    });

    it("wraps from the last card to the first, and from the first back to the last", () => {
      const onChange = vi.fn();
      const last = PALETTES[PALETTES.length - 1];
      const { unmount } = render(
        <PalettePicker theme="dark" palette={last.id as PaletteId} onChange={onChange} />,
      );
      fireEvent.keyDown(card(last.label), { key: "ArrowRight" });
      expect(onChange).toHaveBeenLastCalledWith(null); // the first card is Default
      unmount();

      render(<PalettePicker theme="dark" palette={null} onChange={onChange} />);
      fireEvent.keyDown(card("Default"), { key: "ArrowLeft" });
      expect(onChange).toHaveBeenLastCalledWith(last.id);
    });

    it("ignores keys that are not arrows", () => {
      const onChange = vi.fn();
      render(<PalettePicker theme="dark" palette="everforest" onChange={onChange} />);
      fireEvent.keyDown(card("Everforest"), { key: "Enter" });
      fireEvent.keyDown(card("Everforest"), { key: "a" });
      expect(onChange).not.toHaveBeenCalled();
    });
  });

  describe("when the Theme follows the OS (system)", () => {
    // A capturing `matchMedia` stub: the test can flip the OS appearance and fire
    // the `change` listener the picker subscribed, exactly as the browser would.

    let osDark = true;
    let fireChange: (() => void) | null = null;
    const removeEventListener = vi.fn();

    beforeEach(() => {
      osDark = true;
      fireChange = null;
      removeEventListener.mockClear();
      vi.stubGlobal("matchMedia", (q: string) => ({
        get matches() {
          return osDark;
        },
        media: q,
        addEventListener: (_event: string, cb: () => void) => {
          fireChange = cb;
        },
        removeEventListener,
        addListener: vi.fn(),
        removeListener: vi.fn(),
        dispatchEvent: vi.fn(),
      }));
    });

    afterEach(() => {
      vi.unstubAllGlobals();
    });

    it("repaints every preview when the OS appearance changes while the picker is open", () => {
      render(<PalettePicker theme="system" palette={null} onChange={noop} />);
      const frame = () =>
        group().querySelector('[data-palette-preview="everforest"]');
      expect(frame()!.getAttribute("data-preview-mode")).toBe("dark");

      // The OS switches to light; the picker must follow without a re-render
      // from its parent.
      osDark = false;
      act(() => {
        fireChange?.();
      });

      expect(frame()!.getAttribute("data-preview-mode")).toBe("light");
      expect(frame()!.className).not.toMatch(/(^|\s)dark(\s|$)/);
    });

    it("unsubscribes from the OS query on unmount", () => {
      const { unmount } = render(
        <PalettePicker theme="system" palette={null} onChange={noop} />,
      );
      unmount();
      expect(removeEventListener).toHaveBeenCalledWith("change", expect.any(Function));
    });

    it("ignores the OS appearance when the Theme is pinned to a concrete mode", () => {
      render(<PalettePicker theme="light" palette={null} onChange={noop} />);
      // No subscription is needed for a pinned mode, so no listener is wired.
      expect(fireChange).toBeNull();
    });
  });
});
