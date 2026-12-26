import { useEffect, type ReactElement } from "react";

import type { AppSettings, MailSwipeAction, ModelDto } from "@/lib/tauri";
import { useMail } from "@/store/mail";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { SettingsGroupCard, SettingsRow, closedSelectValue } from "./primitives";
import LinuxCompatCard from "./LinuxCompatCard";
import { mergeMailSettings } from "./AccountsSection";

/** The General section's props (every piece of state stays in `SettingsPage`). */
interface GeneralSectionProps {
  settings: AppSettings | null;
  /** The immediate-save pattern. */
  onSave: (patch: Partial<AppSettings>) => void;
  /** Re-trigger the guided onboarding flow from Step 1. */
  onRunOnboarding?: () => void;
  /** The OS (`getAppInfo().platform`); the Linux compatibility card renders only
   *  on `"linux"`. `null`/absent until known = not offered. */
  platform?: string | null;
  /** Optional legacy props accepted for backwards compatibility with existing callers/tests. */
  models?: ModelDto[];
  tools?: string[];
  onToggleTool?: (name: string) => void;
}

const SWIPE_ACTION_OPTIONS: readonly {
  value: MailSwipeAction;
  label: string;
}[] = [
  { value: "archive", label: "Archive" },
  { value: "snooze", label: "Snooze" },
  { value: "trash", label: "Trash" },
  { value: "markRead", label: "Mark read" },
  { value: "star", label: "Star" },
  { value: "junk", label: "Junk" },
  { value: "none", label: "Off" },
];

const SWIPE_ACTION_VALUES = SWIPE_ACTION_OPTIONS.map((opt) => opt.value);

/** The General section: startup/tray behavior, swipe gestures, Linux compat, and onboarding. */
export default function GeneralSection({
  settings,
  onSave,
  onRunOnboarding,
  platform,
}: GeneralSectionProps): ReactElement | null {
  const mailSettings = useMail((s) => s.settings);
  const loadedOnce = useMail((s) => s.loadedOnce);
  const loadInitial = useMail((s) => s.loadInitial);
  const saveMailSettings = useMail((s) => s.saveSettings);

  useEffect(() => {
    if (!loadedOnce) {
      void loadInitial();
    }
  }, [loadedOnce, loadInitial]);

  if (settings === null) return null;

  const effectiveMailSettings = mergeMailSettings(mailSettings);

  const updateSwipe = (
    patch: Partial<
      Pick<
        typeof effectiveMailSettings,
        "swipeRight" | "swipeLeft" | "swipeLeftFull" | "swipeMouseEnabled"
      >
    >,
  ) => {
    void saveMailSettings({
      ...effectiveMailSettings,
      ...patch,
    });
  };

  return (
    <div className="space-y-4">
      <SettingsGroupCard>
        <SettingsRow
          settingId="general.start-at-login"
          label="Start at login"
          description="When this is on, Fulcrum starts when you log in to your computer, and the change takes effect the next time you log in. On macOS and Windows it starts in the system tray instead of on screen — click the tray icon to show the window. On Linux it starts normally with its window shown, because a hidden window with no tray to bring it back would be unreachable. Turning this off removes the start-at-login entry."
          control={
            <Switch
              checked={settings.startAtLogin}
              aria-label="Start at login"
              onCheckedChange={(checked) => onSave({ startAtLogin: checked })}
            />
          }
        />
        <SettingsRow
          settingId="general.close-to-tray"
          label="Hide to tray instead of quitting"
          description="When this is on, closing the window hides it to the system tray instead of quitting, and the tray's menu is the way back — click the icon to show the window, or use its Quit item to close the app for real. Off by default: on some desktops there is no tray, and a hidden window with no icon to bring it back would be worse than quitting."
          control={
            <Switch
              checked={settings.closeToTray}
              aria-label="Hide to tray instead of quitting"
              onCheckedChange={(checked) => onSave({ closeToTray: checked })}
            />
          }
        />
      </SettingsGroupCard>

      <SettingsGroupCard>
        <div className="border-b border-border px-5 py-3.5">
          <div className="m3-title-small-emph text-foreground">
            Swipe actions
          </div>
          <div className="mt-1 text-ui-sm leading-5 text-foreground-subtle">
            Configure trackpad and touch swipe gestures on conversation rows.
          </div>
        </div>
        <SettingsRow
          settingId="general.swipe-right"
          label="Swipe right"
          description="Action triggered when swiping right on a conversation."
          control={
            <Select
              value={closedSelectValue(
                effectiveMailSettings.swipeRight,
                SWIPE_ACTION_VALUES,
                "archive",
              )}
              onValueChange={(value) =>
                updateSwipe({ swipeRight: value as MailSwipeAction })
              }
            >
              <SelectTrigger aria-label="Swipe right" className="w-48">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {SWIPE_ACTION_OPTIONS.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          }
        />
        <SettingsRow
          settingId="general.swipe-left"
          label="Swipe left"
          description="Action triggered when swiping left on a conversation."
          control={
            <Select
              value={closedSelectValue(
                effectiveMailSettings.swipeLeft,
                SWIPE_ACTION_VALUES,
                "snooze",
              )}
              onValueChange={(value) =>
                updateSwipe({ swipeLeft: value as MailSwipeAction })
              }
            >
              <SelectTrigger aria-label="Swipe left" className="w-48">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {SWIPE_ACTION_OPTIONS.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          }
        />
        <SettingsRow
          settingId="general.swipe-left-full"
          label="Full swipe left"
          description="Action triggered when swiping all the way left on a conversation."
          control={
            <Select
              value={closedSelectValue(
                effectiveMailSettings.swipeLeftFull,
                SWIPE_ACTION_VALUES,
                "trash",
              )}
              onValueChange={(value) =>
                updateSwipe({ swipeLeftFull: value as MailSwipeAction })
              }
            >
              <SelectTrigger aria-label="Full swipe left" className="w-48">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {SWIPE_ACTION_OPTIONS.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          }
        />
        <SettingsRow
          settingId="general.swipe-mouse"
          label="Mouse drag swipe"
          description="Allow dragging conversation rows horizontally with a mouse pointer to trigger swipe actions."
          control={
            <Switch
              checked={effectiveMailSettings.swipeMouseEnabled}
              aria-label="Mouse drag swipe"
              onCheckedChange={(checked) =>
                updateSwipe({ swipeMouseEnabled: checked })
              }
            />
          }
        />
      </SettingsGroupCard>

      {platform === "linux" && (
        <div data-setting-id="general.linux-compat">
          <LinuxCompatCard settings={settings} onSave={onSave} />
        </div>
      )}

      {onRunOnboarding && (
        <SettingsGroupCard>
          <SettingsRow
            settingId="general.onboarding"
            label="Onboarding"
            description="Re-run the guided setup flow to configure a model provider, pick a theme, and connect your email."
            control={
              <Button type="button" variant="tonal" onClick={onRunOnboarding}>
                Run onboarding
              </Button>
            }
          />
        </SettingsGroupCard>
      )}
    </div>
  );
}
