import type { ReactElement } from "react";

import { SettingsDataRow, SettingsGroupCard } from "./primitives";

interface ShortcutItem {
  keys: readonly string[];
  label: string;
}

interface ShortcutGroup {
  id: string;
  title: string;
  description: string;
  items: readonly ShortcutItem[];
}

const SHORTCUT_GROUPS: readonly ShortcutGroup[] = [
  {
    id: "shortcuts.mail-triage",
    title: "Mail triage",
    description: "Navigate and act on conversations from the keyboard.",
    items: [
      { keys: ["j", "k"], label: "Next / previous conversation" },
      { keys: ["e"], label: "Archive / restore / Not junk (context-sensitive)" },
      { keys: ["h"], label: "Snooze conversation" },
      { keys: ["s"], label: "Star / unstar conversation" },
      { keys: ["n", "u"], label: "Report as junk / Not junk" },
      { keys: ["r"], label: "Reply to conversation" },
      { keys: ["c"], label: "Compose new email" },
      { keys: ["/"], label: "Focus mail search" },
      { keys: ["z", "⌘Z"], label: "Undo last triage action" },
    ],
  },
  {
    id: "shortcuts.composer",
    title: "Composer",
    description: "Shortcuts available while drafting a message.",
    items: [
      { keys: ["⌘Enter"], label: "Queue message for sending" },
      { keys: ["⌘J"], label: "Toggle Mail Assistant" },
    ],
  },
  {
    id: "shortcuts.app",
    title: "App",
    description: "Shortcuts available across Fulcrum.",
    items: [
      { keys: ["⌘J"], label: "Toggle Mail Assistant" },
      { keys: ["⌘F"], label: "Search settings (when in Settings)" },
    ],
  },
];

export default function ShortcutsSection(): ReactElement {
  return (
    <div className="space-y-4">
      {SHORTCUT_GROUPS.map((group) => (
        <div key={group.id} data-setting-id={group.id}>
          <SettingsGroupCard>
            <div className="border-b border-border px-5 py-3.5">
              <div className="m3-title-small-emph text-foreground">
                {group.title}
              </div>
              <div className="mt-1 text-ui-sm leading-5 text-foreground-subtle">
                {group.description}
              </div>
            </div>
            {group.items.map((item) => (
              <SettingsDataRow key={item.label}>
                <div className="flex items-center justify-between gap-4">
                  <span className="text-ui-base text-foreground">
                    {item.label}
                  </span>
                  <div className="flex shrink-0 items-center gap-1.5">
                    {item.keys.map((key) => (
                      <kbd
                        key={key}
                        className="rounded-md border border-border bg-surface px-2 py-0.5 font-mono text-ui-xs font-medium text-foreground-subtle"
                      >
                        {key}
                      </kbd>
                    ))}
                  </div>
                </div>
              </SettingsDataRow>
            ))}
          </SettingsGroupCard>
        </div>
      ))}
    </div>
  );
}
