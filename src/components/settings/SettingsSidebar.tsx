import {
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import type { KeyboardEvent, ReactElement } from "react";
import {
  BellIcon,
  BookOpenIcon,
  CpuIcon,
  DownloadIcon,
  GlobeIcon,
  KeyboardIcon,
  MailIcon,
  PaletteIcon,
  PenLineIcon,
  SearchIcon,
  ServerIcon,
  Settings2Icon,
  ShieldCheckIcon,
  SparklesIcon,
  XIcon,
} from "lucide-react";

import { MutedCaption } from "@/components/MutedCaption";
import { Input } from "@/components/ui/input";
import { cn } from "@/components/lib/utils";
import {
  getUpdatePending,
  subscribe as subscribeUpdateStore,
} from "@/lib/updateStore";
import { SettingsSidebarButton } from "./primitives";
import { searchSettings, type SettingsIndexEntry } from "./settingsIndex";

/**
 * The mail-first Settings section discriminator, ordered into four groups:
 * Mail → Safety → AI & Tools → System.
 */
export type SettingsSection =
  | "general"
  | "accounts"
  | "appearance"
  | "reading"
  | "composing"
  | "notifications"
  | "smart-views"
  | "privacy"
  | "shortcuts"
  | "models"
  | "mcp"
  | "web-search"
  | "updates";

const SETTINGS_SECTION_IDS: ReadonlySet<string> = new Set<SettingsSection>([
  "general",
  "accounts",
  "appearance",
  "reading",
  "composing",
  "notifications",
  "smart-views",
  "privacy",
  "shortcuts",
  "models",
  "mcp",
  "web-search",
  "updates",
]);

export function isSettingsSection(value: string): value is SettingsSection {
  return SETTINGS_SECTION_IDS.has(value);
}

/**
 * Resolve an incoming section slug (for example from `pendingSettingsSection`)
 * to a live `SettingsSection`. Maps legacy `"email"` requests to `"accounts"`.
 */
export function resolveSettingsSection(value: string): SettingsSection | null {
  if (value === "email") return "accounts";
  return isSettingsSection(value) ? value : null;
}

export interface SidebarGroup {
  label: string;
  items: readonly {
    id: SettingsSection;
    label: string;
    icon: typeof Settings2Icon;
  }[];
}

export const SIDEBAR_GROUPS: readonly SidebarGroup[] = [
  {
    label: "Mail",
    items: [
      { id: "general", label: "General", icon: Settings2Icon },
      { id: "accounts", label: "Accounts", icon: MailIcon },
      { id: "appearance", label: "Appearance", icon: PaletteIcon },
      { id: "reading", label: "Reading", icon: BookOpenIcon },
      { id: "composing", label: "Composing", icon: PenLineIcon },
      { id: "notifications", label: "Notifications", icon: BellIcon },
      { id: "smart-views", label: "Rules & Smart Views", icon: SparklesIcon },
    ],
  },
  {
    label: "Safety",
    items: [
      { id: "privacy", label: "Privacy & Safety", icon: ShieldCheckIcon },
      { id: "shortcuts", label: "Shortcuts", icon: KeyboardIcon },
    ],
  },
  {
    label: "AI & Tools",
    items: [
      { id: "models", label: "Models", icon: CpuIcon },
      { id: "mcp", label: "MCP", icon: ServerIcon },
      { id: "web-search", label: "Web search", icon: GlobeIcon },
    ],
  },
  {
    label: "System",
    items: [{ id: "updates", label: "Updates", icon: DownloadIcon }],
  },
];

export interface SettingsSidebarProps {
  section: SettingsSection;
  onSelectSection: (section: SettingsSection) => void;
  /** Platform string (`"linux"`, `"macos"`, `"windows"`, or `null`) for filtering
   *  platform-specific search hits. */
  platform?: string | null;
  /** Called when a user selects a search hit to jump to its section and highlight it. */
  onJumpToSetting?: (section: SettingsSection, settingId: string) => void;
}

/**
 * The Settings navigation rail — mounted inside `LeftSidebarShell` (embedded)
 * or `MenuPanel` (standalone) with a pinned live Settings Search input.
 */
export default function SettingsSidebar({
  section,
  onSelectSection,
  platform = null,
  onJumpToSetting,
}: SettingsSidebarProps): ReactElement {
  // The Updates entry's dot (ADR 0121): reads the shared store directly so it
  // stays in sync with the Settings button indicator regardless of host.
  const updatePending = useSyncExternalStore(
    subscribeUpdateStore,
    getUpdatePending,
  );

  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);
  const searchRef = useRef<HTMLInputElement | null>(null);
  const listboxId = useId();

  const isSearching = query.trim().length > 0;
  const hits = useMemo(
    () => searchSettings(query, { platform }),
    [query, platform],
  );

  // Clamp activeIndex whenever hits shrink.
  const clampedActiveIndex =
    hits.length === 0 ? 0 : Math.min(activeIndex, hits.length - 1);

  // ⌘F / Ctrl+F focuses the settings search input while SettingsSidebar is mounted.
  useEffect(() => {
    const onKeyDown = (event: globalThis.KeyboardEvent) => {
      if (
        (event.metaKey || event.ctrlKey) &&
        !event.altKey &&
        event.key.toLowerCase() === "f"
      ) {
        event.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const jumpTo = (hit: SettingsIndexEntry) => {
    if (onJumpToSetting) {
      onJumpToSetting(hit.section, hit.id);
    } else {
      onSelectSection(hit.section);
    }
    setQuery("");
    setActiveIndex(0);
  };

  const handleSearchKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Escape") {
      if (query.length > 0) {
        event.preventDefault();
        setQuery("");
        setActiveIndex(0);
      }
      return;
    }
    if (!isSearching || hits.length === 0) return;

    if (event.key === "ArrowDown") {
      event.preventDefault();
      setActiveIndex((idx) => (idx + 1) % hits.length);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActiveIndex((idx) => (idx - 1 + hits.length) % hits.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      const target = hits[clampedActiveIndex];
      if (target) jumpTo(target);
    }
  };

  const activeHit =
    isSearching && hits.length > 0 ? hits[clampedActiveIndex] : undefined;

  return (
    <nav
      data-testid="settings-sidebar"
      aria-label="Settings sections"
      className="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden px-2.5 py-2.5"
    >
      <div className="relative shrink-0">
        <SearchIcon
          aria-hidden="true"
          className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-foreground-subtlest"
        />
        <Input
          ref={searchRef}
          type="search"
          role="combobox"
          aria-label="Search settings"
          aria-expanded={isSearching}
          aria-controls={isSearching ? listboxId : undefined}
          aria-activedescendant={
            activeHit ? `${listboxId}-${activeHit.id}` : undefined
          }
          aria-autocomplete="list"
          placeholder="Search settings…"
          value={query}
          onChange={(event) => {
            setQuery(event.currentTarget.value);
            setActiveIndex(0);
          }}
          onKeyDown={handleSearchKeyDown}
          className="h-8 rounded-full pl-8 pr-7 text-ui-sm"
        />
        {query.length > 0 ? (
          <button
            type="button"
            aria-label="Clear search"
            onClick={() => {
              setQuery("");
              setActiveIndex(0);
              searchRef.current?.focus();
            }}
            className="absolute top-1/2 right-2 flex size-4 -translate-y-1/2 items-center justify-center rounded-full text-foreground-subtle hover:text-foreground"
          >
            <XIcon className="size-3" />
          </button>
        ) : null}
      </div>

      {isSearching ? (
        <div
          id={listboxId}
          role="listbox"
          aria-label="Matching settings"
          className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto"
        >
          {hits.length === 0 ? (
            <MutedCaption as="p" className="px-3 py-2">
              No settings match “{query.trim()}”.
            </MutedCaption>
          ) : (
            hits.map((hit, idx) => {
              const isActive = idx === clampedActiveIndex;
              return (
                <button
                  key={hit.id}
                  id={`${listboxId}-${hit.id}`}
                  type="button"
                  role="option"
                  aria-selected={isActive}
                  onMouseEnter={() => setActiveIndex(idx)}
                  onClick={() => jumpTo(hit)}
                  className={cn(
                    "flex w-full flex-col gap-0.5 rounded-xl px-3 py-2 text-left transition-colors duration-100",
                    isActive
                      ? "bg-m3-secondary-container text-m3-on-secondary-container"
                      : "text-foreground hover:bg-surface-hover",
                  )}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="truncate text-ui-sm font-medium">
                      {hit.label}
                    </span>
                    <span
                      className={cn(
                        "shrink-0 text-[11px]",
                        isActive
                          ? "text-m3-on-secondary-container/80"
                          : "text-foreground-subtlest",
                      )}
                    >
                      {hit.sectionLabel}
                    </span>
                  </div>
                  <span
                    className={cn(
                      "line-clamp-1 text-[11px]",
                      isActive
                        ? "text-m3-on-secondary-container/80"
                        : "text-foreground-subtle",
                    )}
                  >
                    {hit.description}
                  </span>
                </button>
              );
            })
          )}
        </div>
      ) : (
        <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto">
          {SIDEBAR_GROUPS.map((group) => (
            <div key={group.label} className="flex flex-col gap-0.5">
              <MutedCaption className="px-3.5 pb-1 text-[11px] font-semibold uppercase tracking-wider text-foreground-subtlest">
                {group.label}
              </MutedCaption>
              {group.items.map((item) => (
                <SettingsSidebarButton
                  key={item.id}
                  icon={item.icon}
                  label={item.label}
                  active={section === item.id}
                  indicator={item.id === "updates" ? updatePending : false}
                  onClick={() => onSelectSection(item.id)}
                />
              ))}
            </div>
          ))}
        </div>
      )}
    </nav>
  );
}
