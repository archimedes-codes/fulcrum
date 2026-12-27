import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";

import { SETTINGS_INDEX, searchSettings } from "./settingsIndex";
import SettingsSidebar, { SIDEBAR_GROUPS } from "./SettingsSidebar";
import SettingsPage from "./SettingsPage";
import { useMail } from "@/store/mail";
import { useModelCatalog } from "@/store/modelCatalog";

vi.mock("@/lib/version", () => ({
  getAppInfo: vi
    .fn()
    .mockResolvedValue({ version: "0.2.0", platform: "linux" }),
}));

vi.mock("@/lib/tauri", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("@/lib/tauri");
  const { makeSettings } = await import("@/test/fixtures/settings");
  return {
    ...actual,
    getSettings: vi.fn().mockResolvedValue(makeSettings()),
    saveSettings: vi.fn().mockResolvedValue(undefined),
    listModels: vi.fn().mockResolvedValue([]),
    listTools: vi.fn().mockResolvedValue(["search_mail", "save_mail_draft"]),
    listKnownProviders: vi.fn().mockResolvedValue([]),
    listSessions: vi.fn().mockResolvedValue([]),
    shellSandboxAvailable: vi.fn().mockResolvedValue(true),
    getProviderBudget: vi.fn().mockResolvedValue([]),
  };
});

beforeEach(() => {
  useMail.setState({
    ...useMail.getInitialState(),
    loadedOnce: true,
    loadInitial: vi.fn().mockResolvedValue(undefined),
    saveSettings: vi.fn().mockResolvedValue(undefined),
  });
  useModelCatalog.setState({ models: [], loadStarted: true, loadedOk: true });
});

afterEach(() => {
  vi.useRealTimers();
  cleanup();
});

describe("searchSettings — 4-tier ranking & platform filtering", () => {
  it("returns empty array for blank queries", () => {
    expect(searchSettings("")).toEqual([]);
    expect(searchSettings("   ")).toEqual([]);
  });

  it("ranks exact title match ahead of prefix, word-in-title, and keyword/description matches", () => {
    const results = searchSettings("theme");
    expect(results.length).toBeGreaterThan(1);
    expect(results[0]!.id).toBe("appearance.theme");
  });

  it("matches multi-word queries across title, description, and keywords", () => {
    const hits = searchSettings("undo send");
    expect(hits[0]!.id).toBe("composing.undo-send");

    const keywordHits = searchSettings("keyring");
    expect(keywordHits.some((h) => h.id === "privacy.safety-overview")).toBe(
      true,
    );
  });

  it("finds reading.remote-images-default via privacy/tracking queries", () => {
    for (const query of ["privacy", "tracking", "tracking pixels", "remote images"]) {
      const hits = searchSettings(query);
      expect(
        hits.some((h) => h.id === "reading.remote-images-default"),
        `query "${query}" should find reading.remote-images-default`,
      ).toBe(true);
    }
  });

  it("filters Linux-only settings by platform", () => {
    const linuxHits = searchSettings("wayland", { platform: "linux" });
    expect(linuxHits.some((h) => h.id === "general.linux-compat")).toBe(true);

    const macHits = searchSettings("wayland", { platform: "macos" });
    expect(macHits.some((h) => h.id === "general.linux-compat")).toBe(false);

    const unknownHits = searchSettings("wayland", { platform: null });
    expect(unknownHits.some((h) => h.id === "general.linux-compat")).toBe(
      false,
    );
  });
});

describe("SettingsSidebar — keyboard search & jump list", () => {
  it("swaps section list for listbox on query, navigates with arrows, jumps on Enter, and clears", () => {
    const onSelectSection = vi.fn();
    const onJumpToSetting = vi.fn();
    render(
      <SettingsSidebar
        section="general"
        onSelectSection={onSelectSection}
        platform="linux"
        onJumpToSetting={onJumpToSetting}
      />,
    );

    const input = screen.getByRole("combobox", { name: "Search settings" });
    fireEvent.change(input, { target: { value: "swipe" } });

    const listbox = screen.getByRole("listbox", { name: "Matching settings" });
    const options = within(listbox).getAllByRole("option");
    expect(options.length).toBeGreaterThanOrEqual(4);
    expect(options[0]!.getAttribute("aria-selected")).toBe("true");

    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(options[1]!.getAttribute("aria-selected")).toBe("true");

    fireEvent.keyDown(input, { key: "ArrowUp" });
    expect(options[0]!.getAttribute("aria-selected")).toBe("true");

    fireEvent.keyDown(input, { key: "Enter" });
    expect(onJumpToSetting).toHaveBeenCalledTimes(1);
    expect(onJumpToSetting).toHaveBeenCalledWith(
      "general",
      "general.swipe-right",
    );
    expect((input as HTMLInputElement).value).toBe("");
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("clears search on Escape and focuses search on Ctrl+F / Cmd+F", () => {
    render(
      <SettingsSidebar
        section="general"
        onSelectSection={vi.fn()}
        platform="linux"
      />,
    );
    const input = screen.getByRole("combobox", { name: "Search settings" });
    fireEvent.keyDown(window, { key: "f", metaKey: true });
    expect(document.activeElement).toBe(input);

    fireEvent.change(input, { target: { value: "undo" } });
    expect(screen.getByRole("listbox")).toBeTruthy();

    fireEvent.keyDown(input, { key: "Escape" });
    expect((input as HTMLInputElement).value).toBe("");
    expect(screen.queryByRole("listbox")).toBeNull();
  });
});

describe("SettingsPage — jump, highlight, and index-to-DOM integrity", () => {
  it("jumps to the target section, highlights the row transiently, and focuses an inner control without toggling", async () => {
    const scrollSpy = vi.fn();
    Element.prototype.scrollIntoView = scrollSpy;

    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await screen.findByText("Start at login");

    vi.useFakeTimers();
    const input = screen.getByRole("combobox", { name: "Search settings" });
    fireEvent.change(input, { target: { value: "Undo Send" } });
    fireEvent.keyDown(input, { key: "Enter" });

    // Switched to Composing section and highlighted the row
    const row = document.querySelector<HTMLElement>(
      '[data-setting-id="composing.undo-send"]',
    );
    expect(row).toBeTruthy();
    expect(row!.getAttribute("data-highlighted")).toBe("true");
    expect(row!.className).toContain("bg-m3-primary-container/20");
    expect(row!.className).toContain("border-l-2");
    expect(row!.className).toContain("border-primary");
    expect(row!.className).toContain("!ring-2");
    expect(scrollSpy).toHaveBeenCalled();

    // Inner control received focus (not the row container)
    expect(row!.contains(document.activeElement)).toBe(true);
    expect(document.activeElement).not.toBe(row);

    // Highlight clears after 1.5s
    act(() => {
      vi.advanceTimersByTime(1600);
    });
    expect(row!.getAttribute("data-highlighted")).toBeNull();
    expect(row!.className).not.toContain("bg-m3-primary-container/20");
  });

  it("every SETTINGS_INDEX entry has a unique id, valid sidebar section, and renders a matching data-setting-id", async () => {
    const sidebarSectionIds = new Set(
      SIDEBAR_GROUPS.flatMap((g) => g.items.map((item) => item.id)),
    );
    const seenIds = new Set<string>();
    for (const entry of SETTINGS_INDEX) {
      expect(seenIds.has(entry.id), `duplicate id ${entry.id}`).toBe(false);
      seenIds.add(entry.id);
      expect(
        sidebarSectionIds.has(entry.section),
        `unknown section ${entry.section}`,
      ).toBe(true);
    }

    render(
      <SettingsPage
        onReturnToWorkspace={vi.fn()}
        platform="linux"
      />,
    );
    await screen.findByText("Start at login");

    // Visit every section once and verify every indexed setting id exists in DOM.
    const bySection = new Map<string, string[]>();
    for (const entry of SETTINGS_INDEX) {
      const list = bySection.get(entry.section) ?? [];
      list.push(entry.id);
      bySection.set(entry.section, list);
    }

    for (const group of SIDEBAR_GROUPS) {
      for (const item of group.items) {
        fireEvent.click(screen.getByRole("button", { name: item.label }));
        const expectedIds = bySection.get(item.id) ?? [];
        expect(expectedIds.length, `section ${item.id} indexed`).toBeGreaterThan(
          0,
        );
        for (const id of expectedIds) {
          expect(
            document.querySelector(`[data-setting-id="${id}"]`),
            `missing data-setting-id="${id}" in section ${item.id}`,
          ).toBeTruthy();
        }
      }
    }
  });
});
