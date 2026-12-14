import { useCallback, useState, type ReactElement } from "react";
import { SearchIcon, TrashIcon } from "lucide-react";
import type {
  AgentOverride,
  AgentOverrides,
  AppSettings,
  ModelDto,
} from "@/lib/tauri";
import { foldAscii, orphanedOverrides, withOverride } from "@/lib/agentOverrides";
import { clearAgentCatalogCache, useAgentCatalog } from "@/hooks/useAgentCatalog";
import { useAgentOverridesWrites } from "@/hooks/useAgentOverridesWrites";
import { MutedCaption } from "@/components/MutedCaption";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { SettingsDataRow, SettingsGroupCard } from "./primitives";
import { AgentCard } from "./AgentCard";
import GitRemotesCard from "./GitRemotesCard";

interface AgentsSectionProps {
  settings: AppSettings | null;
  models: ModelDto[];
  tools: string[];
  thinkingLevelUnion: string[];
}

interface AgentsCatalogBodyProps {
  settings: AppSettings;
  models: ModelDto[];
  tools: string[];
  thinkingLevelUnion: string[];
}

/**
 * Inner discovered-agents catalog — keyed by `catalogEpoch` in `AgentsSection`
 * so installing, updating, or removing a Git remote clears the cache and
 * immediately re-reads freshly synced agent definitions from `~/.agents/agents/`.
 */
function AgentsCatalogBody({
  settings,
  models,
  tools,
  thinkingLevelUnion,
}: AgentsCatalogBodyProps): ReactElement {
  // `null` = the USER-LEVEL catalog. With no selected Space there is no
  // project-scoped agent directory to read, and `listAgentDefinitionsForSpace(null)`
  // is exactly the command case for "user level only".
  const rows = useAgentCatalog(null);
  const { patchAgentOverrides } = useAgentOverridesWrites();
  const [query, setQuery] = useState("");

  const needle = query.trim().toLowerCase();
  const filtered =
    needle === ""
      ? rows
      : rows.filter(
          (r) =>
            r.name.toLowerCase().includes(needle) ||
            r.description.toLowerCase().includes(needle),
        );

  // THERE ARE NO ORPHANED OVERRIDES TO HIDE ANY MORE. An override is "orphaned"
  // when it names an agent the discovered catalog does not have, and the catalog
  // was read per Space — a Space-scoped read could name agents the user-level one
  // does not, so the section HID the list rather than show a false stale warning.
  // With no selected Space the read IS the user-level one, so `orphanedOverrides`
  // has no false-positive hazard left and the list is computed for real.
  const orphans = orphanedOverrides(settings.agentOverrides, rows);

  const enabledTools =
    settings.enabledTools.length === 0 ? null : settings.enabledTools;

  const handlePatch = (
    name: string,
    field: keyof AgentOverride,
    value: string | string[] | undefined,
  ) => {
    void patchAgentOverrides(
      withOverride(settings.agentOverrides, name, field, value),
    );
  };

  const handleReset = (name: string) => {
    const folded = foldAscii(name);
    const next: AgentOverrides = {};
    for (const [key, entry] of Object.entries(settings.agentOverrides)) {
      if (foldAscii(key) !== folded) {
        next[key] = entry;
      }
    }
    void patchAgentOverrides(next);
  };

  const handleRemoveOrphan = (name: string) => {
    const next: AgentOverrides = { ...settings.agentOverrides };
    delete next[name];
    void patchAgentOverrides(next);
  };

  return (
    <>
      <SettingsGroupCard>
        <SettingsDataRow>
          <div className="flex flex-col gap-3">
            <div className="flex flex-wrap items-start justify-between gap-2">
              <div className="min-w-0">
                <div className="text-ui-base font-medium text-foreground">
                  Agents
                </div>
                <div className="mt-1 text-ui-base leading-6 text-foreground-subtle">
                  Override the model, thinking level, or tool list for any
                  discovered agent definition. Unset fields inherit from the
                  definition file or active session.
                </div>
              </div>
              {rows.length > 0 ? (
                <span className="shrink-0 rounded-full bg-surface px-2.5 py-1 text-ui-xs font-medium text-foreground-subtle">
                  {filtered.length === rows.length
                    ? `${rows.length} ${rows.length === 1 ? "agent" : "agents"}`
                    : `${filtered.length} of ${rows.length}`}
                </span>
              ) : null}
            </div>
            <div className="flex flex-wrap items-center gap-3">
              <div className="relative min-w-0 flex-1">
                <SearchIcon
                  className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-foreground-subtle"
                  aria-hidden="true"
                />
                <Input
                  type="search"
                  value={query}
                  onChange={(e) => setQuery(e.currentTarget.value)}
                  placeholder="Search agents…"
                  aria-label="Search agents"
                  className="pl-8"
                />
              </div>
            </div>
          </div>
        </SettingsDataRow>
      </SettingsGroupCard>

      {filtered.length === 0 ? (
        <SettingsGroupCard>
          <SettingsDataRow className="py-6 text-center">
            <p className="text-ui-sm text-foreground-subtle">
              {rows.length === 0
                ? "No Agent definitions found."
                : `No agents match "${query}".`}
            </p>
          </SettingsDataRow>
        </SettingsGroupCard>
      ) : (
        <div className="flex flex-col gap-3">
          {filtered.map((row) => {
            const stored = Object.entries(settings.agentOverrides).find(
              ([key]) => foldAscii(key) === foldAscii(row.name),
            )?.[1];
            return (
              <AgentCard
                key={row.path}
                row={row}
                needle={needle}
                stored={stored}
                models={models}
                providers={settings.providers}
                thinkingLevelUnion={thinkingLevelUnion}
                tools={tools}
                enabledTools={enabledTools}
                onPatch={handlePatch}
                onReset={handleReset}
              />
            );
          })}
        </div>
      )}

      {orphans.length > 0 ? (
        <SettingsGroupCard>
          <SettingsDataRow>
            <div className="flex flex-col gap-2">
              <div className="text-ui-sm font-medium text-foreground">
                Stale overrides
              </div>
              <MutedCaption as="p">
                These overrides no longer match a discovered agent definition.
              </MutedCaption>
              <div className="mt-1 flex flex-col gap-1">
                {orphans.map((name) => (
                  <div
                    key={name}
                    className="flex min-w-0 items-center justify-between gap-2 rounded-lg bg-surface px-3 py-1.5 text-ui-sm"
                  >
                    <span className="min-w-0 flex-1 truncate font-medium text-foreground-subtle">
                      {name}
                    </span>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      aria-label={`Remove ${name} override`}
                      onClick={() => handleRemoveOrphan(name)}
                    >
                      <TrashIcon className="size-3.5" />
                    </Button>
                  </div>
                ))}
              </div>
            </div>
          </SettingsDataRow>
        </SettingsGroupCard>
      ) : null}
    </>
  );
}

/**
 * The Settings → Agents section: install/update agent packs from Git remotes,
 * and override the Model, Thinking, and Tool list for every discovered Agent
 * definition (project + global for the active Space, or global-only when no
 * Space is open).
 */
export default function AgentsSection({
  settings,
  models,
  tools,
  thinkingLevelUnion,
}: AgentsSectionProps): ReactElement | null {
  const [catalogEpoch, setCatalogEpoch] = useState(0);

  const handleRemotesMutated = useCallback(() => {
    clearAgentCatalogCache();
    setCatalogEpoch((epoch) => epoch + 1);
  }, []);

  if (settings === null) return null;

  return (
    <div className="flex flex-col gap-4">
      <GitRemotesCard mode="agents" onMutated={handleRemotesMutated} />
      <AgentsCatalogBody
        key={catalogEpoch}
        settings={settings}
        models={models}
        tools={tools}
        thinkingLevelUnion={thinkingLevelUnion}
      />
    </div>
  );
}
