import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import { resetStores } from "@/test/resetStores";
import { useOnboarding } from "@/store/onboarding";
import { useMail } from "@/store/mail";
import { defaultMailSettings } from "@/store/mailDefaults";
import { useSettings } from "@/store/settings";
import OnboardingFlow from "./OnboardingFlow";
import GeneralSection from "@/components/settings/GeneralSection";
import type { AppSettings } from "@/lib/tauri";

vi.mock("@/lib/tauri", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("@/lib/tauri");
  return {
    ...actual,
    getSettings: vi.fn(),
    saveSettings: vi.fn().mockResolvedValue(undefined),
    listModels: vi.fn().mockResolvedValue([
      {
        id: "claude-sonnet-4",
        provider: "anthropic",
        contextWindow: 200000,
        supportsThinking: true,
        thinkingLevels: ["low", "medium", "high"],
        supportsTools: true,
        selectable: true,
      },
    ]),
    listKnownProviders: vi.fn().mockResolvedValue([
      {
        id: "anthropic",
        name: "Anthropic",
        baseUrl: "https://api.anthropic.com",
        api: "anthropic-messages",
        keyUrl: "https://console.anthropic.com/settings/keys",
      },
    ]),
    getProviderBudget: vi.fn().mockResolvedValue([]),
    listSessions: vi.fn().mockResolvedValue([]),
    listSkills: vi.fn().mockResolvedValue([]),
    listAgentDefinitionsForSpace: vi.fn().mockResolvedValue([]),
    listSpaceListing: vi
      .fn()
      .mockResolvedValue({ entries: [], truncated: false }),
    listCompletionEntries: vi
      .fn()
      .mockResolvedValue({ entries: [], truncated: false }),
    startSession: vi.fn().mockImplementation(async (cwd: string) => ({
      sessionId: `sess-${cwd}`,
      cwd,
      capabilities: {},
      archived: false,
    })),
    sendPrompt: vi.fn().mockResolvedValue("end_turn"),
    deleteSpace: vi.fn().mockResolvedValue(undefined),
    externalOpen: vi.fn().mockResolvedValue(undefined),
    getBoard: vi.fn().mockResolvedValue([
      {
        stage: {
          slug: "backlog",
          label: "Backlog",
          sortOrder: 0,
          onEnterSkill: null,
          auto: false,
          promptPrefix: null,
          nextSlugs: null,
          nextOutcomes: null,
          positionX: null,
          positionY: null,
        },
        tasks: [],
      },
    ]),
    createStage: vi
      .fn()
      .mockImplementation(async (_sp: string, slug: string) => ({
        slug,
        label: slug,
        sortOrder: 0,
        onEnterSkill: null,
        auto: false,
        promptPrefix: null,
        nextSlugs: null,
        nextOutcomes: null,
        positionX: null,
        positionY: null,
      })),
    renameStage: vi.fn().mockResolvedValue(undefined),
    setStageSkill: vi.fn().mockResolvedValue(undefined),
    setStageAuto: vi.fn().mockResolvedValue(undefined),
    setStagePromptPrefix: vi.fn().mockResolvedValue(undefined),
    setStagePosition: vi.fn().mockResolvedValue(undefined),
    setStageNext: vi.fn().mockResolvedValue(undefined),
    deleteStage: vi.fn().mockResolvedValue(undefined),
    reorderStages: vi.fn().mockResolvedValue(undefined),
    setBoardStrict: vi.fn().mockResolvedValue(undefined),
    setAutoGuards: vi.fn().mockResolvedValue(undefined),
  };
});

import { getSettings, saveSettings } from "@/lib/tauri";

const baseSettings: AppSettings = {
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
  defaultThinkingLevels: {},
  agentOverrides: {},
  spinnerStyle: null,
  emptyStateAnimation: null,
  filePolicy: { reads: "allow", writes: "allow", shell: "allow", rules: [] },
  web: {
    braveApiKey: "",
    tavilyApiKey: "",
    perplexityApiKey: "",
    keenableApiKey: "",
    searxngUrl: "",
    defaultProvider: "auto",
    proxy: "",
  },
  sessionNamingEnabled: true,
  sessionNamingModel: null,
  sessionNamingReasoning: null,
  attentionAlertsEnabled: true,
  attentionAlertDelaySecs: 15,
  attentionAlertSound: "pop",
  mailModeEnabled: true,
  primaryMode: "spaces",
  chatEnabled: true,
  chat: {
    defaultModel: null,
    defaultThinkingLevel: null,
    allowFileEdits: false,
    allowShell: false,
    allowCodemode: false,
    allowSubagents: false,
    allowMcp: false,
    filePolicy: { reads: "sandboxed", writes: "sandboxed", shell: "ask" },
  },
  modeOrder: null,
  closeToTray: false,
  startAtLogin: false,
};

beforeEach(() => {
  window.localStorage.clear();
  resetStores();
  useMail.setState({ loadedOnce: true, settings: defaultMailSettings() });
  vi.clearAllMocks();
  vi.mocked(getSettings).mockResolvedValue(baseSettings);
  useSettings.setState({ settings: baseSettings, loaded: true });
});

describe("OnboardingFlow", () => {
  it("keeps compact navigation and the visible step heading in sync", () => {
    useOnboarding.getState().start(0);
    render(<OnboardingFlow onFinish={vi.fn()} />);
    const picker = screen.getByRole("combobox", { name: "Setup step" });
    fireEvent.change(picker, { target: { value: "theme" } });
    expect(
      screen.getByRole("heading", { name: "Pick your theme" }),
    ).toBeTruthy();
    expect(
      screen.getByRole("button", { current: "step", name: "Appearance" }),
    ).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Email account" }));
    expect((picker as HTMLSelectElement).value).toBe("mail");
  });

  it("starts with mail, then offers AI setup or local Smart Views", () => {
    useOnboarding.getState().start(0);
    render(<OnboardingFlow onFinish={vi.fn()} />);
    expect(
      screen.getByRole("button", { name: /Connect Fastmail/ }),
    ).toBeTruthy();
    expect(screen.queryByText("Sync history window")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /Continue/ }));
    expect(screen.queryByTestId("model-defaults-card")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Set up AI later" }));
    expect(screen.getByRole("heading", { name: /Smart Views/ })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Continue/ }));
    expect(screen.getByText("Pick your theme")).toBeTruthy();
  });

  it("saves the chosen default before offering opt-in writing help", async () => {
    useOnboarding.getState().start(1);
    render(<OnboardingFlow onFinish={vi.fn()} />);
    fireEvent.click(
      await screen.findByRole("button", { name: "Add Anthropic" }),
    );
    fireEvent.click(screen.getByRole("button", { name: /Continue/ }));
    fireEvent.click(
      await screen.findByRole("radio", { name: /claude-sonnet-4/ }),
    );
    expect(saveSettings).toHaveBeenCalledWith(
      expect.objectContaining({ defaultModel: "anthropic/claude-sonnet-4" }),
    );
    fireEvent.click(screen.getByRole("button", { name: /Continue/ }));
    expect(
      screen
        .getByRole("switch", { name: "Write like me" })
        .getAttribute("aria-checked"),
    ).toBe("false");
  });

  it("Provider step adds a provider and updates settings immediately", async () => {
    useOnboarding.getState().start(1);
    render(<OnboardingFlow onFinish={vi.fn()} />);

    expect(screen.getByText("Connect an AI provider")).toBeTruthy();

    const addAnthropic = await screen.findByRole("button", {
      name: "Add Anthropic",
    });
    fireEvent.click(addAnthropic);

    expect(saveSettings).toHaveBeenCalledWith(
      expect.objectContaining({
        providers: expect.arrayContaining([
          expect.objectContaining({ id: "anthropic", name: "Anthropic" }),
        ]),
      }),
    );
  });

  it("Appearance picks theme mode and palette live", async () => {
    useOnboarding.getState().start(6);
    render(<OnboardingFlow onFinish={vi.fn()} />);

    expect(screen.getByText("Pick your theme")).toBeTruthy();

    fireEvent.click(screen.getByRole("radio", { name: /Light/i }));
    expect(saveSettings).toHaveBeenCalledWith(
      expect.objectContaining({ theme: "light" }),
    );

    fireEvent.click(screen.getByRole("radio", { name: "Dracula" }));
    expect(saveSettings).toHaveBeenCalledWith(
      expect.objectContaining({ palette: "dracula" }),
    );
  });

  it("GeneralSection renders the Run onboarding button and calls onRunOnboarding", () => {
    const onRunOnboarding = vi.fn();
    render(
      <GeneralSection
        settings={baseSettings}
        models={[]}
        tools={["read", "edit"]}
        onSave={vi.fn()}
        onToggleTool={vi.fn()}
        onRunOnboarding={onRunOnboarding}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Run onboarding" }));
    expect(onRunOnboarding).toHaveBeenCalledTimes(1);
  });
});
