import { useSyncExternalStore } from "react";
import type { ReactElement } from "react";
import {
  BotIcon,
  Code2Icon,
  CpuIcon,
  DownloadIcon,
  FolderXIcon,
  GlobeIcon,
  MailIcon,
  PaletteIcon,
  ServerIcon,
  Settings2Icon,
  WandSparklesIcon,
} from "lucide-react";

import { MutedCaption } from "@/components/MutedCaption";
import {
  getUpdatePending,
  subscribe as subscribeUpdateStore,
} from "@/lib/updateStore";
import { SettingsSidebarButton } from "./primitives";

/**
 * The Settings section discriminator, ordered into four logical groups:
 * App basics → AI & Tools → Modes & Access → System.
 *
 * `"sessions"` is the short slug; its rendered label is `"Detached sessions"`
 * so it never collides with the Spaces sidebar's `"Sessions"` header.
 */
export type SettingsSection =
  | "general"
  | "appearance"
  | "models"
  | "agents"
  | "skills"
  | "mcp"
  | "web-search"
  | "permissions"
  | "email"
  | "sessions"
  | "updates";

const SETTINGS_SECTION_IDS: ReadonlySet<string> = new Set<SettingsSection>([
  "general",
  "appearance",
  "models",
  "agents",
  "skills",
  "mcp",
  "web-search",
  "permissions",
  "email",
  "sessions",
  "updates",
]);

export function isSettingsSection(value: string): value is SettingsSection {
  return SETTINGS_SECTION_IDS.has(value);
}

interface SidebarGroup {
  label: string;
  items: readonly {
    id: SettingsSection;
    label: string;
    icon: typeof Settings2Icon;
  }[];
}

const SIDEBAR_GROUPS: readonly SidebarGroup[] = [
  {
    label: "App",
    items: [
      { id: "general", label: "General", icon: Settings2Icon },
      { id: "appearance", label: "Appearance", icon: PaletteIcon },
    ],
  },
  {
    label: "AI & Tools",
    items: [
      { id: "models", label: "Models", icon: CpuIcon },
      { id: "agents", label: "Agents", icon: BotIcon },
      { id: "skills", label: "Skills", icon: WandSparklesIcon },
      { id: "mcp", label: "MCP", icon: ServerIcon },
      { id: "web-search", label: "Web search", icon: GlobeIcon },
    ],
  },
  {
    label: "Access",
    items: [
      { id: "permissions", label: "Permissions", icon: Code2Icon },
      { id: "email", label: "Email", icon: MailIcon },
    ],
  },
  {
    label: "System",
    items: [
      { id: "sessions", label: "Detached sessions", icon: FolderXIcon },
      { id: "updates", label: "Updates", icon: DownloadIcon },
    ],
  },
];

export interface SettingsSidebarProps {
  section: SettingsSection;
  onSelectSection: (section: SettingsSection) => void;
}

/**
 * The Settings navigation rail — mounted inside `LeftSidebarShell` under the
 * `ModeSwitcher` (matching `SpacesList`, `MailSidebar`, and `ChatSidebar`) so
 * opening Settings never renders two sidebars side by side.
 */
export default function SettingsSidebar({
  section,
  onSelectSection,
}: SettingsSidebarProps): ReactElement {
  // The Updates entry's dot (ADR 0121): reads the shared store directly so it
  // stays in sync with the Settings button indicator regardless of host.
  const updatePending = useSyncExternalStore(
    subscribeUpdateStore,
    getUpdatePending,
  );

  return (
    <nav
      data-testid="settings-sidebar"
      aria-label="Settings sections"
      className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-2.5 py-2.5"
    >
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
    </nav>
  );
}
