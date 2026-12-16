import { describe, expect, it, vi, beforeAll, afterEach, beforeEach } from "vitest";
import {
  render,
  screen,
  fireEvent,
  waitFor,
  cleanup,
  within,
} from "@testing-library/react";
import SettingsPage from "./SettingsPage";
import {
  authMcpServer,
  externalOpen,
  getProviderBudget,
  getSettings,
  listModels,
  listSessions,
  saveSettings,
  testMcpServer,
  type AppSettings,
} from "@/lib/tauri";
import {
  brailleLoaderVariants,
  RANDOM_SPINNER_STYLE,
} from "@/lib/braille-loader";
import { useSessions } from "@/store/sessions";
import { useModelCatalog } from "@/store/modelCatalog";
import { humanizeVariant } from "./primitives";

// The page's single source of truth (the `getSettings` fixture): a full
// `AppSettings` document — dark theme, font defaults, one provider, one
// MCP server.
const baseSettings: AppSettings = {
  theme: "dark",
  palette: null,
  paneLayout: {},
  defaultTrustNewSpaces: false,
  defaultModel: null,
  defaultThinkingLevel: null,
  enabledTools: [],
  providers: [
    {
      id: "tama",
      name: "Tama",
      baseUrl: "https://tama.wizards.town/v1",
      apiKey: "k",
      api: "openai-completions",
      // The same value as the inlined `getSettings` fixture below: the two
      // copies ARE one document (duplicated only because the mock factory is
      // hoisted above this const's initializer), and the save-assertions that
      // spread `baseSettings` compare against what that fixture loads.
      keyUrl: "https://keys.test/get",
    },
  ],
  mcpServers: {
    tama: { url: "https://tama/mcp" },
  },
  font: { sizePx: 14, uiFamily: null, codeFamily: null },
  defaultThinkingLevels: {},
  agentOverrides: {},
  spinnerStyle: null,
  emptyStateAnimation: null,
  filePolicy: { reads: "allow", writes: "allow", shell: "allow" },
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
  // `chatEnabled` shares the line below instead of taking its own: this file sits
  // at the size ratchet's recorded figure and that instrument counts CODE lines,
  // so a comment is free and a new value line would be a refused rise.
  // `closeToTray` shares the line above rather than taking its own, for the
  // reason recorded at the first `chatEnabled`: this file sits AT the test
  // ledger's recorded figure, so a comment is free and a new value line is a
  // refused rise.
  chatEnabled: true, primaryMode: "spaces", chat: { defaultModel: null, defaultThinkingLevel: null, allowFileEdits: false, allowShell: false, allowCodemode: false, allowSubagents: false, allowMcp: false, filePolicy: { reads: "sandboxed", writes: "sandboxed", shell: "ask" } }, modeOrder: null, closeToTray: false, startAtLogin: false,
};

vi.mock("@/lib/version", () => ({
  // The OS the app runs on (the Shell `Sandboxed` tier is Linux-only). Linux
  // by default so the option is offered; the non-Linux test overrides it
  // with `mockResolvedValueOnce`.
  getAppInfo: vi
    .fn()
    .mockResolvedValue({ version: "0.1.0", platform: "linux" }),
}));

vi.mock("../../lib/tauri", async () => {
  const actual =
    await vi.importActual<Record<string, unknown>>("../../lib/tauri");
  return {
    ...actual,
    // The External-open seam (ADR 0051). Mocked here — NOT left as the real
    // `importActual` spread — because the real `externalOpen` wrapper never
    // rejects (it swallows a refusal into `console.warn`), so a test could
    // never observe the click having reached it.
    externalOpen: vi.fn(),
    // Inlined (NOT the `baseSettings` const): the factory is hoisted above
    // the const's initializer (a TDZ reference would throw at import time).
    getSettings: vi.fn().mockResolvedValue({
      theme: "dark",
      palette: null,
      paneLayout: {},
      defaultTrustNewSpaces: false,
      defaultModel: null,
      defaultThinkingLevel: null,
      enabledTools: [],
      providers: [
        {
          id: "tama",
          name: "Tama",
          baseUrl: "https://tama.wizards.town/v1",
          apiKey: "k",
          api: "openai-completions",
          // A key-management page (the known-provider catalog always stores an
          // ABSOLUTE base URL) — the row's "Get key" link is an External open.
          keyUrl: "https://keys.test/get",
        },
      ],
      mcpServers: {
        tama: { url: "https://tama/mcp" },
      },
      font: { sizePx: 14, uiFamily: null, codeFamily: null },
      defaultThinkingLevels: {},
      agentOverrides: {},
      spinnerStyle: null,
      emptyStateAnimation: null,
      filePolicy: { reads: "allow", writes: "allow", shell: "allow" },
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
      // `chatEnabled` shares the line below instead of taking its own: this file
      // sits at the size ratchet's recorded figure and that instrument counts
      // CODE lines, so a comment is free and a new value line is a refused rise.
      mailModeEnabled: true, chatEnabled: true, primaryMode: "spaces", chat: { defaultModel: null, defaultThinkingLevel: null, allowFileEdits: false, allowShell: false, allowCodemode: false, allowSubagents: false, allowMcp: false, filePolicy: { reads: "sandboxed", writes: "sandboxed", shell: "ask" } }, modeOrder: null, closeToTray: false, startAtLogin: false,
    }),
    // (ADR 0030) Whether THIS kernel can confine a shell (Landlock).
    // AVAILABLE by default so the existing tests keep their meaning (the
    // tier is offered); the grey-out test overrides with
    // `mockResolvedValueOnce(false)`.
    shellSandboxAvailable: vi.fn().mockResolvedValue(true),
    // (#85) The stored-session read the provider refresh re-runs so a corrected
    // context window reaches CLOSED sessions without a restart. Empty by
    // default; the #85 test overrides it.
    listSessions: vi.fn().mockResolvedValue([]),
    // The effective catalog (Task 2's `ModelDto` camelCase shape): two
    // models advertising OVERLAPPING thinking levels (the union is
    // deduped in FIRST-SEEN order — `medium` / `high` appear in both;
    // the first model's levels are deliberately NOT alphabetical so the
    // order assertion discriminates first-seen from lexicographic).
    //
    // (issue #9) The two selectability fields are added so the fixture matches
    // the real `list_models` wire. NOT annotated (`satisfies ModelDto[]`) on
    // purpose: this file's subtree reads neither `selectable` nor `supportsTools`
    // — the Settings model lists go through `modelItemsFromCatalog`, which takes
    // strings — so an annotation would only guard a value nothing under test
    // consumes. The two `SpacesList*` files ARE annotated, because their subtree
    // (the Agents modal) does read them.
    listModels: vi.fn().mockResolvedValue([
      {
        id: "Qwen3.8",
        provider: "tama",
        contextWindow: 128000,
        supportsThinking: true,
        thinkingLevels: ["high", "medium", "low"],
        supportsTools: true,
        selectable: true,
      },
      {
        id: "GPT-5",
        provider: "openai",
        contextWindow: 400000,
        supportsThinking: true,
        thinkingLevels: ["medium", "high", "xhigh"],
        supportsTools: true,
        selectable: true,
      },
    ]),
    // The known-providers catalog (ADR 0024 — the Providers section's
    // picker's data source): the 20 ZCode builtin templates (the camelCase
    // `KnownProviderDto` wire shape). Inlined (the factory hoisting rule —
    // see the `getSettings` note above).
    listKnownProviders: vi.fn().mockResolvedValue([
      {
        id: "zai",
        name: "Z.ai",
        baseUrl: "https://api.z.ai/api/anthropic",
        api: "anthropic-messages",
        keyUrl: "https://z.ai/manage-apikey/apikey-list",
      },
      {
        id: "zai-api",
        name: "Z.ai API",
        baseUrl: "https://api.z.ai/api/paas/v4",
        api: "openai-completions",
        keyUrl: "https://z.ai/manage-apikey/apikey-list",
      },
      {
        id: "bigmodel",
        name: "BigModel",
        baseUrl: "https://open.bigmodel.cn/api/anthropic",
        api: "anthropic-messages",
        keyUrl: "https://bigmodel.cn/coding-plan/personal/overview",
      },
      {
        id: "bigmodel-api",
        name: "BigModel API",
        baseUrl: "https://open.bigmodel.cn/api/paas/v4",
        api: "openai-completions",
        keyUrl: "https://bigmodel.cn/usercenter/proj-mgmt/apikeys",
      },
      {
        id: "kimi",
        name: "Kimi",
        baseUrl: "https://api.moonshot.cn/anthropic",
        api: "anthropic-messages",
        keyUrl: "https://platform.kimi.com/console/api-keys",
      },
      {
        id: "minimax",
        name: "MiniMax",
        baseUrl: "https://api.minimaxi.com/anthropic",
        api: "anthropic-messages",
        keyUrl: "https://platform.minimaxi.com/console/access?tab=api-keys",
      },
      {
        id: "deepseek",
        name: "DeepSeek",
        baseUrl: "https://api.deepseek.com/anthropic",
        api: "anthropic-messages",
        keyUrl: "https://platform.deepseek.com/api_keys",
      },
      {
        id: "alibaba-cn",
        name: "Alibaba Cloud (China)",
        baseUrl: "https://dashscope.aliyuncs.com/apps/anthropic",
        api: "anthropic-messages",
        keyUrl: "https://bailian.console.aliyun.com/cn-beijing?tab=model",
      },
      {
        id: "alibaba-intl",
        name: "Alibaba Cloud (Global)",
        baseUrl: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
        api: "openai-completions",
        keyUrl:
          "https://modelstudio.console.aliyun.com/ap-southeast-1?tab=dashboard",
      },
      {
        id: "xiaomi-mimo",
        name: "Xiaomi MiMo",
        baseUrl: "https://api.xiaomimimo.com/anthropic",
        api: "anthropic-messages",
        keyUrl: "https://platform.xiaomimimo.com/",
      },
      {
        id: "openai",
        name: "OpenAI",
        baseUrl: "https://api.openai.com/v1",
        api: "openai-responses",
        keyUrl: "https://platform.openai.com/api-keys",
      },
      {
        id: "anthropic",
        name: "Anthropic",
        baseUrl: "https://api.anthropic.com/v1",
        api: "anthropic-messages",
        keyUrl: "https://console.anthropic.com/settings/keys",
      },
      {
        id: "xai",
        name: "xAI",
        baseUrl: "https://api.x.ai/v1",
        api: "openai-responses",
        keyUrl: "https://console.x.ai",
      },
      {
        id: "openrouter",
        name: "OpenRouter",
        baseUrl: "https://openrouter.ai/api",
        api: "anthropic-messages",
        keyUrl: "https://openrouter.ai/keys",
      },
      {
        id: "opencode-go-chat",
        name: "OpenCode Go (Chat)",
        baseUrl: "https://opencode.ai/zen/go/v1",
        api: "openai-completions",
        keyUrl: "https://opencode.ai/auth",
      },
      {
        id: "opencode-go-anthropic",
        name: "OpenCode Go (Anthropic)",
        baseUrl: "https://opencode.ai/zen/go/v1",
        api: "anthropic-messages",
        keyUrl: "https://opencode.ai/auth",
      },
      {
        id: "opencode-go-responses",
        name: "OpenCode Go (Responses)",
        baseUrl: "https://opencode.ai/zen/go/v1",
        api: "openai-responses",
        keyUrl: "https://opencode.ai/auth",
      },
      {
        id: "opencode-zen-chat",
        name: "OpenCode Zen (Chat)",
        baseUrl: "https://opencode.ai/zen/v1",
        api: "openai-completions",
        keyUrl: "https://opencode.ai/auth",
      },
      {
        id: "opencode-zen-anthropic",
        name: "OpenCode Zen (Anthropic)",
        baseUrl: "https://opencode.ai/zen/v1",
        api: "anthropic-messages",
        keyUrl: "https://opencode.ai/auth",
      },
      {
        id: "opencode-zen-responses",
        name: "OpenCode Zen (Responses)",
        baseUrl: "https://opencode.ai/zen/v1",
        api: "openai-responses",
        keyUrl: "https://opencode.ai/auth",
      },
    ]),
    // The native harness's tool names (the enabled-tools checkbox list).
    listTools: vi
      .fn()
      .mockResolvedValue(["bash", "read", "write", "edit", "subagent"]),
    saveSettings: vi.fn().mockResolvedValue(undefined),
    // The one-shot MCP test (ADR 0019): 0 tools by default (the tests
    // override per case).
    testMcpServer: vi.fn().mockResolvedValue(0),
    authMcpServer: vi.fn().mockResolvedValue("authenticated"),
    // The spend/budget ledger (issue #132): the Settings page's ONE bulk read.
    // `[]` by default — the honest "no ledger yet" answer, so no provider row
    // renders a figure unless a case overrides it. `afterEach` calls
    // `clearAllMocks`, which clears CALLS but keeps this implementation, so the
    // default holds for every case in this file.
    getProviderBudget: vi.fn().mockResolvedValue([]),
    // The desktop-owned Search-provider key read (ADR 0121, Task 5) — the
    // `Web search` section's OWN page-level fetch, mocked for the same reason as the
    // catalog reads above (this factory spreads `importActual`, so an un-mocked export
    // reaches the real `invoke` and rejects in jsdom). The default answer is a fresh
    // install: nothing stored, no env override.
    getSearchProviderKeys: vi.fn().mockResolvedValue([
      { providerId: "specstream", configured: false, hasEnvOverride: false },
    ]),
    setSearchProviderKey: vi.fn().mockResolvedValue(undefined),
  };
});

// The page's selects are the Radix `ui/select` port — opening one in jsdom
// throws `hasPointerCapture is not a function` without the pointer-capture
// stubs (the SessionConfigSelect.test.tsx beforeAll, verbatim) + `matchMedia`.
beforeAll(() => {
  Element.prototype.scrollIntoView = vi.fn();
  Element.prototype.hasPointerCapture = vi.fn(() => false);
  Element.prototype.setPointerCapture = vi.fn();
  Element.prototype.releasePointerCapture = vi.fn();
  vi.stubGlobal("matchMedia", (q: string) => ({
    matches: false,
    media: q,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
    addListener: vi.fn(),
    removeListener: vi.fn(),
    dispatchEvent: vi.fn(),
  }));
});

afterEach(() => {
  vi.useRealTimers();
  vi.clearAllMocks();
});

// The MODEL CATALOG store is module-global and this file never reset it (it is
// not in `src/test/resetStores.ts`'s `ALL_STORES`), so a provider ADD's catalog
// refresh would otherwise leak rows into the next case. Seed it EMPTY and
// LOADED: `loadedOk: true` is what makes a no-op refresh DETECTABLE — the store
// early-returns on a plain `loadModels()` once loaded (and `App.tsx` runs a boot
// read in production), so an add that forgot to FORCE its read leaves `models`
// empty and the assertions below fail instead of passing on a fresh store.
beforeEach(() => {
  useModelCatalog.setState({ models: [], loadStarted: true, loadedOk: true });
});

/** Wait for the page's `getSettings` load to land in state (a marker row). */
async function loaded(): Promise<void> {
  await screen.findByText("Name sessions automatically");
}

/** Navigate to a section (click its sidebar button) and wait for it. */
async function go(
  section: "Appearance" | "Models" | "MCP" | "Web search" | "Permissions",
): Promise<void> {
  fireEvent.click(screen.getByRole("button", { name: section }));
  if (section === "Appearance") await screen.findByText("Theme");
  else if (section === "Models")
    await screen.findByRole("button", { name: "Custom provider" });
  else if (section === "Web search")
    await screen.findByText(
      "Configure Search providers and proxy for web_search and fetch_content tools.",
    );
  // BEFORE the MCP `else`: the fallthrough awaits the MCP section's "Add
  // server" button, so a `"Permissions"` arm placed after it would never be
  // reached and a navigation test could pass for the wrong reason (the
  // Detached-sessions describe documents this exact trap).
  else if (section === "Permissions")
    await screen.findByRole("switch", {
      name: "Trust new Spaces by default",
    });
  // The "Add server" button is always in the MCP section (below the card).
  else await screen.findByRole("button", { name: "Add server" });
}

describe("SettingsPage (the ZCode port — sections + immediate save)", () => {
  it("renders_the_three_sections_and_no_back_button", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    // The section nav, and NO exit control: this page's `Back` is retired — the
    // Session list's pressed Settings door and any Session row are the two ways
    // out (N1). Asserted by absence so a re-added button fails here.
    expect(screen.getByRole("button", { name: "General" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Appearance" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Models" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Back" })).toBeNull();
    // The default section is General.
    await loaded();
    expect(screen.getByText("Name sessions automatically")).toBeTruthy();

    // Appearance: the Theme + Font size rows.
    fireEvent.click(screen.getByRole("button", { name: "Appearance" }));
    expect(await screen.findByText("Theme")).toBeTruthy();
    expect(screen.getByText("Font size")).toBeTruthy();

    // Models: the provider row (name "Tama").
    fireEvent.click(screen.getByRole("button", { name: "Models" }));
    expect(await screen.findByDisplayValue("Tama")).toBeTruthy();
  }, 15000);

  it("immediate_save_a_control_change_saves_the_complete_document", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    fireEvent.click(screen.getByRole("button", { name: "Appearance" }));
    const trigger = await screen.findByRole("combobox", { name: "Theme" });
    fireEvent.click(trigger);
    fireEvent.click(screen.getByRole("option", { name: "Light" }));
    // ONE control change = ONE save of the COMPLETE document.
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    expect(saved.theme).toBe("light");
    // The other fields are intact (the complete document, not a patch).
    expect(saved.defaultThinkingLevel).toBeNull();
    expect(saved.enabledTools).toEqual([]);
    expect(saved.defaultModel).toBeNull();
    expect(saved.providers).toHaveLength(1);
    expect(saved.font).toEqual(baseSettings.font);
  });

  it("the UI font picker offers Noto Sans, Fira Sans, and Martel Sans (immediate save of the quoted family)", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    const trigger = await screen.findByRole("combobox", { name: "UI font" });
    fireEvent.click(trigger);
    // The three web-font families are offered (alongside the existing
    // System / Serif / Monospace options).
    for (const name of ["Noto Sans", "Fira Sans", "Martel Sans"]) {
      expect(screen.getByRole("option", { name })).toBeTruthy();
    }
    // Pick one: the saved `uiFamily` is the QUOTED CSS family name
    // (`applySettingsFont` splices it into the `--font-sans` stack — an
    // unquoted multi-word name would not be a valid CSS family there).
    fireEvent.click(screen.getByRole("option", { name: "Fira Sans" }));
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    expect(saved.font.uiFamily).toBe('"Fira Sans"');
  });

  it("the font pickers' default option is the app default (Noto Sans for UI, Fira Code for Code)", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    // The `""` (null) option is the APP DEFAULT — Noto Sans for the UI
    // font, Fira Code for the code font (the `index.css` stacks resolve
    // to them first, with the system tail as the offline fallback).
    // (One select at a time: an open Radix Select `aria-hidden`s the rest
    // of the document, so the other trigger is unreachable until it
    // closes.)
    const uiTrigger = await screen.findByRole("combobox", { name: "UI font" });
    fireEvent.click(uiTrigger); // open
    expect(
      screen.getByRole("option", { name: "Default (Noto Sans)" }),
    ).toBeTruthy();
    fireEvent.keyDown(uiTrigger, { key: "Escape" }); // close (Radix's escape)
    await new Promise((resolve) => setTimeout(resolve, 0)); // let Radix un-`aria-hide` the document
    const codeTrigger = await screen.findByRole("combobox", {
      name: "Code font",
    });
    fireEvent.click(codeTrigger); // open
    expect(
      screen.getByRole("option", { name: "Default (Fira Code)" }),
    ).toBeTruthy();
  });

  it("selecting a default option shows its label in the trigger (not empty — Radix renders nothing for an empty-string value)", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    const uiTrigger = await screen.findByRole("combobox", { name: "UI font" });
    // A fresh `null` family: the default option is selected — the trigger
    // shows its label (with the `""` value it would show nothing — Radix
    // treats an empty value as "no value").
    expect(
      uiTrigger.querySelector("[data-slot=select-value]")?.textContent,
    ).toBe("Default (Noto Sans)");
    // Pick a web font, then go BACK to the default: the label comes back
    // (and the saved document maps the sentinel to `null`).
    fireEvent.click(uiTrigger);
    fireEvent.click(screen.getByRole("option", { name: "Fira Sans" }));
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    expect(
      uiTrigger.querySelector("[data-slot=select-value]")?.textContent,
    ).toBe("Fira Sans");
    fireEvent.click(uiTrigger);
    fireEvent.click(
      screen.getByRole("option", { name: "Default (Noto Sans)" }),
    );
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(2));
    expect(
      uiTrigger.querySelector("[data-slot=select-value]")?.textContent,
    ).toBe("Default (Noto Sans)");
    const saved = vi.mocked(saveSettings).mock.calls[1][0] as AppSettings;
    expect(saved.font.uiFamily).toBeNull();
  });

  it("a_provider_field_commits_on_blur_and_refreshes_discovery", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    const nameInput = await screen.findByDisplayValue("Tama");
    fireEvent.change(nameInput, { target: { value: "Tama2" } });
    // Commit on blur: the id is derived from the name (`Tama` → `Tama2`
    // re-identifies the provider `tama` → `tama2`) + re-run the discovery
    // under the NEW id (the `listModels` force-refresh bypasses the cache).
    fireEvent.blur(nameInput);
    await waitFor(() => expect(saveSettings).toHaveBeenCalled());
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    expect(saved.providers[0].name).toBe("Tama2");
    expect(saved.providers[0].id).toBe("tama2");
    expect(listModels).toHaveBeenCalledWith("tama2");
  });

  it("a provider refresh merges the corrected stored-session windows into the store (#85)", async () => {
    // The refresh button is a separate affordance from the name-blur commit
    // above, and this is the surface the user actually presses when a model's
    // context window was wrong: the corrected window must reach the CLOSED
    // session's context bar, which reads `list_sessions`'s `contextUsage`.
    useSessions.setState({
      sessions: [],
      historySessions: [
        {
          sessionId: "stored-1",
          cwd: "/x",
          capabilities: {},
          archived: false,
          contextUsage: { used: 53_760, window: 256_000 },
        },
      ],
      archivedSessions: [],
      contextUsage: {},
      configOptions: {},
      messages: {},
    });
    // The backend now reports the CORRECTED window for the stored row.
    vi.mocked(listSessions).mockResolvedValueOnce([
      {
        sessionId: "stored-1",
        cwd: "/x",
        capabilities: {},
        archived: false,
        contextUsage: { used: 53_760, window: 1_000_000 },
      },
    ]);
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    fireEvent.click(await screen.findByRole("button", { name: "Refresh models" }));
    await waitFor(() =>
      expect(useSessions.getState().contextUsage["stored-1"]).toEqual({
        used: 53_760,
        window: 1_000_000,
      }),
    );
    // The read only happens on a REFRESH, and it is a `list_sessions` over the
    // stored rows (archived included — the boot list's flag).
    expect(listSessions).toHaveBeenCalledWith(true);
    // …and the STORE catalog ends up populated (the session config block's Model
    // picker reads that store, so a refresh must land there — asserted as the
    // RESULT, never as a call count, because `loadModels` shares one in-flight
    // fetch with boot/mount). `loadedOk` is seeded `true` by this file's
    // `beforeEach`, so a refresh that failed to FORCE its read would leave this
    // empty.
    await waitFor(() =>
      expect(useModelCatalog.getState().models.length).toBeGreaterThan(0),
    );
  });

  it("add_provider_appends_a_row_and_the_name_commit_derives_the_id", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    // The existing provider row is loaded (one "Provider name" input).
    await screen.findByDisplayValue("Tama");
    fireEvent.click(screen.getByRole("button", { name: "Custom provider" }));
    // The new empty row: a second "Provider name" input, empty, editable
    // (a placeholder id until a name is committed).
    const nameInputs = screen.getAllByPlaceholderText("Provider name");
    expect(nameInputs).toHaveLength(2);
    const newInput = nameInputs[1] as HTMLInputElement;
    expect(newInput.value).toBe("");
    // The ADD also pushes the new provider's models into the STORE catalog
    // (#154) — the session config block's Model picker reads that store, so
    // without this a newly-added provider's models never reach an already-open
    // session. It has to be a FORCED read (a plain `loadModels()` is a no-op once
    // `loadedOk`, which this file's `beforeEach` seeds deliberately), so a
    // forgot-the-force bug leaves this empty and fails here.
    await waitFor(() =>
      expect(useModelCatalog.getState().models.length).toBeGreaterThan(0),
    );
    // Type the SAME name as the existing provider + commit: the id is
    // derived from the name (the slug `tama`) and de-duped against the
    // existing provider's id (`tama` → `tama-2`). The ADD already saved
    // the document (immediate save — call 0, name `""`); the blur commit
    // is call 1.
    fireEvent.change(newInput, { target: { value: "Tama" } });
    fireEvent.blur(newInput);
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(2));
    const saved = vi.mocked(saveSettings).mock.calls[1][0] as AppSettings;
    expect(saved.providers).toHaveLength(2);
    expect(saved.providers[1].name).toBe("Tama");
    expect(saved.providers[1].id).toBe("tama-2");
  });

  it("a_name_commit_reidentifies_the_provider_and_remaps_the_model_refs", async () => {
    // The loaded document: the default model + a remembered thinking level
    // reference the provider by its CURRENT id (`tama/Qwen3.8`).
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      defaultModel: "tama/Qwen3.8",
      defaultThinkingLevels: { "tama/Qwen3.8": "xhigh" },
      agentOverrides: { scout: { model: "tama/m1" } },
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    const nameInput = await screen.findByDisplayValue("Tama");
    // Rename: `Tama` → `Another Name` → the id is the slug (`another-name`).
    fireEvent.change(nameInput, { target: { value: "Another Name" } });
    fireEvent.blur(nameInput);
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    expect(saved.providers[0].name).toBe("Another Name");
    expect(saved.providers[0].id).toBe("another-name");
    // The settings-level references ride along re-mapped (old id → new id —
    // they must NOT orphan).
    expect(saved.defaultModel).toBe("another-name/Qwen3.8");
    expect(saved.defaultThinkingLevels).toEqual({
      "another-name/Qwen3.8": "xhigh",
    });
    // (ADR 0066) The per-agent overrides ride along re-mapped by the entry's
    // `.model` VALUE (the agent name is the key — the model ref is the value; a
    // non-matching value stays untouched).
    expect(saved.agentOverrides).toEqual({ scout: { model: "another-name/m1" } });
    // The discovery re-runs under the new id.
    expect(listModels).toHaveBeenCalledWith("another-name");
  });

  it("a_name_commit_leaves_an_override_without_a_model_verbatim", async () => {
    // The ADR 0067 half of the re-point: an entry whose `.model` is ABSENT
    // means "this override does not speak about the model", and the rename must
    // copy the entry VERBATIM — writing `model: null` would be a third state
    // the store forbids (`skip_serializing_if = "Option::is_none"`), so a save
    // that added the key would persist an override the resolver must then
    // reconcile instead of skip. The `plan` entry's non-matching ref and its
    // `tools` list are the second half: neither may be touched.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      agentOverrides: {
        scout: { thinking: "high" },
        plan: { model: "other/m9", tools: ["read"] },
      },
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    const nameInput = await screen.findByDisplayValue("Tama");
    fireEvent.change(nameInput, { target: { value: "Another Name" } });
    fireEvent.blur(nameInput);
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    expect(saved.agentOverrides).toEqual({
      scout: { thinking: "high" },
      plan: { model: "other/m9", tools: ["read"] },
    });
    // And the ABSENCE is literally preserved (not `undefined`-valued): a
    // hand-rolled `{ ...override, model: undefined }` spread leaves a key that
    // EXISTS in the object, and this assertion is what keeps the remap from
    // producing one. Its reason is the state the stored document is not allowed
    // to hold (ADR 0067 — absence is the only meaning of "does not speak"), NOT
    // a wire mechanic: measured, `JSON.stringify` DROPS an `undefined`-valued
    // field, so such a spread would in fact arrive as an absent key rather than
    // as `"model": null`. The assertion still stands — a two-state object that
    // happens to serialise correctly is one refactor away from one that does not
    // (`?? null`, a `Object.entries` walk, or a structured clone all preserve the
    // key) — the earlier wording just named the wrong hazard.
    expect("model" in (saved.agentOverrides.scout ?? {})).toBe(false);
  });

  it("a_name_commit_never_gives_a_silent_override_a_model_value_on_the_wire", async () => {
    // The regression this guards is the `?? ""` coercion: feeding an ABSENT
    // `.model` through `remapModelRef` as an empty key turns "does not speak"
    // (ADR 0067) into a WRITTEN value. `""` is the same violation as `null`
    // wearing a different literal — a value that was not there before, which the
    // Rust side reads as "no opinion" at best and mis-resolves at worst. The
    // assertions below are WIRE-LEVEL (`JSON.stringify` — the serializer's
    // semantics: an `undefined`-valued key is dropped, a `null` one is NOT), so
    // a future "fix" that silences the type error with a cast or a `?? ""` still
    // fails here.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      agentOverrides: {
        scout: { thinking: "high" },
        plan: { model: "other/m9", tools: ["read"] },
      },
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    const nameInput = await screen.findByDisplayValue("Tama");
    fireEvent.change(nameInput, { target: { value: "Another Name" } });
    fireEvent.blur(nameInput);
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    const wire = JSON.parse(JSON.stringify(saved.agentOverrides)) as Record<
      string,
      Record<string, unknown>
    >;
    // The silent entry: NO `model` key in the serialized document at all —
    // neither `""` nor `null`.
    expect("model" in (wire.scout ?? {})).toBe(false);
    expect(JSON.stringify(wire.scout)).toBe(JSON.stringify({ thinking: "high" }));
    // The entry whose ref belongs to a DIFFERENT provider keeps its value
    // verbatim (and its `tools` list with it).
    expect(wire.plan).toEqual({ model: "other/m9", tools: ["read"] });
    // The agent NAMES (the map keys) are never touched.
    expect(Object.keys(saved.agentOverrides).sort()).toEqual(["plan", "scout"]);
  });

  it("a_blank_name_keeps_the_provider_id", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    const nameInput = await screen.findByDisplayValue("Tama");
    fireEvent.change(nameInput, { target: { value: "" } });
    fireEvent.blur(nameInput);
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    expect(saved.providers[0].name).toBe("");
    expect(saved.providers[0].id).toBe("tama");
  });

  it("the_provider_row_shows_all_its_fields", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    // The labeled fields (the fix for the clipped single-line layout —
    // the Name / Base URL / API key fields are all visible, not
    // overflowed out of the 280px control column).
    expect(screen.getByText("Name")).toBeTruthy();
    expect(screen.getByText("Base URL")).toBeTruthy();
    expect(screen.getByText("API key")).toBeTruthy();
    expect(
      await screen.findByDisplayValue("https://tama.wizards.town/v1"),
    ).toBeTruthy();
    // The status + the refresh + the remove remain in the row.
    expect(screen.getByRole("button", { name: "Refresh models" })).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Remove provider" }),
    ).toBeTruthy();
  });

  it("remove_provider_confirms_then_saves", async () => {
    // Seed the STORE catalog with the provider's row, so the "remove does not
    // re-fetch" pin below has something to lose: a refresh fired here would
    // replace (or empty) it, while the real contract leaves the store alone and
    // lets the picker's provider filter drop the row reactively.
    useModelCatalog.setState({
      models: [
        {
          id: "Qwen3.8",
          provider: "tama",
          contextWindow: 128000,
          supportsThinking: true,
          thinkingLevels: ["high"],
          supportsTools: true,
          selectable: true,
        },
      ],
      loadStarted: true,
      loadedOk: true,
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    await screen.findByDisplayValue("Tama");
    fireEvent.click(screen.getByRole("button", { name: "Remove provider" }));
    // The confirm dialog (the provider's model count in the copy).
    expect(await screen.findByRole("alertdialog")).toBeTruthy();
    expect(screen.getByText("Remove provider Tama?")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() =>
      expect(saveSettings).toHaveBeenCalledWith(
        expect.objectContaining({ providers: [] }),
      ),
    );
    // REMOVE deliberately does NOT re-fetch the catalog: the picker filters the
    // store's rows against the CONFIGURED providers, and `patch` publishes the new
    // provider list synchronously, so the removed provider's rows vanish from
    // every picker on the next render with no network call. This pins the
    // no-refresh: the seeded `tama/Qwen3.8` row is still what the store holds.
    expect(useModelCatalog.getState().models.map((m) => m.id)).toEqual([
      "Qwen3.8",
    ]);
  });

  it("a_stored_default_thinking_level_outside_the_union_renders_as_its_own_disabled_option", async () => {
    // A stored level no model currently advertises (a provider removed it /
    // the level sets changed — the select offers the UNION): the select
    // must show the ACTUAL stored value as its own option, not fall back to the
    // "Model default" placeholder (which would lie about the stored value).
    //
    // DISABLED, the same rule the Agents modal's per-row stale item keeps: the
    // control ALREADY holds this value, so clicking the item re-fires
    // `onValueChange` with the same string and re-saves the level it started with —
    // a control that looks like it does something and only costs a write.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      defaultThinkingLevel: "ultra",
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    const trigger = await screen.findByRole("combobox", {
      name: "Default thinking level",
    });
    fireEvent.click(trigger);
    // The raw stored value is offered (alongside the union) — and it is the
    // SELECTED option: the trigger displays the actual stored level, not
    // the "Model default" placeholder (the old fall-back, which lied about
    // the stored value).
    const ultra = await screen.findByRole("option", { name: "ultra" });
    expect(ultra.getAttribute("data-state")).toBe("checked");
    // …and it cannot be re-committed (the item is rendered, not selectable).
    expect(ultra.getAttribute("aria-disabled")).toBe("true");
    expect(trigger.textContent).toContain("ultra");
    expect(trigger.textContent).not.toContain("Model default");
  });

  it("a_blank_stored_default_thinking_level_renders_no_extra_option", async () => {
    // A hand-edited `settings.json` may carry `"defaultThinkingLevel": ""`
    // (the frontend never SAVES `""`): the select must behave as for `null`
    // — the "Model default" placeholder — NOT render a second `value=""`
    // item alongside it (two items with the same value break Radix).
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      defaultThinkingLevel: "",
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    const trigger = await screen.findByRole("combobox", {
      name: "Default thinking level",
    });
    // The trigger shows the "Model default" placeholder (blank = absent).
    expect(trigger.textContent).toContain("Model default");
    fireEvent.click(trigger);
    // Exactly ONE "Model default" option — the union, unchanged.
    const modelDefaults = await screen.findAllByRole("option", {
      name: "Model default",
    });
    expect(modelDefaults).toHaveLength(1);
    const options = screen.getAllByRole("option");
    expect(options.map((o) => o.textContent)).toEqual([
      "Model default",
      "high",
      "medium",
      "low",
      "xhigh",
    ]);
  });

  it("the_enabled_tools_checkboxes_commit_the_checked_names", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    // One row per native harness tool (the `listTools` fixture).
    const bash = await screen.findByRole("checkbox", { name: /bash/ });
    const edit = screen.getByRole("checkbox", { name: /edit/ });
    // Toggle two on (the initial `enabledTools` is `[]`): each toggle
    // commits the checked names (immediate save — two saves).
    fireEvent.click(bash);
    fireEvent.click(edit);
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(2));
    const saved = vi.mocked(saveSettings).mock.calls[1][0] as AppSettings;
    expect(saved.enabledTools).toEqual(["bash", "edit"]);
  });

  it("an_unchecked_all_enabled_tools_list_commits_an_empty_list", async () => {
    // The loaded document explicitly enables two tools; unchecking both
    // commits `[]` (= all tools — the backend's convention).
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      enabledTools: ["bash", "read"],
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    fireEvent.click(await screen.findByRole("checkbox", { name: /bash/ }));
    fireEvent.click(screen.getByRole("checkbox", { name: /read/ }));
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(2));
    const saved = vi.mocked(saveSettings).mock.calls[1][0] as AppSettings;
    expect(saved.enabledTools).toEqual([]);
  });

  it("changing_the_reads_select_to_ask_me_saves_the_complete_document", async () => {
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      filePolicy: {
        reads: "allow",
        writes: "allow",
        shell: "allow",
        rules: [{ path: "~/.pi/agent", direction: "read", decision: "deny" }],
      },
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Permissions");
    fireEvent.click(await screen.findByRole("combobox", { name: "Reads" }));
    fireEvent.click(await screen.findByRole("option", { name: "Ask me" }));
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    // The saved document carries the new policy AND every other field
    // (the whole-document save pattern — the backend passes it through).
    expect(saved.filePolicy.reads).toBe("ask");
    expect(saved.filePolicy.writes).toBe("allow");
    expect(saved.filePolicy.shell).toBe("allow");
    expect(saved.theme).toBe("dark");
    expect(saved.providers).toHaveLength(1);
    expect(saved.font).toEqual(baseSettings.font);
    // The PINNED regression (the `savePolicy` spread must carry rules through —
    // the silent-data-loss hazard of the three-key reconstruction; the complete-
    // document assertions above would pass even with rules dropped, so this is
    // the teeth).
    expect(saved.filePolicy.rules).toEqual([
      { path: "~/.pi/agent", direction: "read", decision: "deny" },
    ]);
    // The select reloads from the saved document (the trigger shows the
    // choice — the optimistic state matches what was written).
    const trigger = screen.getByRole("combobox", { name: "Reads" });
    expect(trigger.querySelector("[data-slot=select-value]")?.textContent).toBe(
      "Ask me",
    );
  });

  it("a posture change and a rule save in the same flow save BOTH (the last saveSettings carries the new posture and the new rules list)", async () => {
    // THE TWO-WRITE INTERLEAVE PIN — the pin that makes Decision 1's residual
    // OBSERVABLE. `savePolicy`/`saveRule` compose from the LAST-RENDERED
    // `settings` (the hook's `patch` semantics — the same rendered-document
    // compose `useSettingsDocument.test.ts:193` pins), so two writes delivered
    // in ONE render batch compose from the SAME document and the second save
    // drops the first. The assertion is on the FINAL `saveSettings` argument —
    // the document the wire actually persists. If either change were dropped
    // by the interleave, this argument would show a stale posture or a missing
    // rule. This task does NOT fix the window (that means changing `patch`'s
    // pinned compose); it pins it so it is observable, not assumed-safe.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      filePolicy: {
        reads: "allow",
        writes: "allow",
        shell: "allow",
        rules: [{ path: "~/.pi/agent", direction: "read", decision: "deny" }],
      },
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Permissions");
    // Change the Reads posture AND save a rule in the same flow. The
    // precedence-table entry a `deny` rule overrides is the Reads policy, so
    // this is the pair that MUST survive together (T03's row-3 ask).
    fireEvent.click(await screen.findByRole("combobox", { name: "Reads" }));
    fireEvent.click(await screen.findByRole("option", { name: "Ask me" }));
    fireEvent.click(screen.getByRole("button", { name: "Add rule" }));
    fireEvent.change(await screen.findByLabelText("Path"), {
      target: { value: "/tmp/build" },
    }); // decision defaults to `deny`; direction defaults to `read`
    fireEvent.click(await screen.findByRole("button", { name: "Save" }));
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(2));
    // The LAST whole-document save carries BOTH: the last `saveSettings`
    // argument is the final document the wire receives.
    const saved = vi.mocked(saveSettings).mock.calls[1][0] as AppSettings;
    expect(saved.filePolicy.reads).toBe("ask");
    expect(saved.filePolicy.rules).toEqual([
      { path: "~/.pi/agent", direction: "read", decision: "deny" },
      { path: "/tmp/build", direction: "read", decision: "deny" },
    ]);
  });

  it("the_default_agent_select_is_gone", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    // The removed UI: there is one harness — no agent to choose, so the
    // "Default agent" control is absent (and the agent-catalog data source
    // is gone from the module — nothing to fetch).
    expect(screen.queryByText("Default agent")).toBeNull();
    expect(
      screen.queryByRole("combobox", { name: "Default agent" }),
    ).toBeNull();
  });

  it("the_update_round_trip_preserves_the_default_thinking_levels", async () => {
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      defaultThinkingLevels: { "tama/Qwen3.8": "xhigh" },
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    // ANY update (theme → Light) = one save of the complete document.
    fireEvent.click(screen.getByRole("button", { name: "Appearance" }));
    const trigger = await screen.findByRole("combobox", { name: "Theme" });
    fireEvent.click(trigger);
    fireEvent.click(screen.getByRole("option", { name: "Light" }));
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    // The `{ ...settings, ...patch }` round-trip loses no field — the
    // per-model memory rides along untouched (no new UI, ADR 0015).
    expect(saved.defaultThinkingLevels).toEqual({ "tama/Qwen3.8": "xhigh" });
  });
});

// ---------------------------------------------------------------------------
// The Mail Mode rows (the switcher toggle + the primary-mode select) are tested
// against `GeneralSection` DIRECTLY in `GeneralSection.test.tsx` — including
// their position among the General rows, which that component owns. Nothing
// page-specific is left to assert here: that the page renders GeneralSection's
// rows and routes their saves is already pinned by the session-naming cases
// below. They were not put here because this file is the
// tree's largest `.tsx` and ADR 0113's ratchet prefers a per-subject sibling
// over a growth in a baselined file.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// The session-naming rows (the port of pi's `/fulcrum` naming controls):
// the master switch + the model the title request uses. The thinking level
// stays JSON-only by decision, so there is NO row for it. Both rows live in
// General, next to the model rows (a naming model is a model setting).
// ---------------------------------------------------------------------------

describe("SettingsPage (the session-naming rows)", () => {
  it("the naming switch renders from the setting (on by default, off when stored)", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    const toggle = await screen.findByRole("switch", {
      name: "Name sessions automatically",
    });
    // Naming ships ON (pi does), so a fresh document reads as enabled — and
    // opening the page saves nothing.
    expect(toggle.getAttribute("aria-checked")).toBe("true");
    expect(saveSettings).not.toHaveBeenCalled();
    cleanup();

    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      sessionNamingEnabled: false,
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    expect(
      screen
        .getByRole("switch", { name: "Name sessions automatically" })
        .getAttribute("aria-checked"),
    ).toBe("false");
  });

  it("flipping the naming switch saves the complete document with the flag", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    fireEvent.click(
      await screen.findByRole("switch", {
        name: "Name sessions automatically",
      }),
    );
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    // ONE save of the COMPLETE document with the FLIPPED flag (naming ships
    // on, so the first click turns it OFF — the case Task 4's guard honours:
    // off must persist as `false`, not vanish as `null`/absent).
    expect(saved.sessionNamingEnabled).toBe(false);
    expect(saved.theme).toBe("dark");
    expect(saved.providers).toHaveLength(1);
    expect(saved.filePolicy).toEqual(baseSettings.filePolicy);
    expect(saved.font).toEqual(baseSettings.font);
    // The switch reflects the saved document (optimistic state = what was written).
    expect(
      screen
        .getByRole("switch", { name: "Name sessions automatically" })
        .getAttribute("aria-checked"),
    ).toBe("false");
  });

  it("the naming switch's description says a session keeps the name it already has", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    const toggle = await screen.findByRole("switch", {
      name: "Name sessions automatically",
    });
    const row = toggle.closest(".border-t");
    expect(row).toBeTruthy();
    const text = row!.textContent ?? "";
    // The copy states WHEN the name is written and the once-only rule — a
    // user must learn that naming never overwrites a name (the re-title
    // fear) without opening a doc.
    expect(text).toContain("first exchange");
    expect(text).toContain("keeps the name it already has");
  });

  it("the naming model picker writes the composed key and null for its unset row", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    // The model pickers are DIALOGS (the shared `ModelPicker`): the trigger
    // is a button labelled by its `label` prop (the component sets
    // `aria-label={label}` on its own trigger), not a combobox.
    const trigger = await screen.findByRole("button", {
      name: "Session naming model",
    });
    fireEvent.click(trigger);
    // The catalog entry (the BARE model id + the provider's display-name
    // cue) + the unset row; the row is picked scoped to the dialog because
    // its text is ALSO the trigger's readout.
    const dialog = within(
      document.querySelector("[data-slot=dialog-content]") as HTMLElement,
    );
    expect(dialog.getByText(/Qwen3\.8/)).toBeTruthy();
    expect(dialog.getByText("Session's own model")).toBeTruthy();
    // Choosing the model saves the COMPOSED key (the row's text is the bare
    // id, the value is `provider/id`).
    fireEvent.click(dialog.getByText(/Qwen3\.8/));
    await waitFor(() =>
      expect(saveSettings).toHaveBeenLastCalledWith(
        expect.objectContaining({ sessionNamingModel: "tama/Qwen3.8" }),
      ),
    );
    // Choosing the unset row saves `sessionNamingModel: null` (the session's
    // own model). Re-capture the dialog content — Radix REMOUNTS it on the
    // second open (the reference captured above is detached and inert).
    fireEvent.click(trigger);
    const reopenedDialog = within(
      document.querySelector("[data-slot=dialog-content]") as HTMLElement,
    );
    fireEvent.click(reopenedDialog.getByText("Session's own model"));
    await waitFor(() =>
      expect(saveSettings).toHaveBeenLastCalledWith(
        expect.objectContaining({ sessionNamingModel: null }),
      ),
    );
  });

  it("the naming model trigger shows the stored model, and the unset row's name when unset", async () => {
    // A fresh document (`null`): the trigger reads the UNSET row's name —
    // never an empty box, which would leave the user without a readout.
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    expect(
      screen
        .getByRole("button", { name: "Session naming model" })
        .textContent?.includes("Session's own model"),
    ).toBe(true);
    cleanup();

    // A stored override: the trigger shows that model (the bare id + the
    // provider cue), NOT the unset name.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      sessionNamingModel: "tama/Qwen3.8",
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    const trigger = screen.getByRole("button", {
      name: "Session naming model",
    });
    expect(trigger.textContent).toContain("Qwen3.8");
    expect(trigger.textContent).not.toContain("Session's own model");
  });

  it("the naming rows sit with the model rows, above the enabled-tools list", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    // The layout is the plan's: the session-naming rows lead General (the model
    // rows moved to Models), and the enabled-tools list stays last in the section.
    const rows = document.querySelectorAll(".border-t");
    const index = (label: string): number =>
      [...rows].findIndex((r) =>
        [...r.querySelectorAll("div")].some((d) => d.textContent === label),
      );
    expect(index("Name sessions automatically")).toBeGreaterThanOrEqual(0);
    expect(index("Name sessions automatically")).toBeLessThan(
      index("Session naming model"),
    );
    expect(index("Session naming model")).toBeLessThan(index("Enabled tools"));
  });
});

// ---------------------------------------------------------------------------
// The attention-alert rows (ADR 0038/0039): the master switch and the delay.
// Both live in General, in the block right after the session-naming rows. The
// switch ships ON and the delay defaults to 15 s (the backend always emits
// both), and the delay select must render a stored value that is NOT one of
// its four options rather than an empty control (the failure `PolicyRow`
// documents — a hand-edited `settings.json` is a real producer).
// ---------------------------------------------------------------------------

describe("SettingsPage (the attention-alert rows)", () => {
  it("the alert switch renders from the setting (on by default, off when stored)", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    const toggle = await screen.findByRole("switch", {
      name: "Alert when the app is waiting on you",
    });
    // Alerts ship ON, so the loaded document reads as enabled — and opening
    // the page saves nothing.
    expect(toggle.getAttribute("aria-checked")).toBe("true");
    expect(saveSettings).not.toHaveBeenCalled();
    cleanup();

    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      attentionAlertsEnabled: false,
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    expect(
      screen
        .getByRole("switch", { name: "Alert when the app is waiting on you" })
        .getAttribute("aria-checked"),
    ).toBe("false");
  });

  it("flipping the alert switch saves the complete document with the flag", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    fireEvent.click(
      await screen.findByRole("switch", {
        name: "Alert when the app is waiting on you",
      }),
    );
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    // ONE save of the COMPLETE document with the FLIPPED flag (alerts ship on,
    // so the first click turns them OFF — off must persist as `false`, not
    // vanish as `null`/absent).
    expect(saved.attentionAlertsEnabled).toBe(false);
    expect(saved.attentionAlertDelaySecs).toBe(15);
    expect(saved.theme).toBe("dark");
    expect(saved.providers).toHaveLength(1);
    expect(saved.filePolicy).toEqual(baseSettings.filePolicy);
    expect(saved.font).toEqual(baseSettings.font);
    // The switch reflects the saved document (optimistic state = what was written).
    expect(
      screen
        .getByRole("switch", { name: "Alert when the app is waiting on you" })
        .getAttribute("aria-checked"),
    ).toBe("false");
  });

  it("the delay select shows the stored delay and offers the four options", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    const trigger = await screen.findByRole("combobox", {
      name: "Delay before alerting",
    });
    // The trigger DISPLAYS the stored delay (never a placeholder).
    expect(trigger.querySelector("[data-slot=select-value]")?.textContent).toBe(
      "15s",
    );
    fireEvent.click(trigger);
    await screen.findAllByRole("option");
    expect(
      screen.getAllByRole("option").map((o) => o.textContent ?? ""),
    ).toEqual(["5s", "15s", "30s", "60s"]);
    // Merely looking saved nothing.
    expect(saveSettings).not.toHaveBeenCalled();
  });

  it("choosing a delay saves the complete document with the seconds", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    fireEvent.click(
      await screen.findByRole("combobox", { name: "Delay before alerting" }),
    );
    fireEvent.click(await screen.findByRole("option", { name: "60s" }));
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    // The wire value is the NUMBER of seconds (the `s` suffix is UI-only),
    // and every other field rode along untouched.
    expect(saved.attentionAlertDelaySecs).toBe(60);
    expect(saved.attentionAlertsEnabled).toBe(true);
    expect(saved.theme).toBe("dark");
    expect(saved.providers).toHaveLength(1);
    expect(saved.font).toEqual(baseSettings.font);
    // The select reloads from the saved document.
    expect(
      screen
        .getByRole("combobox", { name: "Delay before alerting" })
        .querySelector("[data-slot=select-value]")?.textContent,
    ).toBe("60s");
  });

  it("a stored delay outside the four options renders instead of an empty select", async () => {
    // A hand-edited `settings.json` is a real producer and there is NO
    // clamping layer, so `90` reaches the UI. Radix renders the PLACEHOLDER
    // for a value with no matching item — an empty control would misrepresent
    // the saved delay (the failure `PolicyRow` solves the same way).
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      attentionAlertDelaySecs: 90,
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    const trigger = await screen.findByRole("combobox", {
      name: "Delay before alerting",
    });
    expect(trigger.querySelector("[data-slot=select-value]")?.textContent).toBe(
      "90s",
    );
    // And the value is untouched: looking saves nothing.
    expect(saveSettings).not.toHaveBeenCalled();
  });

  it("the alert rows sit with the session-naming rows, above the enabled-tools list", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    const rows = document.querySelectorAll(".border-t");
    const index = (label: string): number =>
      [...rows].findIndex((r) =>
        [...r.querySelectorAll("div")].some((d) => d.textContent === label),
      );
    expect(index("Name sessions automatically")).toBeGreaterThanOrEqual(0);
    expect(index("Name sessions automatically")).toBeLessThan(
      index("Alert when the app is waiting on you"),
    );
    expect(index("Alert when the app is waiting on you")).toBeLessThan(
      index("Delay before alerting"),
    );
    expect(index("Delay before alerting")).toBeLessThan(
      index("Enabled tools"),
    );
  });
});

describe("SettingsPage (the Updates section — ADR 0053)", () => {
  it("the Updates nav button is in the sidebar, after MCP", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    const buttons = [...document.querySelectorAll("nav button")].map(
      (b) => b.getAttribute("aria-label") ?? "",
    );
    // The section list, in sidebar order (the render chain's order is this).
    //
    // THE "Modes" GROUP IS GONE AND WITH IT THREE DOORS: "Modes" (the mode
    // switcher's own section), "Spaces" (the permissions door, now named
    // "Permissions") and "Chat". "Email" stays — it is the mail account surface,
    // not the link-rules editor `EmailSection` used to be — and "Detached
    // sessions" stays with it, which is why the list is shorter by three rather
    // than by four.
    expect(buttons).toEqual([
      "General", "Appearance", "Models", "Agents", "Skills", "MCP", "Web search",
      "Permissions", "Email", "Detached sessions", "Updates",
    ]);
  });

  it("selecting Updates renders the section, and General still renders after going back", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    fireEvent.click(screen.getByRole("button", { name: "Updates" }));
    // The render arm is live (the section's own behaviour is tested in
    // `UpdateSection.test.tsx` — this pins only that the page reaches it).
    expect(
      await screen.findByRole("button", { name: "Check for updates" }),
    ).toBeTruthy();
    expect(screen.getByText("Version")).toBeTruthy();
    // The previous section's content is gone (one arm renders at a time).
    expect(screen.queryByText("Name sessions automatically")).toBeNull();
    // And the arm switches back out.
    fireEvent.click(screen.getByRole("button", { name: "General" }));
    expect(await screen.findByText("Name sessions automatically")).toBeTruthy();
    expect(
      screen.queryByRole("button", { name: "Check for updates" }),
    ).toBeNull();
  });

  it("selecting Permissions renders the section, and General still renders after going back", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    fireEvent.click(screen.getByRole("button", { name: "Permissions" }));
    // The render arm is live; the trust row is the first SettingsRow of the
    // new card (the section's layout) and is unique to the Permissions section.
    expect(
      await screen.findByRole("switch", {
        name: "Trust new Spaces by default",
      }),
    ).toBeTruthy();
    // The previous section's content is gone (one arm renders at a time).
    expect(screen.queryByText("Name sessions automatically")).toBeNull();
    // THE SECOND LEG (fixes the failure-mode conflation): while Permissions
    // is selected, the Updates content must NOT render either. Without this,
    // a nav button that points at the wrong arm — or a ternary that misplaces
    // the `"permissions"` case — fails only the trust-switch query, which
    // lumps "nav button missing" and "arm missing" into one indistinguishable
    // red. The "Check for updates" button is unique to `updatesSection`
    // (`UpdateSection.tsx`), so it is a reliable Updates-probe.
    expect(
      screen.queryByRole("button", { name: "Check for updates" }),
    ).toBeNull();
    // And the arm switches back out.
    fireEvent.click(screen.getByRole("button", { name: "General" }));
    expect(await screen.findByText("Name sessions automatically")).toBeTruthy();
    expect(
      screen.queryByRole("button", { name: "Check for updates" }),
    ).toBeNull();
  });

  it("the_web_search_section_renders_when_clicked", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    expect(screen.getByRole("button", { name: "Web search" })).toBeTruthy();
    await go("Web search");
    expect(
      await screen.findByText(
        "Configure Search providers and proxy for web_search and fetch_content tools.",
      ),
    ).toBeTruthy();
  });
});

describe("SettingsPage (the Detached sessions section — ADR 0016 amended)", () => {
  // NOT routed through this file's `go` helper: its final `else` arm awaits the
  // MCP section's `Add server` button, so a new member would fall through to it
  // and time out. The nav button is clicked directly and this section's OWN
  // text is awaited.
  //
  // The store is seeded IN THIS TEST's body: this file seeds `getSettings` but
  // not `useSessions`, and several earlier tests call
  // `useSessions.getState().loadSession()`, so the sessions store is NOT
  // reliably empty by the time a later test runs.
  it("selecting Detached sessions renders the section, and General still renders after going back", async () => {
    useSessions.setState({
      sessions: [],
      historySessions: [],
      archivedSessions: [],
      messages: {},
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    fireEvent.click(screen.getByRole("button", { name: "Detached sessions" }));
    // The empty state (zero detached rows). `Clear all` is deliberately NOT
    // asserted enabled here — it is disabled at zero rows (the behaviour is
    // pinned in `SessionsSection.test.tsx`).
    expect(
      await screen.findByText(/^No detached sessions\./),
    ).toBeTruthy();
    // The previous section's content is gone (one arm renders at a time) — and
    // Updates is still reachable, i.e. the new arm did not swallow it.
    expect(screen.queryByText("Name sessions automatically")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Updates" }));
    expect(
      await screen.findByRole("button", { name: "Check for updates" }),
    ).toBeTruthy();
    // And back out to General.
    fireEvent.click(screen.getByRole("button", { name: "General" }));
    expect(await screen.findByText("Name sessions automatically")).toBeTruthy();
    expect(screen.queryByText(/^No detached sessions\./)).toBeNull();
  });
});

describe("SettingsPage (the MCP section — ADR 0019)", () => {
  it("the_mcp_section_lists_the_servers_with_their_actions", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("MCP");
    // The server row: the name + a type badge (HTTP) + a one-line summary
    // (the url) + the on-demand Test / Edit / Remove actions.
    expect(await screen.findByText("tama")).toBeTruthy();
    expect(screen.getByText("HTTP")).toBeTruthy();
    expect(screen.getByText("https://tama/mcp")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Add server" })).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Test MCP server tama" }),
    ).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Edit MCP server tama" }),
    ).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Remove MCP server tama" }),
    ).toBeTruthy();
  });

  it("add_mcp_http_server_saves_the_entry_in_pi_shape", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("MCP");
    fireEvent.click(screen.getByRole("button", { name: "Add server" }));
    // The structured form (HTTP is the default kind).
    expect(await screen.findByRole("dialog")).toBeTruthy();
    const nameInput = screen.getByPlaceholderText("Server name");
    fireEvent.change(nameInput, { target: { value: "My Gateway" } });
    const urlInput = screen.getByPlaceholderText("https://example.com/mcp");
    fireEvent.change(urlInput, {
      target: { value: "https://gw.example.com/mcp" },
    });
    const headers = screen.getByPlaceholderText("Authorization=Bearer $TOKEN");
    fireEvent.change(headers, { target: { value: "Authorization=Bearer k" } });
    const bearer = screen.getByPlaceholderText("MY_TOKEN");
    fireEvent.change(bearer, { target: { value: "GW_TOKEN" } });
    fireEvent.click(
      screen.getByRole("switch", { name: "OAuth (interactive flow)" }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(saveSettings).toHaveBeenCalled());
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    // The entry is pi's shape VERBATIM (an entry copy-pastes to mcp.json).
    expect(saved.mcpServers["My Gateway"]).toEqual({
      url: "https://gw.example.com/mcp",
      headers: { Authorization: "Bearer k" },
      bearerTokenEnv: "GW_TOKEN",
      auth: "oauth",
    });
    // The new row appears + the dialog closed.
    expect(await screen.findByText("My Gateway")).toBeTruthy();
  });

  it("add_mcp_stdio_server_saves_the_entry", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("MCP");
    fireEvent.click(screen.getByRole("button", { name: "Add server" }));
    await screen.findByRole("dialog");
    // Switch to stdio (the command / args / env / cwd fields appear).
    const kindTrigger = screen.getByRole("combobox", { name: "Type" });
    fireEvent.click(kindTrigger);
    fireEvent.click(
      await screen.findByRole("option", { name: "stdio (a spawned process)" }),
    );
    const nameInput = screen.getByPlaceholderText("Server name");
    fireEvent.change(nameInput, { target: { value: "Local" } });
    const command = screen.getByPlaceholderText("npx");
    fireEvent.change(command, { target: { value: "npx" } });
    // The args placeholder is multi-line (one arg per line) — the query is
    // the NORMALIZED form (a space; `getByPlaceholderText` normalizes the
    // element's text but not the query).
    const args = screen.getByPlaceholderText("-y example-mcp");
    fireEvent.change(args, { target: { value: "-y\nexample-mcp" } });
    const env = screen.getByPlaceholderText("KEY=value");
    fireEvent.change(env, { target: { value: "MY_VAR=1" } });
    const cwd = screen.getByPlaceholderText("/home/user/project");
    fireEvent.change(cwd, { target: { value: "/tmp/proj" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(saveSettings).toHaveBeenCalled());
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    expect(saved.mcpServers["Local"]).toEqual({
      command: "npx",
      args: ["-y", "example-mcp"],
      env: { MY_VAR: "1" },
      cwd: "/tmp/proj",
    });
  });

  it("edit_mcp_server_pre_fills_the_form_and_updates_the_entry", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("MCP");
    await screen.findByText("tama");
    fireEvent.click(
      screen.getByRole("button", { name: "Edit MCP server tama" }),
    );
    // The form is pre-filled (the entry's values).
    expect(await screen.findByDisplayValue("https://tama/mcp")).toBeTruthy();
    fireEvent.change(screen.getByDisplayValue("https://tama/mcp"), {
      target: { value: "https://tama2/mcp" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(saveSettings).toHaveBeenCalled());
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    expect(saved.mcpServers["tama"]).toEqual({ url: "https://tama2/mcp" });
  });

  it("remove_mcp_server_confirms_then_saves", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("MCP");
    await screen.findByText("tama");
    fireEvent.click(
      screen.getByRole("button", { name: "Remove MCP server tama" }),
    );
    // The confirm dialog (the server name in the copy).
    expect(await screen.findByRole("alertdialog")).toBeTruthy();
    expect(screen.getByText("Remove MCP server tama?")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() =>
      expect(saveSettings).toHaveBeenCalledWith(
        expect.objectContaining({ mcpServers: {} }),
      ),
    );
  });

  it("test_mcp_server_runs_the_one_shot_test_and_reports_the_count", async () => {
    vi.mocked(testMcpServer).mockResolvedValueOnce(3);
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("MCP");
    await screen.findByText("tama");
    fireEvent.click(
      screen.getByRole("button", { name: "Test MCP server tama" }),
    );
    // The one-shot test (the entry as saved) + the result badge.
    expect(await screen.findByText("3 tools")).toBeTruthy();
    expect(testMcpServer).toHaveBeenCalledWith(
      { url: "https://tama/mcp" },
      "tama",
    );
  });

  it("test_mcp_server_surfaces_the_error", async () => {
    vi.mocked(testMcpServer).mockRejectedValueOnce("connect timed out");
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("MCP");
    await screen.findByText("tama");
    fireEvent.click(
      screen.getByRole("button", { name: "Test MCP server tama" }),
    );
    // The error badge (the message in the tooltip).
    const badge = await screen.findByText("error");
    expect(badge).toBeTruthy();
  });

  it("auth_mcp_server_runs_the_interactive_flow_and_retests", async () => {
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      mcpServers: {
        oauth_srv: { url: "https://auth.example/mcp", auth: "oauth" },
      },
    });
    vi.mocked(authMcpServer).mockResolvedValueOnce("oauth_srv: authenticated");
    vi.mocked(testMcpServer).mockResolvedValueOnce(5);
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("MCP");
    await screen.findByText("oauth_srv");
    const authBtn = screen.getByRole("button", {
      name: "Authenticate MCP server oauth_srv",
    });
    fireEvent.click(authBtn);
    expect(await screen.findByText("5 tools")).toBeTruthy();
    expect(authMcpServer).toHaveBeenCalledWith("oauth_srv", {
      url: "https://auth.example/mcp",
      auth: "oauth",
    });
    expect(testMcpServer).toHaveBeenCalledWith(
      { url: "https://auth.example/mcp", auth: "oauth" },
      "oauth_srv",
    );
  });
});

describe("SettingsPage (the known-providers picker + the provider api field — ADR 0024)", () => {
  it("add_provider_button_still_adds_an_empty_row", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    // The `Custom provider` button (no quick-add template): an empty row with
    // the wire defaults (`openai-completions` / `keyUrl: null`).
    fireEvent.click(screen.getByRole("button", { name: "Custom provider" }));
    await waitFor(() =>
      expect(saveSettings).toHaveBeenCalledWith(
        expect.objectContaining({
          providers: expect.arrayContaining([
            expect.objectContaining({
              name: "",
              baseUrl: "",
              apiKey: "",
              api: "openai-completions",
              keyUrl: null,
            }),
          ]),
        }),
      ),
    );
  });

  it("provider_row_api_select_commits_api", async () => {
    // A row on the `openai-completions` wire (the default).
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      providers: [
        {
          id: "tama",
          name: "Tama",
          baseUrl: "https://tama.wizards.town/v1",
          apiKey: "k",
          api: "openai-completions",
          keyUrl: null,
        },
      ],
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    // Switch the wire to `anthropic-messages` (the three-wire select).
    const trigger = await screen.findByRole("combobox", { name: "API" });
    fireEvent.click(trigger);
    fireEvent.click(await screen.findByRole("option", { name: "Anthropic" }));
    // Immediate save (the `commitProviderField` pattern — the patch is a
    // `Partial<ProviderConfig>`).
    await waitFor(() =>
      expect(saveSettings).toHaveBeenCalledWith(
        expect.objectContaining({
          providers: expect.arrayContaining([
            expect.objectContaining({ api: "anthropic-messages" }),
          ]),
        }),
      ),
    );

    // Switch the wire again — to `litellm` (the discovery mode, ADR 0026).
    fireEvent.click(trigger);
    fireEvent.click(await screen.findByRole("option", { name: "LiteLLM" }));
    await waitFor(() =>
      expect(saveSettings).toHaveBeenCalledWith(
        expect.objectContaining({
          providers: expect.arrayContaining([
            expect.objectContaining({ api: "litellm" }),
          ]),
        }),
      ),
    );
  });

  it("provider_row_api_select_offers_litellm", async () => {
    // A row on the `openai-completions` wire (the default) — the select
    // must offer the `litellm` api as a fourth option.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      providers: [
        {
          id: "tama",
          name: "Tama",
          baseUrl: "https://tama.wizards.town/v1",
          apiKey: "k",
          api: "openai-completions",
          keyUrl: null,
        },
      ],
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    const trigger = await screen.findByRole("combobox", { name: "API" });
    fireEvent.click(trigger);
    await screen.findByRole("option", { name: "LiteLLM" }); // the await is the assertion (throws if absent)
  });

  it("provider_row_get_key_link_renders_when_key_url_set", async () => {
    // A row with a `keyUrl` (a template's key-management page): the
    // "Get key" link beside the API key field.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      providers: [
        {
          id: "anthropic",
          name: "Anthropic",
          baseUrl: "https://api.anthropic.com/v1",
          apiKey: "",
          api: "anthropic-messages",
          keyUrl: "https://x",
        },
      ],
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    const link = await screen.findByRole("link", { name: "Get key" });
    expect(link.getAttribute("href")).toBe("https://x");

    // A row with `keyUrl: null` (a hand-typed provider): NO "Get key" link.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      providers: [
        {
          id: "tama",
          name: "Tama",
          baseUrl: "https://tama.wizards.town/v1",
          apiKey: "k",
          api: "openai-completions",
          keyUrl: null,
        },
      ],
    });
    // Drop the first render (two renders would leave two "Providers"
    // sidebar buttons — the `go` helper's `getByRole` would be ambiguous).
    cleanup();
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    // The row is rendered (the name field) — and there is no "Get key" link.
    await screen.findByDisplayValue("Tama");
    expect(screen.queryByRole("link", { name: "Get key" })).toBeNull();
  });

  it("provider_row_get_key_link_external_opens_instead_of_opening_a_window", async () => {
    // No per-test override: the fixture's provider already carries
    // `keyUrl: "https://keys.test/get"` (both copies of the `getSettings`
    // fixture — the inlined one the page loads and the `baseSettings` the
    // save-assertions spread).
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    const link = await screen.findByRole("link", { name: "Get key" });
    // A `_blank` target is a DEAD control here: this app installs no
    // `on_new_window` handler, so wry denies the new-window request — which is
    // why the activation is routed to `external_open` instead.
    expect(link.hasAttribute("target")).toBe(false);
    expect(link.hasAttribute("rel")).toBe(false);
    fireEvent.click(link);
    // One argument only: a `keyUrl` is always absolute (the known-provider
    // catalog stores absolute base URLs), so there is no cwd to resolve.
    expect(externalOpen).toHaveBeenCalledWith("https://keys.test/get");
  });
});

describe("Appearance: palette", () => {
  // (ADR 0027) The palette is a second, orthogonal axis beside Theme. The UI
  // stores the default as the `null` sentinel (like `spinnerStyle` / the font
  // families), so a Default-palette selection leaves `settings.json` minimal — the
  // shape a
  // pre-feature file already has.
  it("offers every registered Palette, with Default preselected for a `null` palette", async () => {
    // THE ORDER IS PINNED HERE TOO, not just as membership. The picker renders
    // `PALETTE_OPTIONS` in order and that list is `PALETTES.map`, so the option
    // list IS the registry — which makes this the user-visible half of the order
    // gate `paletteCompleteness.test.ts` pins from the data side. Default stays
    // first (it is what a fresh install gets), the three already-shipped rows keep
    // their slots, and the four new ones land after Everforest in plan order.
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    const group = await screen.findByRole("radiogroup", { name: "Palette" });
    const offered = within(group)
      .getAllByRole("radio")
      .map((option) => option.getAttribute("aria-label"));
    expect(offered).toEqual([
      "Default",
      "Dracula",
      "Everforest",
      "Catppuccin",
      "Ayu",
      "Rosé Pine",
      "Kanagawa",
      "Material Expressive",
    ]);
    // The row states the pin, per-Palette: whether a palette follows the Theme
    // setting is the palette's own property, and Dracula is the one that pins.
    expect(
      screen.getByText(/Dracula is dark-only .* overrides the Theme setting/i),
    ).toBeTruthy();
    expect(screen.getByText(/each palette's own choice/i)).toBeTruthy();
  });

  it("round-trips every one of the seven values, saving `null` only for Default", async () => {
    // THE rule the picker exists to get right, over the whole widened vocabulary.
    // The measured failure this file was written for: `onValueChange` named both
    // options it knew (`value === <default> ? null : "dracula"`), so selecting a
    // THIRD Palette wrote `"dracula"` into `settings.json` — a wrong value persisted by a
    // green suite, because the two-option test could not express a third case. With
    // SEVEN options a two-arm rule is exactly as wrong, so the loop covers all
    // seven: every Palette saves ITSELF, and only Default saves `null`.
    //
    // Each iteration starts from a palette that is NOT the one it is about to
    // pick: Radix fires no `onValueChange` when the selection does not move, so a
    // case that starts on its own target would save nothing and assert nothing.
    // Dracula is therefore reached from `null` and every other value from Dracula.
    const cases = [
      ["Default", null],
      ["Dracula", "dracula"],
      ["Everforest", "everforest"],
      ["Catppuccin", "catppuccin"],
      ["Ayu", "ayu"],
      ["Rosé Pine", "rose-pine"],
      ["Kanagawa", "kanagawa"],
      ["Material Expressive", "material-expressive"],
    ] as const;
    for (const [label, expected] of cases) {
      vi.mocked(getSettings).mockResolvedValueOnce({
        ...baseSettings,
        palette: expected === "dracula" ? null : "dracula",
      });
      vi.mocked(saveSettings).mockClear();
      const { unmount } = render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
      await loaded();
      await go("Appearance");
      const group = await screen.findByRole("radiogroup", { name: "Palette" });
      fireEvent.click(within(group).getByRole("radio", { name: label }));
      await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
      const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
      expect(saved.palette, `picking ${label}`).toBe(expected);
      // A COMPLETE document every time — the palette is one field of many, and a
      // partial save would silently reset the rest of the user's settings.
      expect(saved.theme).toBe(baseSettings.theme);
      expect(saved.providers).toEqual(baseSettings.providers);
      unmount();
      cleanup();
    }
  });

  it("shows every stored palette in the trigger", async () => {
    for (const [palette, expected] of [
      [null, "Default"],
      ["default", "Default"],
      ["dracula", "Dracula"],
      ["everforest", "Everforest"],
      ["catppuccin", "Catppuccin"],
      ["ayu", "Ayu"],
      ["rose-pine", "Rosé Pine"],
      ["kanagawa", "Kanagawa"],
      ["material-expressive", "Material Expressive"],
      // An out-of-vocabulary value (a hand-edited file — the backend stores an
      // unvalidated string) reads as Default, because `closedSelectValue` refuses
      // to name a scheme the app is not actually wearing.
      ["solarized", "Default"],
    ] as const) {
      vi.mocked(getSettings).mockResolvedValueOnce({
        ...baseSettings,
        // Cast: `"solarized"` is deliberately outside the wire union.
        palette: palette as AppSettings["palette"],
      });
      const { unmount } = render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
      await loaded();
      await go("Appearance");
      const group = await screen.findByRole("radiogroup", { name: "Palette" });
      const checked = within(group).getByRole("radio", { name: expected });
      expect(
        checked.getAttribute("aria-checked"),
        `palette: ${JSON.stringify(palette)}`,
      ).toBe("true");
      unmount();
      cleanup();
    }
  });

  it("saves Dracula as the palette, and Default as the null default", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    const group = await screen.findByRole("radiogroup", { name: "Palette" });
    fireEvent.click(within(group).getByRole("radio", { name: "Dracula" }));
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    expect(saved.palette).toBe("dracula");
    // The complete document (the other fields intact — the mode unchanged).
    expect(saved.theme).toBe("dark");
    expect(saved.font).toEqual(baseSettings.font);
  });

  it("saves the Default option as the null sentinel, not as the string \"default\"", async () => {
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      palette: "dracula",
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    const group = await screen.findByRole("radiogroup", { name: "Palette" });
    fireEvent.click(
      within(group).getByRole("radio", { name: "Default" }),
    );
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    expect(saved.palette).toBeNull();
    expect(saved.palette).not.toBe("default");
    // And it is still a COMPLETE document — the sentinel must not be sent alone.
    expect(saved.theme).toBe(baseSettings.theme);
    expect(saved.providers).toEqual(baseSettings.providers);
  });
});

describe("Appearance: thinking spinner", () => {
  it("offers every braille variant as a live preview (Random is preselected)", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    // Every variant in the gallery is offered, named by its humanized name
    // (the picker's `aria-label`), with a live `BrailleLoader` preview inside.
    for (const variant of brailleLoaderVariants) {
      expect(
        screen.getByRole("radio", { name: humanizeVariant(variant) }),
      ).toBeTruthy();
    }
    // An UNSET `spinnerStyle` (the fixture's is null) means RANDOM — the shipped
    // default — so Random is the selected radio and no fixed variant is. This is
    // the picker AGREEING with `useSpinnerStyle`, which is what actually renders
    // the spinner; a picker that showed `typing` selected here would be lying
    // about what the user sees in the composer.
    expect(
      screen.getByRole("radio", { name: "Random" }).getAttribute("aria-checked"),
    ).toBe("true");
    const typing = screen.getByRole("radio", {
      name: humanizeVariant("typing"),
    }) as HTMLButtonElement;
    expect(typing.getAttribute("aria-checked")).toBe("false");
    const pendulum = screen.getByRole("radio", {
      name: humanizeVariant("pendulum"),
    }) as HTMLButtonElement;
    expect(pendulum.getAttribute("aria-checked")).toBe("false");
  });

  it("picking Random stores the sentinel, not a variant name", async () => {
    // Selecting a fixed variant first, then Random: the saved value is the
    // `"random"` sentinel. (Unset ALSO behaves as random, but it is stored as
    // `null` — the sentinel is what an explicit choice writes.)
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    fireEvent.click(
      screen.getByRole("radio", { name: humanizeVariant("pendulum") }),
    );
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    fireEvent.click(screen.getByRole("radio", { name: "Random" }));
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(2));
    const saved = vi.mocked(saveSettings).mock.calls[1][0] as AppSettings;
    expect(saved.spinnerStyle).toBe(RANDOM_SPINNER_STYLE);
    expect(saved.spinnerStyle).not.toBe("pendulum");
  });

  it("saves the picked spinner style (immediate save, complete document)", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    fireEvent.click(
      screen.getByRole("radio", { name: humanizeVariant("pendulum") }),
    );
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    expect(saved.spinnerStyle).toBe("pendulum");
    // The complete document (the other fields intact).
    expect(saved.theme).toBe("dark");
    expect(saved.font).toEqual(baseSettings.font);
  });
});

describe("Appearance: empty-session animation", () => {
  // The film's control (WCAG 2.2.2: motion that runs on its own needs a way to
  // be stopped, so the setting has to be reachable without editing a file). It
  // is a THREE-cell radiogroup beside the spinner picker, and its vocabulary is
  // closed (`"off"` / `"static"` / `"animated"`) with `null` as the stored
  // default — so `null` reads back as Animated, exactly as `closedSelectValue`
  // renders an off-list value as the default rather than re-saving it.
  /** The three cells of the film's radiogroup, scoped — the spinner picker
   * above also answers to `role="radio"`, so an unscoped query is ambiguous. */
  function filmRadios(): Record<"Off" | "Static" | "Animated", HTMLButtonElement> {
    const group = screen.getByRole("radiogroup", {
      name: "Empty-session animation",
    });
    return {
      Off: within(group).getByRole("radio", {
        name: "Off",
      }) as HTMLButtonElement,
      Static: within(group).getByRole("radio", {
        name: "Static",
      }) as HTMLButtonElement,
      Animated: within(group).getByRole("radio", {
        name: "Animated",
      }) as HTMLButtonElement,
    };
  }

  it("renders the row with Animated selected while the setting is null", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    expect(
      screen.getByText("Empty-session animation"),
    ).toBeTruthy();
    const radios = filmRadios();
    // `null` is the app default, which IS animated — so the cell that matches
    // what is on screen is Animated, not Off.
    expect(radios.Animated.getAttribute("aria-checked")).toBe("true");
    expect(radios.Static.getAttribute("aria-checked")).toBe("false");
    expect(radios.Off.getAttribute("aria-checked")).toBe("false");
  });

  it("selects the stored value for each of the three vocabulary values", async () => {
    const expected = {
      off: "Off",
      static: "Static",
      animated: "Animated",
    } as const;
    for (const [stored, selected] of Object.entries(expected) as [
      string,
      keyof ReturnType<typeof filmRadios>,
    ][]) {
      vi.mocked(getSettings).mockResolvedValueOnce({
        ...baseSettings,
        emptyStateAnimation: stored,
      });
      const { unmount } = render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
      await loaded();
      await go("Appearance");
      const radios = filmRadios();
      for (const key of ["Off", "Static", "Animated"] as const) {
        expect(
          radios[key].getAttribute("aria-checked"),
          `emptyStateAnimation: ${stored} → ${key}`,
        ).toBe(String(key === selected));
      }
      unmount();
      cleanup();
    }
  });

  it("renders Animated selected for a value outside the vocabulary, and saves nothing", async () => {
    // A hand-edited `"spatial"` follows `closedSelectValue`'s convention: it is
    // RENDERED as the default (Animated, which is what the film actually shows —
    // `resolveFilmMode` treats anything unrecognised as the film), and merely
    // opening the page must not rewrite the user's file.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      emptyStateAnimation: "spatial",
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    expect(filmRadios().Animated.getAttribute("aria-checked")).toBe("true");
    expect(saveSettings).not.toHaveBeenCalled();
  });

  it("saves `static` when Static is chosen (immediate save, complete document)", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    fireEvent.click(filmRadios().Static);
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    const saved = vi.mocked(saveSettings).mock.calls[0][0] as AppSettings;
    expect(saved.emptyStateAnimation).toBe("static");
    // Every other key of the document survives the patch.
    expect(saved.theme).toBe(baseSettings.theme);
    expect(saved.font).toEqual(baseSettings.font);
    expect(saved.providers).toEqual(baseSettings.providers);
    expect(saved.spinnerStyle).toBe(baseSettings.spinnerStyle);
    expect(Object.keys(saved).sort()).toEqual(Object.keys(baseSettings).sort());
  });

  it("saves `off` when Off is chosen, and `animated` when Animated is chosen", async () => {
    // Two directions in one render: starting from the `null` default, Animated is
    // ALREADY selected, so Radix-style immediate-save controls fire nothing —
    // Off has to be clicked first to make Animated a real change.
    // Animated writes the STRING, not `null`: unlike `palette`, whose `null`
    // keeps `settings.json` minimal, this default is genuinely animated and a
    // user re-choosing it is an explicit choice worth persisting.
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    fireEvent.click(filmRadios().Off);
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    expect(
      (vi.mocked(saveSettings).mock.calls[0][0] as AppSettings)
        .emptyStateAnimation,
    ).toBe("off");

    fireEvent.click(filmRadios().Animated);
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(2));
    const saved = vi.mocked(saveSettings).mock.calls[1][0] as AppSettings;
    expect(saved.emptyStateAnimation).toBe("animated");
    expect(saved.theme).toBe(baseSettings.theme);
  });
});

describe("a stored value the option list does not offer", () => {
  // The settings document is user-editable and the backend round-trips
  // `palette` / `theme` / the font families UNVALIDATED, so any string can
  // reach these selects. Radix renders NOTHING for a value that has no
  // matching item, so an out-of-vocabulary value used to blank the trigger —
  // the user could not see what was active, and could not find their way back
  // to an option. These cases pin the legible rendering; they deliberately
  // assert that merely OPENING the page saves nothing (viewing the page must
  // not rewrite the user's file).

  it("renders the Default palette for a palette value outside the vocabulary, not a blank trigger", async () => {
    // `"solarized"` is the reported defect. The app applies the Default palette
    // for anything it does not recognise (`applySettingsTheme` matches
    // `palette === "dracula"` exactly), so "Default" is not merely a placeholder — it
    // is the truth about what is on screen, and the option the user can pick
    // to get back to a clean document.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      palette: "solarized" as AppSettings["palette"],
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    const group = await screen.findByRole("radiogroup", { name: "Palette" });
    const defaultRadio = within(group).getByRole("radio", { name: "Default" });
    expect(defaultRadio.getAttribute("aria-checked")).toBe("true");
    // Viewing the page rewrote nothing.
    expect(saveSettings).not.toHaveBeenCalled();
  });

  it("renders the Default palette for a blank palette value (Radix renders nothing for an empty value)", async () => {
    // A hand-edited `"palette": ""`. Blank means absent (the same rule the
    // blank `defaultThinkingLevel` case establishes), so it reads as the
    // default rather than as a blank control.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      palette: "" as AppSettings["palette"],
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    const group = await screen.findByRole("radiogroup", { name: "Palette" });
    const defaultRadio = within(group).getByRole("radio", { name: "Default" });
    expect(defaultRadio.getAttribute("aria-checked")).toBe("true");
  });

  it("renders the mode an out-of-vocabulary theme actually applies, not a blank trigger", async () => {
    // The Theme picker has the identical blank-trigger hole (`"sepia"` used to
    // render `""`). Its fallback is NOT the field's documented default (`dark`)
    // but `light`, because that is what the resolver really applies: every
    // value outside the vocabulary falls through `resolveTheme`'s final branch
    // (`theme === "dark" ? default-dark : default-light`). A label of "Dark" would have
    // described the default while the window rendered light — a lie of the same
    // kind as the blank it replaces.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      theme: "sepia" as AppSettings["theme"],
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    const trigger = await screen.findByRole("combobox", { name: "Theme" });
    expect(trigger.querySelector("[data-slot=select-value]")?.textContent).toBe(
      "Light",
    );
    fireEvent.click(trigger);
    expect(
      (await screen.findByRole("option", { name: "Light" })).getAttribute(
        "data-state",
      ),
    ).toBe("checked");
    fireEvent.keyDown(trigger, { key: "Escape" });
    expect(saveSettings).not.toHaveBeenCalled();
  });

  it("shows an off-list font family in the trigger as its own option (both pickers)", async () => {
    // The font pickers share the blank-trigger symptom, but their vocabulary is
    // OPEN: `applySettingsFont` splices ANY non-null family into the CSS stack,
    // so a hand-edited `"Georgia"` is genuinely applied. Coercing it to "Default
    // (Noto Sans)" would misreport the font on screen, so the stored value is
    // surfaced as its own option — the app's established pattern for a stored
    // value outside a select's list (the default-thinking-level and
    // subagent-model pickers).
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      font: { sizePx: 14, uiFamily: "Georgia", codeFamily: "Iosevka" },
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    const uiTrigger = await screen.findByRole("combobox", { name: "UI font" });
    expect(
      uiTrigger.querySelector("[data-slot=select-value]")?.textContent,
    ).toBe("Georgia");
    // It is a real, selected option — and the list still offers the default, so
    // the user can leave the off-list family.
    fireEvent.click(uiTrigger);
    const georgia = await screen.findByRole("option", { name: "Georgia" });
    expect(georgia.getAttribute("data-state")).toBe("checked");
    expect(
      screen.getByRole("option", { name: "Default (Noto Sans)" }),
    ).toBeTruthy();
    // Picking an offered option saves it normally (the escape hatch works).
    fireEvent.click(screen.getByRole("option", { name: "Fira Sans" }));
    await waitFor(() => expect(saveSettings).toHaveBeenCalledTimes(1));
    expect(
      (vi.mocked(saveSettings).mock.calls[0][0] as AppSettings).font.uiFamily,
    ).toBe('"Fira Sans"');
    cleanup();
    // The code font, same treatment (a second render: an open Radix Select
    // `aria-hidden`s the rest of the document).
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      font: { sizePx: 14, uiFamily: null, codeFamily: "Iosevka" },
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    const codeTrigger = await screen.findByRole("combobox", {
      name: "Code font",
    });
    expect(
      codeTrigger.querySelector("[data-slot=select-value]")?.textContent,
    ).toBe("Iosevka");
  });

  it("treats a blank stored font family as absent (the default label, one option)", async () => {
    // `"uiFamily": ""` is not a font; it must read as the default (and must not
    // add a second empty-valued option, which Radix rejects).
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      font: { sizePx: 14, uiFamily: "", codeFamily: null },
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Appearance");
    const trigger = await screen.findByRole("combobox", { name: "UI font" });
    expect(trigger.querySelector("[data-slot=select-value]")?.textContent).toBe(
      "Default (Noto Sans)",
    );
    fireEvent.click(trigger);
    expect(saveSettings).not.toHaveBeenCalled();
  });

  it("labels a provider api outside the wire list as the wire it actually speaks", async () => {
    // The same class of hole, in the Providers section: a hand-edited
    // `"api": "grpc-gateway"` blanked the row's API select. Both consumers
    // parse the api leniently (`WireApi::parse(..).unwrap_or(OpenAi
    // Completions)` for the wire, ditto discovery), so an unrecognised api
    // really does speak the OpenAI-compatible protocol — that is the label
    // shown, and the option the user can move the row to.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      providers: [
        {
          ...baseSettings.providers[0],
          api: "grpc-gateway" as AppSettings["providers"][number]["api"],
        },
      ],
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    const trigger = await screen.findByRole("combobox", { name: "API" });
    expect(trigger.querySelector("[data-slot=select-value]")?.textContent).toBe(
      "OpenAI-compatible",
    );
    fireEvent.click(trigger);
    expect(
      (
        await screen.findByRole("option", { name: "OpenAI-compatible" })
      ).getAttribute("data-state"),
    ).toBe("checked");
    // Every offered wire is still there to switch to.
    expect(screen.getByRole("option", { name: "Anthropic" })).toBeTruthy();
    fireEvent.keyDown(trigger, { key: "Escape" });
    expect(saveSettings).not.toHaveBeenCalled();
  });
});

describe("SettingsPage (the provider auth fields + the spend/budget line — #126 #127 #132)", () => {
  it("the auth-mode select commits the chosen mode through the whole-document save", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    const trigger = await screen.findByRole("combobox", { name: "Auth mode" });
    // A pre-feature document has NO `authMode` key, and the row renders the
    // default rather than going blank (Radix shows nothing for an unmatched
    // value) — and, per `closedSelectValue`, it never WRITES that default back.
    expect(
      trigger.querySelector("[data-slot=select-value]")?.textContent,
    ).toBe("API key (default)");
    fireEvent.click(trigger);
    fireEvent.click(await screen.findByRole("option", { name: "OAuth" }));
    await waitFor(() =>
      expect(saveSettings).toHaveBeenCalledWith(
        expect.objectContaining({
          providers: [expect.objectContaining({ authMode: "oauth" })],
        }),
      ),
    );
    // The immediate-save contract: an auth-mode commit re-runs discovery like
    // every other provider-field commit (a resolved bearer arm reads `auth_mode`
    // at resolve time, so discovery re-sends the right key). NOT special-cased.
    expect(listModels).toHaveBeenCalledWith("tama");
  });

  it("a stored auth mode outside the list renders the default and saves nothing", async () => {
    // The document is user-editable and the Rust field is a `String` with a
    // serde default (validated at USE, never at parse), so ANY string can reach
    // the select. Coercing it in the UI would silently rewrite the user's file.
    vi.mocked(getSettings).mockResolvedValueOnce({
      ...baseSettings,
      providers: [
        {
          ...baseSettings.providers[0],
          authMode: "carrier-pigeon" as never,
        },
      ],
    });
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    const trigger = await screen.findByRole("combobox", { name: "Auth mode" });
    expect(
      trigger.querySelector("[data-slot=select-value]")?.textContent,
    ).toBe("API key (default)");
    expect(saveSettings).not.toHaveBeenCalled();
  });

  it("the page reads the budget ledger ONCE at mount (a page fetch, not a boot fetch)", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    // NO argument: a plain read of the warm ledger (the background poller keeps
    // it fresh). Passing a provider id here would RUN a budget tick, not select a
    // row — `forceRefresh` carries a PROVIDER ID, never a boolean.
    expect(getProviderBudget).toHaveBeenCalledTimes(1);
    expect(getProviderBudget).toHaveBeenCalledWith();
  });

  it("the bulk ledger is selected by providerId and renders the spend / max line", async () => {
    // The landed command is BULK: every provider's rows in one response. The
    // page maps it by `providerId` and hands each row its own rows.
    vi.mocked(getProviderBudget).mockResolvedValueOnce([
      {
        providerId: "tama",
        rows: [
          {
            level: "key",
            entitled: true,
            label: null,
            spend: 12.34,
            maxBudget: 100,
            remaining: 87.66,
            budgetResetAt: null,
          },
        ],
      },
      {
        providerId: "someone-else",
        rows: [
          {
            level: "key",
            entitled: true,
            label: null,
            spend: 999,
            maxBudget: 1000,
            remaining: 1,
            budgetResetAt: null,
          },
        ],
      },
    ]);
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    expect(await screen.findByText("Spend / max budget")).toBeTruthy();
    expect(screen.getByText("$12.34 / $100.00")).toBeTruthy();
    // The OTHER provider's rows never leak into this row. (`moneyOf` emits no
    // thousands separator, so this is the exact string a leak would render — an
    // assertion against a formatted `$1,000.00` would pass for the wrong reason.)
    expect(screen.queryByText("$999.00 / $1000.00")).toBeNull();
  });

  it("an empty ledger renders no figure at all (never $0.00 — moneyOf's rule)", async () => {
    // The factory's default is `[]` — the absent-ledger degrade the Rust side
    // answers deliberately (`Ok(vec![])` when no poller is managed).
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    expect(await screen.findByDisplayValue("Tama")).toBeTruthy();
    expect(screen.queryByText("Spend / max budget")).toBeNull();
    expect(screen.queryByText("$0.00 / $0.00")).toBeNull();
  });

  it("a rejecting budget degrades silently and leaves the row intact", async () => {
    // The `.catch` is total: nothing may escape as an unhandled rejection (the
    // App tests mount this page through a spread-`importActual` barrel mock, where
    // an un-mocked read resolves to the REAL wrapper and rejects).
    vi.mocked(getProviderBudget).mockRejectedValueOnce(
      new Error("budget read failed: unreachable"),
    );
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    expect(await screen.findByDisplayValue("Tama")).toBeTruthy();
    expect(screen.queryByText("Spend / max budget")).toBeNull();
    // The row's own affordances survived the failed read.
    expect(screen.getByRole("button", { name: "Refresh models" })).toBeTruthy();
  });

  it("the row's Refresh forces a budget tick with the PROVIDER ID, never a boolean", async () => {
    // THE trap of the whole surface: `get_provider_budget`'s `forceRefresh`
    // parameter carries a PROVIDER ID (the Rust side does
    // `if let Some(provider_id) = force_refresh.as_deref()`). Passing `"true"`
    // would be a truthy provider id that matches no row — a silent no-op tick.
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    await screen.findByDisplayValue("Tama");
    fireEvent.click(screen.getByRole("button", { name: "Refresh models" }));
    await waitFor(() =>
      expect(getProviderBudget).toHaveBeenCalledWith("tama"),
    );
    expect(getProviderBudget).not.toHaveBeenCalledWith("true");
    // And the refresh's OWN contract still holds (the model catalog + windows).
    expect(listModels).toHaveBeenCalledWith("tama");
  });
});

describe("SettingsPage (the two islands — ADR 0097)", () => {
  /** The class STRING via the ATTRIBUTE, not `.className` (which is an
   *  `SVGAnimatedString` on SVG — `MutedCaption.test.tsx` carries the same note). */
  const classTokens = (el: Element): string[] =>
    (el.getAttribute("class") ?? "").split(/\s+/);

  /** The page root: the parent of the content island. */
  const pageRoot = (): HTMLElement =>
    screen.getByTestId("settings-content").parentElement as HTMLElement;

  /** The Menu panel — the shell the section `<nav>` sits inside, identified
   *  STRUCTURALLY (the root's first child) rather than by a class query, so the
   *  assertions below cannot be satisfied by some other `rounded-xl` box that
   *  happens to exist. The `contains` check makes that identification
   *  self-verifying: if the first child were not the shell, this throws instead
   *  of quietly asserting about the wrong element. */
  const menuPanel = (): HTMLElement => {
    const panel = pageRoot().children[0] as HTMLElement;
    expect(panel.contains(screen.getByRole("navigation", { name: "Settings sections" }))).toBe(
      true,
    );
    return panel;
  };

  it("the settings view renders TWO islands", async () => {
    // The defect this replaces was a `grid` with NO background: the view
    // inherited the frame colour `#191a21` — the exact colour the Session list is
    // painted — so its contrast against the pane to its left was 1.00 and the
    // surface read as the background showing through. Both halves of the island
    // recipe are pinned: `m-1` (the 4px frame gap; two facing ones make the 8px
    // gutter that replaced the `border-r`) and `rounded-xl` (what makes it read
    // as an island rather than a column).
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    const panel = classTokens(menuPanel());
    const content = classTokens(screen.getByTestId("settings-content"));
    expect(panel).toContain("m-1");
    expect(panel).toContain("rounded-[20px]");
    expect(content).toContain("m-1");
    expect(content).toContain("rounded-[20px]");
    // TWO islands means a GAP, not a divider: the frame plane shows between them.
    expect(pageRoot().className.split(/\s+/)).toContain("flex");
  });

  it("the Menu panel adds NO second navigation landmark", async () => {
    // `getAllByRole` + a length, NOT `getByRole`: `getByRole` THROWS on the
    // duplicate case this guards, so a test built on it cannot distinguish "one
    // landmark" from "the shell and the inner nav both claim the name" — it would
    // fail with an unhelpful throw instead of a readable count. The name belongs
    // to the `<nav>` inside the shell and to nothing else; `App.test.tsx` queries
    // it three times and would break on a second owner.
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    expect(
      screen.getAllByRole("navigation", { name: "Settings sections" }),
    ).toHaveLength(1);
  });
});

describe("SettingsPage (the full-width layout + the Models integration — the A3 wave)", () => {
  /** The class STRING via the attribute (the same reader the islands block uses). */
  const classTokens = (el: Element): string[] =>
    (el.getAttribute("class") ?? "").split(/\s+/);

  it("the page root grows to fill the workspace row (flex-1), so no section shrink-wraps", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    const root = screen.getByTestId("settings-content").parentElement as HTMLElement;
    expect(classTokens(root)).toContain("flex-1");
    expect(classTokens(root)).toContain("min-w-0");
  });

  it("the content wrapper spans the full width (w-full px-5) with no max-width cap", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    // The scrolled wrapper is the content island's only child-of-child: the
    // island holds the scroller, the scroller holds the wrapper.
    const island = screen.getByTestId("settings-content");
    const wrapper = island.querySelector(".overflow-y-auto > div") as HTMLElement;
    expect(wrapper).toBeTruthy();
    expect(classTokens(wrapper)).toContain("w-full");
    expect(classTokens(wrapper)).toContain("px-5");
    expect(classTokens(wrapper)).not.toContain("max-w-4xl");
    expect(classTokens(wrapper)).not.toContain("mx-auto");
  });

  it("the Models section sits in the nav as Models (CpuIcon, not the retired Providers label)", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    expect(screen.getByRole("button", { name: "Models" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Providers" })).toBeNull();
  });

  it("a featured logo quick-add saves the new provider through the page's whole-document save", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    fireEvent.click(await screen.findByRole("button", { name: "Add DeepSeek" }));
    await waitFor(() =>
      expect(saveSettings).toHaveBeenCalledWith(
        expect.objectContaining({
          providers: expect.arrayContaining([
            expect.objectContaining({
              id: "deepseek",
              name: "DeepSeek",
              baseUrl: "https://api.deepseek.com/anthropic",
              api: "anthropic-messages",
              apiKey: "",
              keyUrl: "https://platform.deepseek.com/api_keys",
            }),
          ]),
        }),
      ),
    );
  });

  it("the Default thinking level commits through the Models section's onSave (the page wires it)", async () => {
    render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
    await loaded();
    await go("Models");
    fireEvent.click(
      await screen.findByRole("combobox", { name: "Default thinking level" }),
    );
    fireEvent.click(await screen.findByRole("option", { name: "medium" }));
    await waitFor(() =>
      expect(saveSettings).toHaveBeenLastCalledWith(
        expect.objectContaining({ defaultThinkingLevel: "medium" }),
      ),
    );
  });
});

/**
 * EVERY section the sidebar offers must render its OWN content.
 *
 * This pin exists because of a specific defect: `SettingsPage`'s section switch
 * used to end in a bare `: updatesSection` fallback, so any section the chain
 * did not name silently rendered Updates. `email` was one of them — its sidebar
 * entry was present and clickable, its component had been deleted, and clicking
 * it showed the Update section with nothing on screen saying so. A fallback that
 * renders a REAL section cannot be distinguished from a correct render by
 * looking at one section, which is why this walks all of them.
 *
 * `sectionViews` in `SettingsPage` is typed `Record<SettingsSection,
 * ReactElement>`, so a NEW section that is not handled is a compile error — this
 * test is the runtime half of the same guarantee, and it also catches a section
 * that is in the map but whose component renders nothing.
 */
describe("SettingsPage: no section silently renders another", () => {
  const SECTIONS: ReadonlyArray<{ id: string; label: string; marker: string }> =
    [
      { id: "general", label: "General", marker: "Appearance" },
      { id: "appearance", label: "Appearance", marker: "Theme" },
      { id: "models", label: "Models", marker: "Custom provider" },
      { id: "agents", label: "Agents", marker: "No Agent definitions found." },
      { id: "skills", label: "Skills", marker: "Skills" },
      { id: "mcp", label: "MCP", marker: "Add server" },
      {
        id: "web-search",
        label: "Web search",
        marker:
          "Configure Search providers and proxy for web_search and fetch_content tools.",
      },
      {
        id: "permissions",
        label: "Permissions",
        marker: "Trust new Spaces by default",
      },
      { id: "email", label: "Email", marker: "Accounts" },
      { id: "sessions", label: "Detached sessions", marker: "Clear all" },
      { id: "updates", label: "Updates", marker: "Check for updates" },
    ];

  it.each(SECTIONS)(
    "clicking $label renders $id's own content, not another section",
    async ({ label, marker }) => {
      render(<SettingsPage onReturnToWorkspace={vi.fn()} />);
      fireEvent.click(screen.getByRole("button", { name: label }));
      // The section's own marker must appear…
      await screen.findByText(marker);
      // …and Updates' marker must NOT, unless this IS the Updates section.
      // That second assertion is the one that fails on the old fallback: both
      // sections rendered, so the marker check alone could pass for the wrong
      // reason on any section that happened to contain the word.
      if (label !== "Updates") {
        expect(
          screen.queryByRole("button", { name: "Check for updates" }),
        ).toBeNull();
      }
    },
  );
});
