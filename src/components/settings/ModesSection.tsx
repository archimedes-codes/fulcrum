import type { ReactElement } from "react";
import { ArrowDown, ArrowUp, Code2, Mail, MessageSquare } from "lucide-react";
import type { AppSettings } from "@/lib/tauri";
import {
  effectiveModeOrder,
  modeForLaunch,
  type AppMode,
} from "@/store/appMode";
import { MutedCaption } from "@/components/MutedCaption";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import {
  SettingsBadge,
  SettingsDataRow,
  SettingsGroupCard,
} from "./primitives";

export interface ModesSectionProps {
  settings: AppSettings | null;
  onSave: (patch: Partial<AppSettings>) => void;
}

interface ModeMeta {
  label: string;
  description: string;
  switchLabel: string;
  icon: typeof Code2;
}

const MODE_META: Record<AppMode, ModeMeta> = {
  spaces: {
    label: "Spaces",
    description:
      "Coding workspaces, tasks, workflows, and sessions. Always enabled as the fallback mode.",
    switchLabel: "Spaces mode always enabled",
    icon: Code2,
  },
  mail: {
    label: "Mail",
    description:
      "Fastmail inbox, threads, and AI triage. Turning this off only hides the button — accounts, messages, and settings stay untouched.",
    switchLabel: "Show Mail in the mode switcher",
    icon: Mail,
  },
  chat: {
    label: "Chat",
    description:
      "Conversational assistant with configurable tools and permissions. On by default; turning this off only hides the button — chats stay untouched.",
    switchLabel: "Show Chat in the mode switcher",
    icon: MessageSquare,
  },
};

/**
 * Settings → Modes: enable/disable optional workspace modes and reorder their
 * left-to-right order in the mode switcher. The topmost enabled mode opens
 * first at launch and sits leftmost in the switcher; Settings always stays on
 * the right.
 */
export default function ModesSection({
  settings,
  onSave,
}: ModesSectionProps): ReactElement | null {
  if (settings === null) return null;

  const order = effectiveModeOrder(settings.modeOrder, settings.primaryMode);
  const launchMode = modeForLaunch(
    settings.primaryMode,
    settings.mailModeEnabled,
    settings.chatEnabled,
    settings.modeOrder,
  );

  const move = (index: number, delta: -1 | 1) => {
    const target = index + delta;
    if (target < 0 || target >= order.length) return;
    const next = [...order];
    const [moved] = next.splice(index, 1);
    next.splice(target, 0, moved);
    onSave({ modeOrder: next, primaryMode: next[0] });
  };

  return (
    <div className="space-y-3">
      <div data-testid="modes-order-card">
        <SettingsGroupCard>
          <SettingsDataRow>
            <div className="text-ui-base font-medium text-foreground">
              Workspace modes
            </div>
            <MutedCaption as="p" className="mt-1">
              Enable or hide optional modes and arrange their order in the mode
              switcher. The topmost enabled mode opens first when Fulcrum
              launches. Settings always stays on the right.
            </MutedCaption>
          </SettingsDataRow>
          {order.map((modeKey, index) => {
            const meta = MODE_META[modeKey];
            const Icon = meta.icon;
            const enabled =
              modeKey === "mail"
                ? settings.mailModeEnabled
                : modeKey === "chat"
                  ? settings.chatEnabled
                  : true;
            const isLaunch = modeKey === launchMode;

            return (
              <SettingsDataRow key={modeKey}>
                <div
                  data-testid={`mode-row-${modeKey}`}
                  className="flex items-center justify-between gap-4"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2 text-ui-base font-medium text-foreground">
                      <Icon className="size-4 shrink-0 text-foreground-subtle" />
                      <span>{meta.label}</span>
                      {isLaunch && (
                        <SettingsBadge>Primary</SettingsBadge>
                      )}
                      {!enabled && (
                        <SettingsBadge>Hidden</SettingsBadge>
                      )}
                    </div>
                    <div className="mt-1 text-ui-base leading-6 text-foreground-subtle">
                      {meta.description}
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      aria-label={`Move ${meta.label} up`}
                      title={`Move ${meta.label} up`}
                      disabled={index === 0}
                      onClick={() => move(index, -1)}
                    >
                      <ArrowUp className="size-3.5" />
                    </Button>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      aria-label={`Move ${meta.label} down`}
                      title={`Move ${meta.label} down`}
                      disabled={index === order.length - 1}
                      onClick={() => move(index, 1)}
                    >
                      <ArrowDown className="size-3.5" />
                    </Button>
                    {modeKey === "spaces" ? (
                      <Switch
                        checked
                        disabled
                        aria-label={meta.switchLabel}
                      />
                    ) : (
                      <Switch
                        checked={enabled}
                        aria-label={meta.switchLabel}
                        onCheckedChange={(checked) =>
                          modeKey === "mail"
                            ? onSave({ mailModeEnabled: checked })
                            : onSave({ chatEnabled: checked })
                        }
                      />
                    )}
                  </div>
                </div>
              </SettingsDataRow>
            );
          })}
        </SettingsGroupCard>
      </div>
    </div>
  );
}
