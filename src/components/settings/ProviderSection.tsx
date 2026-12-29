import { useState } from "react";
import type { ReactElement } from "react";
import { Check, EyeIcon, EyeOffIcon, RefreshCwIcon, TrashIcon } from "lucide-react";
import type {
  AppSettings,
  KnownProvider,
  ModelDto,
  ProviderAuthMode,
  ProviderBudgetRowDto,
  ProviderConfig,
  WireApi,
} from "@/lib/tauri";
import { externalOpen } from "@/lib/tauri";
import { cn } from "@/components/lib/utils";
import ModelPicker from "@/components/ModelPicker";
import { modelItemsFromCatalog } from "@/components/ModelPickerDialog";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import {
  SettingsBadge,
  SettingsDataRow,
  SettingsGroupCard,
  SettingsRow,
  closedSelectValue,
} from "./primitives";
import { Field, TextField } from "./controls";
import ProviderAuthSection from "./ProviderAuthSection";
import ExternalHarnessesPanel from "./ExternalHarnessesPanel";
import { MailAiSettingsCard } from "./MailAiSettingsCard";
import { FEATURED_PROVIDER_IDS, ProviderLogo } from "./providerLogos";

/** The props the Models section takes (every piece of state stays in `SettingsPage`). */
interface ProviderSectionProps {
  providersOnly?: boolean;
  settings: AppSettings | null;
  models: ModelDto[];
  /** The known-providers catalog (ADR 0024; `[]` = not loaded / failed). */
  knownProviders: KnownProvider[];
  /** A preference write (immediate save) — the Model defaults card's controls. */
  onSave: (patch: Partial<AppSettings>) => void;
  /**
   * The union of the `listModels` results' advertised thinking levels (the
   * Default thinking level select's options, deduped in first-seen order).
   */
  thinkingLevelUnion: string[];
  /** A stored default level the union no longer advertises (`null` = none). */
  storedLevelOutsideUnion: string | null;
  /** A provider field commit (immediate save + re-run its discovery). */
  onCommitField: (index: number, patch: Partial<ProviderConfig>) => void;

  /**
   * The spend/budget rows by PROVIDER id (the LiteLLM suite, #132). The page
   * fetches the whole ledger in ONE bulk `getProviderBudget()` at mount and maps
   * it by `providerId`; a missing entry means not fetched / fetch failed / no
   * rows, and the row renders NOTHING (never `$0.00`).
   */
  budgets: Record<string, ProviderBudgetRowDto[] | undefined>;
  onRefresh: (id: string) => Promise<void>;
  onRemove: (id: string) => void;
  onAdd: (template?: {
    name?: string;
    baseUrl?: string;
    api?: WireApi;
    keyUrl?: string;
  }) => void;
  /** The native harness's tool names (the enabled-tools chip list). */
  tools?: string[];
  /** Toggle one tool in the enabled-tools list (immediate save). */
  onToggleTool?: (name: string) => void;
}
/** The endpoint APIs a provider row can speak (ADR 0024 + 0026: the wire the harness speaks, or a discovery mode — `litellm` routes discovery to `GET /model/info` on the openai-completions wire). */
const API_VALUES: WireApi[] = [
  "openai-completions",
  "anthropic-messages",
  "openai-responses",
  "litellm",
];

/** The api's human label (the provider row's `api` select + the picker's option labels). */
const API_LABELS: Record<WireApi, string> = {
  "anthropic-messages": "Anthropic",
  "openai-responses": "OpenAI Responses",
  litellm: "LiteLLM",
  "openai-completions": "OpenAI-compatible",
};

function apiLabel(api: WireApi): string {
  return API_LABELS[api];
}

/**
 * The auth modes the provider row offers (the LiteLLM suite, #125–#132). The
 * CLOSED vocabulary of `ProviderAuthMode` — the Rust field is a `String` with a
 * serde default and validates at USE, so an unreadable stored value renders the
 * default through `closedSelectValue` and is never written back.
 */
const AUTH_MODE_VALUES: ProviderAuthMode[] = [
  "api_key",
  "oauth",
  "oidc",
  "gcloud_adc",
];

/**
 * The mode's human label (the auth-mode select's item text).
 *
 * `api_key` reads "API key (default)" rather than the bare "API key" for a
 * reason that is load-bearing, not cosmetic: Radix renders the SELECTED item's
 * text inside the trigger, and the row already carries an "API key" field label
 * (the key `TextField`). A bare label would give the Models section two
 * elements reading "API key" and break `getByText("API key")` — the pin in
 * `SettingsPage.test.tsx` that proves the key field is visible, not clipped. The
 * suffix also says something true: it is the mode a pre-feature file parses to.
 */
const AUTH_MODE_LABELS: Record<ProviderAuthMode, string> = {
  api_key: "API key (default)",
  oauth: "OAuth",
  oidc: "OIDC",
  gcloud_adc: "Google ADC",
};
/**
 * One provider row: a labeled field grid (Name / Base URL / API key
 * (masked, an eye toggle) / the discovery status + a refresh + a remove;
 * a third row: the wire `api` select + the `authMode` select) — the
 * `SettingsRow`'s label+control shape can't host three text fields (they
 * overflow the fixed 280px control column and get clipped by the card's
 * `overflow-hidden`), so the row is a full-width `border-t` block (the
 * `SettingsRow`'s `px-4 py-3` / `first:border-t-0` pattern).
 *
 * The grid's last child is the full-width `ProviderAuthSection` (the sign-in /
 * device-flow / paste-token / headers / insecure-HTTP / oidc / spend surface) —
 * a grid child with `sm:col-span-2`, NOT a row, so the `.border-t` count the
 * page's tests locate rows by stays exactly one per provider.
 */
function ProviderRow({
  provider,
  modelCount,
  budget,
  onCommitField,
  onRefresh,
  onRemove,
}: {
  provider: ProviderConfig;
  modelCount: number;
  /** THIS provider's budget rows (`undefined` = none / not fetched — renders nothing). */
  budget: ProviderBudgetRowDto[] | undefined;
  onCommitField: (patch: Partial<ProviderConfig>) => void;
  onRefresh: () => Promise<void>;
  onRemove: () => void;
}): ReactElement {
  const [showKey, setShowKey] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  // Captured once so the narrowing from `if (keyUrl)` carries into the click
  // handler, with no non-null assertion needed on `provider.keyUrl`.
  const keyUrl = provider.keyUrl;
  const refresh = async () => {
    if (refreshing) return;
    setRefreshing(true);
    try {
      await onRefresh();
    } finally {
      setRefreshing(false);
    }
  };
  // The discovery status: `{n} models` when the provider's models are
  // present in the catalog, `unreachable` when it has 0, `checking…`
  // while a refresh is in flight.
  const status = refreshing
    ? "checking…"
    : modelCount > 0
      ? `${modelCount} models`
      : "unreachable";
  return (
    <SettingsDataRow>
      <div className="grid grid-cols-1 gap-x-4 gap-y-3 sm:grid-cols-2">
        <Field label="Name">
          <TextField
            value={provider.name}
            placeholder="Provider name"
            ariaLabel="Provider name"
            className="w-full"
            onCommit={(name) => onCommitField({ name })}
          />
        </Field>
        <Field label="Base URL">
          <TextField
            value={provider.baseUrl}
            placeholder="https://example.com/v1"
            ariaLabel="Base URL"
            className="w-full"
            onCommit={(baseUrl) => onCommitField({ baseUrl })}
          />
        </Field>
        <Field label="API key">
          <div className="flex items-center gap-2">
            <div className="relative flex-1">
              <TextField
                value={provider.apiKey}
                placeholder="No key (local gateway)"
                ariaLabel="API key"
                type={showKey ? "text" : "password"}
                className="w-full pr-8"
                onCommit={(apiKey) => onCommitField({ apiKey })}
              />
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                aria-label={showKey ? "Hide API key" : "Show API key"}
                className="absolute top-1/2 right-1.5 -translate-y-1/2"
                onClick={() => setShowKey((v) => !v)}
              >
                {showKey ? <EyeOffIcon className="size-3.5" /> : <EyeIcon className="size-3.5" />}
              </Button>
            </div>
            {keyUrl ? (
              // An External open (ADR 0051), NOT a `_blank` target: this app
              // installs no `on_new_window` handler, so wry denies the
              // new-window request and the link is a dead control. No cwd is
              // passed — a `keyUrl` is always absolute (the known-provider
              // catalog stores absolute base URLs).
              <a
                href={keyUrl}
                className="text-ui-base text-foreground-subtle hover:underline"
                onClick={(e) => {
                  e.preventDefault();
                  void externalOpen(keyUrl);
                }}
              >
                Get key
              </a>
            ) : null}
          </div>
        </Field>
        <Field label="API">
          <Select
            // A stored `api` outside the wire list (a hand-edited file) leaves
            // BOTH consumers on the OpenAI-compatible wire — `WireApi::parse`
            // falls back to it for discovery and for `build_provider` — so that
            // is the label the trigger shows instead of going blank (Radix
            // renders no label for a value with no matching item). Nothing is
            // re-saved for being unreadable.
            value={closedSelectValue(provider.api, API_VALUES, "openai-completions")}
            onValueChange={(value) => onCommitField({ api: value as WireApi })}
          >
            <SelectTrigger aria-label="API" className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {API_VALUES.map((api) => (
                <SelectItem key={api} value={api}>
                  {apiLabel(api)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>
        <div className="flex items-center justify-end gap-2">
          <SettingsBadge>{status}</SettingsBadge>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label="Refresh models"
            onClick={() => void refresh()}
          >
            <RefreshCwIcon className="size-3.5" />
          </Button>
          <AlertDialog>
            <AlertDialogTrigger asChild>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                aria-label="Remove provider"
              >
                <TrashIcon className="size-3.5" />
              </Button>
            </AlertDialogTrigger>
            <AlertDialogContent>
              <AlertDialogHeader>
                <AlertDialogTitle>
                  Remove provider {provider.name || "Untitled"}?
                </AlertDialogTitle>
                <AlertDialogDescription>
                  Its {modelCount} models will no longer be selectable.
                  Existing sessions are unaffected.
                </AlertDialogDescription>
              </AlertDialogHeader>
              <AlertDialogFooter>
                <AlertDialogCancel>Cancel</AlertDialogCancel>
                <AlertDialogAction onClick={onRemove}>Remove</AlertDialogAction>
              </AlertDialogFooter>
            </AlertDialogContent>
          </AlertDialog>
        </div>
        <Field label="Auth mode">
          {/* The auth mode the LiteLLM suite reads at resolve time (#125). A
              stored value outside the list (a hand-edited file) renders the
              default — the Rust side is a `String` with a serde default and
              validates at USE, so nothing here may write a "correction". */}
          <Select
            value={closedSelectValue(
              provider.authMode,
              AUTH_MODE_VALUES,
              "api_key",
            )}
            onValueChange={(value) =>
              onCommitField({ authMode: value as ProviderAuthMode })
            }
          >
            <SelectTrigger aria-label="Auth mode" className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {AUTH_MODE_VALUES.map((mode) => (
                <SelectItem key={mode} value={mode}>
                  {AUTH_MODE_LABELS[mode]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </Field>
        {/* The per-provider auth surface (sign-in / device flow / paste token /
            headers / insecure-HTTP / oidc / the spend line). It is a GRID CHILD,
            not a row: the `sm:col-span-2` gives it the grid's full width and it
            carries NO `border-t` — the page's tests locate provider rows by
            `.border-t`, so a phantom border would break that signal. */}
        <ProviderAuthSection
          provider={provider}
          budget={budget}
          onCommitField={onCommitField}
          className="sm:col-span-2"
        />
      </div>
    </SettingsDataRow>
  );
}

/** The Models section: the Model defaults card, the provider rows, and the quick-add block. */
export default function ProviderSection({
  providersOnly = false,
  settings,
  models,
  knownProviders,
  onSave,
  thinkingLevelUnion,
  storedLevelOutsideUnion,
  onCommitField,
  budgets,
  onRefresh,
  onRemove,
  onAdd,
  tools = [],
  onToggleTool,
}: ProviderSectionProps): ReactElement | null {
  if (settings === null) return null;
  const addTemplate = (template: KnownProvider) =>
    onAdd({
      name: template.name,
      baseUrl: template.baseUrl,
      api: template.api,
      keyUrl: template.keyUrl,
    });
  const featured = FEATURED_PROVIDER_IDS.map((id) =>
    knownProviders.find((template) => template.id === id),
  ).filter((template): template is KnownProvider => template !== undefined);
  const others = knownProviders.filter(
    (template) => !(FEATURED_PROVIDER_IDS as readonly string[]).includes(template.id),
  );
  return (
    <div className="space-y-4">
      {/* Model defaults: the two preferences that pick the model new sessions
          start with. They were rows of General; they live here now because
          they are about models, and the Models section is where a user goes
          to choose one. */}
      {!providersOnly && <>
      <div data-testid="model-defaults-card">
        <SettingsGroupCard>
          <SettingsRow
            settingId="models.default-model"
            label="Default model"
            description="The model new sessions start with (the system default when unset)"
            control={
              <ModelPicker
                label="Default model"
                value={settings.defaultModel ?? ""}
                placeholder="System default"
                items={[
                  ...modelItemsFromCatalog(
                    models.map((model) => `${model.provider}/${model.id}`),
                    settings.providers,
                  ),
                  { value: "", name: "System default" },
                ]}
                onSelect={(value) =>
                  onSave({ defaultModel: value === "" ? null : value })
                }
              />
            }
          />
          <SettingsRow
            settingId="models.default-thinking"
            label="Default thinking level"
            description="The thinking level new sessions start with (the model's own default when unset)"
            control={
              <Select
                value={settings.defaultThinkingLevel ?? ""}
                onValueChange={(value) =>
                  onSave({ defaultThinkingLevel: value === "" ? null : value })
                }
              >
                <SelectTrigger aria-label="Default thinking level" className="w-48">
                  <SelectValue placeholder="Model default" />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="">Model default</SelectItem>
                  {thinkingLevelUnion.map((level) => (
                    <SelectItem key={level} value={level}>
                      {level}
                    </SelectItem>
                  ))}
                  {storedLevelOutsideUnion !== null && (
                    <SelectItem value={storedLevelOutsideUnion} disabled>
                      {storedLevelOutsideUnion}
                    </SelectItem>
                  )}
                </SelectContent>
              </Select>
            }
          />
          <SettingsRow
            settingId="models.session-naming-enabled"
            label="Name sessions automatically"
            description="A short model-written name for each session after its first exchange. A session keeps the name it already has — naming never overwrites one."
            control={
              <Switch
                checked={settings.sessionNamingEnabled}
                aria-label="Name sessions automatically"
                onCheckedChange={(checked) =>
                  onSave({ sessionNamingEnabled: checked })
                }
              />
            }
          />
          <SettingsRow
            settingId="models.session-naming-model"
            label="Session naming model"
            description="Model used to write session titles (the session's own model when unset)"
            control={
              <ModelPicker
                label="Session naming model"
                value={settings.sessionNamingModel ?? ""}
                placeholder="Session's own model"
                items={[
                  ...modelItemsFromCatalog(
                    models.map((model) => `${model.provider}/${model.id}`),
                    settings.providers,
                  ),
                  { value: "", name: "Session's own model" },
                ]}
                onSelect={(value) =>
                  onSave({ sessionNamingModel: value === "" ? null : value })
                }
              />
            }
          />
          {onToggleTool ? (
            <SettingsDataRow settingId="models.enabled-tools">
              <div className="m3-title-small-emph text-foreground">
                Enabled tools
              </div>
              <div className="mt-1 text-ui-sm leading-5 text-foreground-subtle">
                The tools new sessions start with — empty = all tools
              </div>
              {tools.length === 0 ? (
                <div className="mt-2.5 text-ui-sm text-foreground-subtlest">
                  Loading…
                </div>
              ) : (
                <div className="mt-3 flex flex-wrap gap-1.5">
                  {tools.map((name) => {
                    const checked = settings.enabledTools.includes(name);
                    return (
                      <label
                        key={name}
                        className={cn(
                          "m3-morph-toggle inline-flex h-7 cursor-pointer select-none items-center gap-1.5 rounded-[8px] border px-2.5 text-ui-sm transition-[background-color,color,border-color,border-radius] duration-150 focus-within:ring-2 focus-within:ring-ring/50",
                          checked
                            ? "border-transparent bg-m3-secondary-container font-medium text-m3-on-secondary-container"
                            : "border-m3-outline-variant bg-m3-surface-low text-foreground hover:bg-hover",
                        )}
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          aria-label={`Enable tool ${name}`}
                          onChange={() => onToggleTool(name)}
                          className="sr-only"
                        />
                        {checked ? <Check className="size-3.5 shrink-0" /> : null}
                        <span>{name}</span>
                      </label>
                    );
                  })}
                </div>
              )}
            </SettingsDataRow>
          ) : null}
        </SettingsGroupCard>
      </div>
      <MailAiSettingsCard
        models={models}
        providers={settings.providers}
        defaultModel={settings.defaultModel}
      />
      </>}
      <div data-setting-id="models.providers">
        <SettingsGroupCard>
          {settings.providers.length === 0 ? (
            <div className="px-4 py-3 text-ui-base text-foreground-subtle">
              No providers yet — add one to connect a model provider.
            </div>
          ) : (
            settings.providers.map((provider, index) => (
              <ProviderRow
                key={provider.id}
                provider={provider}
                modelCount={models.filter((m) => m.provider === provider.id).length}
                budget={budgets[provider.id]}
                onCommitField={(patch) => onCommitField(index, patch)}
                onRefresh={() => onRefresh(provider.id)}
                onRemove={() => onRemove(provider.id)}
              />
            ))
          )}
        </SettingsGroupCard>
      </div>
      {/* (ADR 0024) The quick-add block. Eight featured providers are one-click
          logo buttons; the other twelve catalog templates sit behind a "More
          providers…" select (value is always `""`, so it always shows its
          placeholder — picking an item appends the row and the control resets);
          and "Custom provider" appends a blank editable row. Clicking a button
          appends the pre-filled row at once, so there is no separate Add step. */}
      <div className="flex flex-wrap items-center gap-2">
        {featured.map((template) => (
          <Button
            key={template.id}
            variant="outline"
            aria-label={`Add ${template.name}`}
            onClick={() => addTemplate(template)}
            className="border-m3-outline-variant bg-m3-surface-low hover:bg-m3-secondary-container/70 hover:text-m3-on-secondary-container"
          >
            <ProviderLogo id={template.id} />
            {template.name}
          </Button>
        ))}
        <Select
          value=""
          onValueChange={(id) => {
            const template = others.find((t) => t.id === id);
            if (template) addTemplate(template);
          }}
        >
          <SelectTrigger aria-label="More providers" className="w-56 rounded-full">
            <SelectValue placeholder="More providers…" />
          </SelectTrigger>
          <SelectContent>
            {others.map((template) => (
              <SelectItem key={template.id} value={template.id}>
                {`${template.name} — ${apiLabel(template.api)}`}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button variant="tonal" onClick={() => onAdd()}>
          Custom provider
        </Button>
      </div>

      <ExternalHarnessesPanel
        settings={settings}
        models={models}
        onSave={onSave}
        onRefresh={onRefresh}
      />
    </div>
  );
}

