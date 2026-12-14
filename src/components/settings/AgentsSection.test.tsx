import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type {
  AgentDefinitionReportDto,
  AppSettings,
  ModelDto,
} from "@/lib/tauri";
import AgentsSection from "./AgentsSection";

const mockUseAgentCatalog = vi.fn<() => AgentDefinitionReportDto[]>(() => []);
const mockClearAgentCatalogCache = vi.fn();
const mockPatchAgentOverrides = vi.fn(() => Promise.resolve());

vi.mock("@/hooks/useAgentCatalog", () => ({
  useAgentCatalog: () => mockUseAgentCatalog(),
  clearAgentCatalogCache: () => mockClearAgentCatalogCache(),
}));

vi.mock("@/hooks/useAgentOverridesWrites", () => ({
  useAgentOverridesWrites: () => ({
    settings: null,
    rolledBackWrites: 0,
    patchAgentOverrides: mockPatchAgentOverrides,
  }),
}));

function agentRow(
  overrides: Partial<AgentDefinitionReportDto> = {},
): AgentDefinitionReportDto {
  return {
    name: "explore",
    description: "Fast local codebase lookup.",
    scope: "user",
    path: "/home/u/.agents/explore.md",
    file: { model: null, thinking: null, tools: ["read", "grep"], permission: null },
    override: { model: null, thinking: null, tools: null, permission: null },
    effective: { model: null, thinking: null, tools: ["read", "grep"], permission: null },
    source: {
      model: "parent",
      thinking: "parent",
      tools: "file",
      permission: "parent",
    },
    toolsRefused: [],
    filePermission: null,
    frontmatterNotes: [],
    shadowed: [],
    ...overrides,
  };
}

function settingsWith(overrides: Partial<AppSettings> = {}): AppSettings {
  return {
    theme: "dark",
    palette: null,
    paneLayout: {},
    defaultTrustNewSpaces: false,
    defaultModel: null,
    defaultThinkingLevel: null,
    enabledTools: [],
    providers: [{ id: "anthropic", name: "Anthropic" }],
    mcpServers: {},
    agentOverrides: {},
    font: { sizePx: 14, uiFamily: null, codeFamily: null },
    spinnerStyle: null,
    emptyStateAnimation: null,
    ...overrides,
  } as unknown as AppSettings;
}

const MODELS: ModelDto[] = [
  {
    id: "claude-sonnet-4",
    provider: "anthropic",
    displayName: "Claude Sonnet 4",
    selectable: true,
    supportsTools: true,
    thinkingLevels: ["none", "low", "medium", "high"],
  } as unknown as ModelDto,
];

beforeEach(() => {
  mockUseAgentCatalog.mockReset();
  mockPatchAgentOverrides.mockReset();
  // The section takes NO Space: with the Space tabs gone it reads the
  // USER-LEVEL catalog (`listAgentDefinitionsForSpace(null)`), and there is no
  // `activeSpacePath` in the store to seed. `useAgentCatalog` is mocked whole
  // below, so this line existed only to give the mock a Space to be asked for.
});

afterEach(() => {
  cleanup();
});

describe("AgentsSection", () => {
  it("renders agent cards with scope pills, keeps tools collapsed by default, and toggles tool chips on Customize", () => {
    mockUseAgentCatalog.mockReturnValue([
      agentRow({ name: "explore", scope: "user" }),
      agentRow({
        name: "reviewer",
        scope: "space",
        path: "/repo/.agents/reviewer.md",
        description: "Reviews pull requests.",
      }),
    ]);

    render(
      <AgentsSection
        settings={settingsWith()}
        models={MODELS}
        tools={["read", "grep", "bash"]}
        thinkingLevelUnion={["none", "low", "medium", "high"]}
      />,
    );

    const exploreCard = document.querySelector(
      '[data-agent-card="explore"]',
    ) as HTMLElement;
    expect(within(exploreCard).getByText("Global")).toBeTruthy();
    expect(within(exploreCard).getByText("Fast local codebase lookup.")).toBeTruthy();
    // Tools picker starts collapsed (no tool chips rendered until expanded).
    expect(
      within(exploreCard).queryByRole("checkbox", {
        name: "Override tool bash for explore",
      }),
    ).toBeNull();

    // Expand tools and toggle `bash`.
    fireEvent.click(
      within(exploreCard).getByRole("button", {
        name: "Customize tools for explore",
      }),
    );
    const bashChip = within(exploreCard).getByRole("checkbox", {
      name: "Override tool bash for explore",
    });
    expect(bashChip.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(bashChip);
    expect(mockPatchAgentOverrides).toHaveBeenCalledWith({
      explore: { tools: ["bash"] },
    });
  });

  it("filters cards by search query and resets overrides with the Reset button", () => {
    mockUseAgentCatalog.mockReturnValue([
      agentRow({ name: "explore" }),
      agentRow({
        name: "general",
        path: "/home/u/.agents/general.md",
        description: "General implementation agent.",
      }),
    ]);

    render(
      <AgentsSection
        settings={settingsWith({
          agentOverrides: {
            explore: { model: "anthropic/claude-sonnet-4", thinking: "medium" },
            general: { thinking: "high" },
          },
        })}
        models={MODELS}
        tools={["read", "bash"]}
        thinkingLevelUnion={["none", "medium", "high"]}
      />,
    );

    fireEvent.change(screen.getByRole("searchbox", { name: "Search agents" }), {
      target: { value: "exp" },
    });
    expect(document.querySelector('[data-agent-card="explore"]')).toBeTruthy();
    expect(document.querySelector('[data-agent-card="general"]')).toBeNull();

    fireEvent.click(
      screen.getByRole("button", { name: "Reset explore overrides" }),
    );
    expect(mockPatchAgentOverrides).toHaveBeenCalledWith({
      general: { thinking: "high" },
    });
  });

  it("hides frontmatter notes behind a collapsible disclosure and exposes stale overrides when a Space is open", () => {
    mockUseAgentCatalog.mockReturnValue([
      agentRow({
        name: "explore",
        frontmatterNotes: [{ unknownKey: "mode" }],
      }),
    ]);

    render(
      <AgentsSection
        settings={settingsWith({
          agentOverrides: { ghost: { thinking: "low" } },
        })}
        models={MODELS}
        tools={["read"]}
        thinkingLevelUnion={["low"]}
      />,
    );

    expect(screen.queryByText(/Unknown frontmatter key: mode/)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /1 file note/ }));
    expect(screen.getByText("Unknown frontmatter key: mode")).toBeTruthy();

    // Stale override is removable.
    expect(screen.getByText("ghost")).toBeTruthy();
    fireEvent.click(
      screen.getByRole("button", { name: "Remove ghost override" }),
    );
    expect(mockPatchAgentOverrides).toHaveBeenCalledWith({});
  });
});
