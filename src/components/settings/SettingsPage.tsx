import { useEffect, useMemo, useRef, useState } from "react";
import type { ReactElement } from "react";

import { getAppInfo } from "@/lib/version";
import {
  getProviderBudget,
  listKnownProviders,
  listModels,
  listSessions,
  listTools,
  shellSandboxAvailable,
  type AccessRule,
  type McpServerEntry,
  type ModelDto,
  type ProviderBudgetRowDto,
  type ProviderConfig,
  type KnownProvider,
} from "@/lib/tauri";
import {
  buildAddProviderPatch,
  buildCommitProviderPatch,
  resolveThinkingLevelOptions,
  type AddProviderTemplate,
} from "@/lib/providerSettings";
import { MenuPanel } from "@/components/MenuPanel";
import { useSettingsDocument } from "@/hooks/useSettingsDocument";
import { useSessions } from "@/store/sessions";
import { useModelCatalog } from "@/store/modelCatalog";
import { useOnboarding } from "@/store/onboarding";
import { useAppMode } from "@/store/appMode";
import GeneralSection from "./GeneralSection";
import AccountsSection from "./AccountsSection";
import AppearanceSection from "./AppearanceSection";
import ReadingSection from "./ReadingSection";
import ComposingSection from "./ComposingSection";
import NotificationsSection from "./NotificationsSection";
import SmartViewsRulesSection from "./SmartViewsRulesSection";
import PrivacySection from "./PrivacySection";
import ShortcutsSection from "./ShortcutsSection";
import ProviderSection from "./ProviderSection";
import UpdateSection from "./UpdateSection";
import McpSection, { type McpDraft } from "./McpSection";
import type { RuleDraft } from "./PermissionsSection";
import WebSearchSection from "./WebSearchSection";
import SettingsSidebar, {
  resolveSettingsSection,
  type SettingsSection,
} from "./SettingsSidebar";

export interface HighlightedSetting {
  id: string;
  nonce: number;
}

const HIGHLIGHT_CLASSES = [
  "bg-m3-primary-container/20",
  "border-l-2",
  "border-primary",
  "!ring-2",
  "!ring-primary/50",
] as const;

const FOCUSABLE_SELECTOR = [
  "button:not([disabled])",
  "input:not([disabled])",
  "select:not([disabled])",
  "textarea:not([disabled])",
  '[role="combobox"]:not([aria-disabled="true"])',
  '[role="switch"]:not([aria-disabled="true"])',
  '[role="radio"]:not([aria-disabled="true"])',
  '[tabindex]:not([tabindex="-1"])',
].join(", ");

const SECTION_HEADERS: Record<
  SettingsSection,
  { title: string; subtitle: string }
> = {
  general: {
    title: "General",
    subtitle: "Startup behavior, system tray, swipe gestures, and onboarding.",
  },
  accounts: {
    title: "Accounts",
    subtitle: "Connected mail accounts, sync status, and local cache limits.",
  },
  appearance: {
    title: "Appearance",
    subtitle: "Theme mode, color palette, typography, and quick actions.",
  },
  reading: {
    title: "Reading",
    subtitle: "Read-state timing, translation model, and remote-image privacy.",
  },
  composing: {
    title: "Composing",
    subtitle: "Undo Send window and synced sender identities.",
  },
  notifications: {
    title: "Notifications",
    subtitle: "New mail notifications and AI attention alerts.",
  },
  "smart-views": {
    title: "Rules & Smart Views",
    subtitle: "Dynamic Smart Views, Reminders window, learned rules, and opt-in Learn-Once AI classification.",
  },
  privacy: {
    title: "Privacy & Safety",
    subtitle: "Draft-only mail guarantees, AI session history, and tool permissions.",
  },
  shortcuts: {
    title: "Shortcuts",
    subtitle: "Keyboard shortcuts for mail triage, composing, and the assistant.",
  },
  models: {
    title: "Models",
    subtitle: "Default models, session naming, enabled tools, and configured providers.",
  },
  mcp: {
    title: "MCP",
    subtitle: "Model Context Protocol servers and external tool integrations.",
  },
  "web-search": {
    title: "Web search",
    subtitle: "Search provider credentials and web retrieval configuration.",
  },
  updates: {
    title: "Updates",
    subtitle: "Application version, release updates, and diagnostics.",
  },
};

function escapeAttrValue(value: string): string {
  if (typeof CSS !== "undefined" && typeof CSS.escape === "function") {
    return CSS.escape(value);
  }
  return value.replace(/\\/g, "\\\\").replace(/"/g, '\\"');
}

export default function SettingsPage({
  onReturnToWorkspace,
  section: controlledSection,
  onSelectSection,
  embedded = false,
  platform: controlledPlatform,
  highlightedSetting: controlledHighlight,
}: {
  onReturnToWorkspace: () => void;
  section?: SettingsSection;
  onSelectSection?: (section: SettingsSection) => void;
  /** When `true` (`App.tsx`), `SettingsSidebar` is mounted inside
   *  `LeftSidebarShell`, so `SettingsPage` renders only the content island. */
  embedded?: boolean;
  /** Platform supplied by `App` when embedded; fetched locally when standalone. */
  platform?: string | null;
  /** Transient jump-highlight target supplied by `App` when embedded. */
  highlightedSetting?: HighlightedSetting | null;
}): ReactElement {
  const { settings, patch: update } = useSettingsDocument();
  const [localSection, setLocalSection] = useState<SettingsSection>("general");
  const section = controlledSection ?? localSection;
  const selectSection = onSelectSection ?? setLocalSection;

  const [localHighlight, setLocalHighlight] =
    useState<HighlightedSetting | null>(null);
  const activeHighlight =
    controlledHighlight !== undefined ? controlledHighlight : localHighlight;

  const contentRef = useRef<HTMLElement | null>(null);

  const pendingSettingsSection = useAppMode((s) => s.pendingSettingsSection);
  const clearPendingSettingsSection = useAppMode(
    (s) => s.clearPendingSettingsSection,
  );
  useEffect(() => {
    if (!pendingSettingsSection) return;
    const resolved = resolveSettingsSection(pendingSettingsSection);
    if (resolved !== null) {
      selectSection(resolved);
    }
    clearPendingSettingsSection();
  }, [pendingSettingsSection, clearPendingSettingsSection, selectSection]);

  const [models, setModels] = useState<ModelDto[]>([]);
  const [knownProviders, setKnownProviders] = useState<KnownProvider[]>([]);
  const [budgets, setBudgets] = useState<
    Record<string, ProviderBudgetRowDto[] | undefined>
  >({});
  const [tools, setTools] = useState<string[]>([]);
  const [localPlatform, setLocalPlatform] = useState<string | null>(null);
  const platform =
    controlledPlatform !== undefined ? controlledPlatform : localPlatform;
  const [sandboxSupported, setSandboxSupported] = useState<boolean | null>(null);
  const [mcpDialog, setMcpDialog] = useState<McpDraft | null>(null);
  const [rulesDialog, setRulesDialog] = useState<RuleDraft | null>(null);

  useEffect(() => {
    listModels()
      .then(setModels)
      .catch(() => {});
    listTools()
      .then(setTools)
      .catch(() => {});
    if (controlledPlatform === undefined) {
      void getAppInfo()
        .then((info) => setLocalPlatform(info.platform))
        .catch(() => setLocalPlatform(null));
    }
    void shellSandboxAvailable()
      .then(setSandboxSupported)
      .catch(() => setSandboxSupported(false));
    listKnownProviders()
      .then(setKnownProviders)
      .catch((error) => {
        console.error("loading the known-providers catalog failed", error);
        setKnownProviders([]);
      });
    getProviderBudget()
      .then((all) =>
        setBudgets(
          Object.fromEntries(all.map((dto) => [dto.providerId, dto.rows])),
        ),
      )
      .catch(() => {});
  }, [controlledPlatform]);

  const lastAppliedHighlightNonceRef = useRef<number | null>(null);

  // Transient row highlight + scroll + focus when jumping from Settings Search.
  useEffect(() => {
    if (!activeHighlight) return;
    if (activeHighlight.nonce === lastAppliedHighlightNonceRef.current) return;
    const root = contentRef.current;
    if (!root) return;
    const target = root.querySelector<HTMLElement>(
      `[data-setting-id="${escapeAttrValue(activeHighlight.id)}"]`,
    );
    if (!target) return;

    lastAppliedHighlightNonceRef.current = activeHighlight.nonce;

    target.scrollIntoView?.({ behavior: "smooth", block: "center" });
    target.setAttribute("data-highlighted", "true");
    target.classList.add(...HIGHLIGHT_CLASSES);

    // Focus an inner focusable control (not the row container itself) so
    // `base.css`'s `:focus { box-shadow: none !important }` never erases the
    // row highlight ring, and without clicking or toggling any control.
    const focusable = target.querySelector<HTMLElement>(FOCUSABLE_SELECTOR);
    focusable?.focus({ preventScroll: true });

    const clearHighlight = () => {
      target.removeAttribute("data-highlighted");
      target.classList.remove(...HIGHLIGHT_CLASSES);
    };
    const timer = setTimeout(clearHighlight, 1500);
    return () => {
      clearTimeout(timer);
      clearHighlight();
    };
  }, [activeHighlight, section]);

  const handleJumpToSetting = (
    targetSection: SettingsSection,
    settingId: string,
  ) => {
    selectSection(targetSection);
    setLocalHighlight((prev) => ({
      id: settingId,
      nonce: (prev?.nonce ?? 0) + 1,
    }));
  };

  const { thinkingLevelUnion, storedLevelOutsideUnion } = useMemo(
    () => resolveThinkingLevelOptions(models, settings?.defaultThinkingLevel),
    [models, settings?.defaultThinkingLevel],
  );

  const commitProviderField = (index: number, patch: Partial<ProviderConfig>) => {
    if (settings === null) return;
    const { nextSettings, providerId } = buildCommitProviderPatch(
      settings,
      index,
      patch,
    );
    update(nextSettings);
    void listModels(providerId).then(setModels).catch(() => {});
  };

  const addProvider = (template?: AddProviderTemplate) => {
    if (settings === null) return;
    const { nextSettings, addedId } = buildAddProviderPatch(settings, template);
    update(nextSettings);
    useModelCatalog.getState().loadModels(addedId).catch(() => {});
  };

  const removeProvider = (id: string) => {
    if (settings === null) return;
    update({ providers: settings.providers.filter((p) => p.id !== id) });
  };

  const toggleTool = (name: string) => {
    if (settings === null) return;
    const current = settings.enabledTools;
    const next = current.includes(name)
      ? current.filter((n) => n !== name)
      : [...current, name];
    update({ enabledTools: next });
  };

  const saveMcpServer = (name: string, entry: McpServerEntry) => {
    if (settings === null) return;
    update({ mcpServers: { ...settings.mcpServers, [name]: entry } });
    setMcpDialog(null);
  };

  const removeMcpServer = (name: string) => {
    if (settings === null) return;
    const mcpServers = { ...settings.mcpServers };
    delete mcpServers[name];
    update({ mcpServers });
  };

  const saveRule = (rule: AccessRule, replaces?: AccessRule) => {
    if (settings === null) return;
    const rules = settings.filePolicy?.rules ?? [];
    const index = replaces === undefined ? -1 : rules.indexOf(replaces);
    update({
      filePolicy: {
        ...settings.filePolicy,
        rules:
          index === -1
            ? [...rules, rule]
            : rules.map((r, i) => (i === index ? rule : r)),
      },
    });
    setRulesDialog(null);
  };

  const removeRule = (rule: AccessRule) => {
    if (settings === null) return;
    const rules = settings.filePolicy?.rules ?? [];
    update({
      filePolicy: {
        ...settings.filePolicy,
        rules: rules.filter((r) => r !== rule),
      },
    });
  };

  const refreshBudgetFor = (id: string): void => {
    getProviderBudget(id)
      .then((all) =>
        setBudgets(
          Object.fromEntries(all.map((dto) => [dto.providerId, dto.rows])),
        ),
      )
      .catch(() => {});
  };

  const refreshProvider = (id: string): Promise<void> => {
    refreshBudgetFor(id);
    return listModels(id)
      .then(setModels)
      .then(() =>
        listSessions(true).then((rows) =>
          useSessions.getState().mergeRefreshedSessionRows(rows),
        ),
      )
      .then(() => useModelCatalog.getState().loadModels(id))
      .catch(() => {});
  };

  const sectionViews: Record<SettingsSection, ReactElement> = {
    general: (
      <GeneralSection
        settings={settings}
        onSave={update}
        platform={platform}
        onRunOnboarding={() => {
          onReturnToWorkspace();
          useOnboarding.getState().start(0);
        }}
      />
    ),
    accounts: <AccountsSection />,
    appearance: <AppearanceSection settings={settings} onSave={update} />,
    reading: <ReadingSection />,
    composing: <ComposingSection />,
    notifications: (
      <NotificationsSection settings={settings} onSave={update} />
    ),
    "smart-views": <SmartViewsRulesSection />,
    privacy: (
      <PrivacySection
        settings={settings}
        dialog={rulesDialog}
        setDialog={setRulesDialog}
        shellSandboxAvailable={platform === "linux"}
        shellSandboxSupported={sandboxSupported === true}
        onSave={update}
        onSaveRule={saveRule}
        onRemoveRule={removeRule}
      />
    ),
    shortcuts: <ShortcutsSection />,
    models: (
      <ProviderSection
        settings={settings}
        models={models}
        knownProviders={knownProviders}
        onSave={update}
        thinkingLevelUnion={thinkingLevelUnion}
        storedLevelOutsideUnion={storedLevelOutsideUnion}
        onCommitField={commitProviderField}
        budgets={budgets}
        onRefresh={refreshProvider}
        onRemove={removeProvider}
        onAdd={addProvider}
        tools={tools}
        onToggleTool={toggleTool}
      />
    ),
    mcp: (
      <McpSection
        settings={settings}
        dialog={mcpDialog}
        setDialog={setMcpDialog}
        onSave={saveMcpServer}
        onRemove={removeMcpServer}
      />
    ),
    "web-search": (
      <div data-setting-id="web-search.providers">
        <WebSearchSection settings={settings} onSave={update} />
      </div>
    ),
    updates: <UpdateSection />,
  };

  const activeSection = sectionViews[section];
  const activeHeader = SECTION_HEADERS[section];

  return (
    <div className="flex h-full min-w-0 flex-1">
      {!embedded && (
        <MenuPanel width={268}>
          <div className="flex h-full flex-col">
            <SettingsSidebar
              section={section}
              onSelectSection={selectSection}
              platform={platform}
              onJumpToSetting={handleJumpToSetting}
            />
          </div>
        </MenuPanel>
      )}
      <section
        ref={contentRef}
        className="relative m-1 flex min-w-0 flex-1 flex-col overflow-hidden rounded-[20px] bg-chat"
        data-testid="settings-content"
      >
        <div className="flex-1 overflow-y-auto">
          <div className="w-full px-5 pb-10 pt-5">
            <header className="mb-5 px-0.5">
              <h1 className="m3-headline-small-emph text-foreground">
                {activeHeader.title}
              </h1>
              <p className="mt-1 text-ui-sm text-foreground-subtle">
                {activeHeader.subtitle}
              </p>
            </header>
            {activeSection}
          </div>
        </div>
      </section>
    </div>
  );
}
