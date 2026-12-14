import { useCallback, useEffect, useState, type ReactElement } from "react";
import { SearchIcon } from "lucide-react";
import { listSkills, type SkillInfo } from "@/lib/tauri";
import { Input } from "@/components/ui/input";
import { MutedCaption } from "@/components/MutedCaption";
import {
  SettingsBadge,
  SettingsDataRow,
  SettingsGroupCard,
} from "./primitives";
import GitRemotesCard from "./GitRemotesCard";

/**
 * The Settings → Skills section: install, update, and remove Git-hosted skill
 * repositories synced into `~/.agents/skills/` (and optional agents into
 * `~/.agents/agents/`), plus a live searchable catalog of discovered skills.
 */
export default function SkillsSection(): ReactElement {
  const [skills, setSkills] = useState<SkillInfo[]>([]);
  const [query, setQuery] = useState("");

  const refreshSkillsCatalog = useCallback(async () => {
    try {
      const next = await listSkills(null);
      setSkills(next);
    } catch {
      // Discovery is total; degrade silently in non-webview environments.
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    listSkills(null)
      .catch(() => [] as SkillInfo[])
      .then((skillList) => {
        if (cancelled) return;
        setSkills(skillList);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const needle = query.trim().toLowerCase();
  const filteredSkills =
    needle === ""
      ? skills
      : skills.filter(
          (skill) =>
            skill.name.toLowerCase().includes(needle) ||
            skill.description.toLowerCase().includes(needle),
        );

  return (
    <div className="flex flex-col gap-4" data-testid="skills-section">
      <GitRemotesCard mode="skills" onMutated={refreshSkillsCatalog} />

      {/* Discovered skills catalog */}
      <SettingsGroupCard>
        <SettingsDataRow>
          <div className="flex flex-col gap-3">
            <div className="flex flex-wrap items-start justify-between gap-2">
              <div>
                <div className="text-ui-base font-medium text-foreground">
                  Discovered skills
                </div>
                <MutedCaption as="p" className="mt-0.5">
                  Showing user-level skills from ~/.agents/skills/ and
                  ~/.pi/agent/skills/.
                </MutedCaption>
              </div>
              {skills.length > 0 && (
                <SettingsBadge>
                  {filteredSkills.length === skills.length
                    ? `${skills.length} ${skills.length === 1 ? "skill" : "skills"}`
                    : `${filteredSkills.length} of ${skills.length}`}
                </SettingsBadge>
              )}
            </div>

            <div className="relative">
              <SearchIcon
                className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-foreground-subtle"
                aria-hidden="true"
              />
              <Input
                type="search"
                value={query}
                onChange={(e) => setQuery(e.currentTarget.value)}
                placeholder="Search skills…"
                aria-label="Search skills"
                className="pl-8"
              />
            </div>
          </div>
        </SettingsDataRow>

        {filteredSkills.length === 0 ? (
          <SettingsDataRow className="py-5 text-center">
            <span className="text-ui-sm text-foreground-subtle">
              {skills.length === 0
                ? "No skills discovered yet. Install a Git remote above to get started."
                : `No skills match "${query}".`}
            </span>
          </SettingsDataRow>
        ) : (
          filteredSkills.map((skill) => (
            <SettingsDataRow key={skill.path}>
              <div className="flex items-start justify-between gap-3">
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-mono text-ui-sm font-medium text-foreground">
                      ${skill.name}
                    </span>
                    <SettingsBadge>{skill.scope}</SettingsBadge>
                  </div>
                  {skill.description && (
                    <p className="mt-1 text-ui-sm leading-5 text-foreground-subtle">
                      {skill.description}
                    </p>
                  )}
                </div>
              </div>
            </SettingsDataRow>
          ))
        )}
      </SettingsGroupCard>
    </div>
  );
}
