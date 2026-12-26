import { useEffect, type ReactElement } from "react";

import type { AppSettings, MailNotificationAction } from "@/lib/tauri";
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
import { alertSoundUrl, playAlertCue } from "@/lib/alertSound";
import { SettingsGroupCard, SettingsRow } from "./primitives";
import { mergeMailSettings } from "./AccountsSection";

interface NotificationsSectionProps {
  settings: AppSettings | null;
  onSave: (patch: Partial<AppSettings>) => void;
}

const NOTIFICATION_ACTION_OPTIONS: {
  id: MailNotificationAction;
  label: string;
}[] = [
  { id: "archive", label: "Archive" },
  { id: "markRead", label: "Mark as read" },
  { id: "trash", label: "Delete" },
  { id: "star", label: "Star" },
  { id: "junk", label: "Junk" },
];

const ATTENTION_DELAYS: number[] = [5, 15, 30, 60];

const ALERT_SOUNDS: { value: string; label: string }[] = [
  { value: "system", label: "System default" },
  { value: "none", label: "None" },
  { value: "pop", label: "Message pop" },
  { value: "chime", label: "Chime" },
  { value: "mention", label: "Mention" },
  { value: "alert", label: "Alert" },
];

export default function NotificationsSection({
  settings,
  onSave,
}: NotificationsSectionProps): ReactElement {
  const mailSettings = useMail((s) => s.settings);
  const loadedOnce = useMail((s) => s.loadedOnce);
  const loadInitial = useMail((s) => s.loadInitial);
  const saveMailSettings = useMail((s) => s.saveSettings);

  useEffect(() => {
    if (!loadedOnce) {
      void loadInitial();
    }
  }, [loadedOnce, loadInitial]);

  const effectiveMailSettings = mergeMailSettings(mailSettings);

  const handleToggleNotifyNewMail = (checked: boolean) => {
    void saveMailSettings({
      ...effectiveMailSettings,
      notifyNewMail: checked,
    });
  };

  const handleToggleNotificationAction = (action: MailNotificationAction) => {
    const current = new Set(effectiveMailSettings.notificationActions);
    if (current.has(action)) {
      current.delete(action);
    } else {
      current.add(action);
    }
    const ordered = NOTIFICATION_ACTION_OPTIONS.map((opt) => opt.id).filter(
      (id) => current.has(id),
    );
    void saveMailSettings({
      ...effectiveMailSettings,
      notificationActions: ordered,
    });
  };

  return (
    <SettingsGroupCard>
      <SettingsRow
        settingId="notifications.new-mail"
        label="New mail notifications"
        description="Show a desktop notification when new unread emails arrive in your Inbox."
        control={
          <Switch
            aria-label="New mail notifications"
            checked={effectiveMailSettings.notifyNewMail}
            onCheckedChange={handleToggleNotifyNewMail}
          />
        }
      />
      <SettingsRow
        settingId="notifications.action-buttons"
        label="Notification action buttons"
        description="Choose which quick-action buttons appear on single-email desktop notifications. Clicking a button runs silently in the background."
        controlLayout="wide"
        control={
          <div className="flex flex-wrap items-center justify-end gap-1.5">
            {NOTIFICATION_ACTION_OPTIONS.map((opt) => {
              const enabled = effectiveMailSettings.notificationActions.includes(
                opt.id,
              );
              return (
                <Button
                  key={opt.id}
                  type="button"
                  variant={enabled ? "secondary" : "outline"}
                  size="xs"
                  aria-pressed={enabled}
                  disabled={!effectiveMailSettings.notifyNewMail}
                  onClick={() => handleToggleNotificationAction(opt.id)}
                >
                  {opt.label}
                </Button>
              );
            })}
          </div>
        }
      />

      {settings !== null ? (
        <>
          <SettingsRow
            settingId="notifications.attention-alerts"
            label="Alert when the app is waiting on you"
            description="An alert when a session has been waiting on you — finished, or needing an answer — for longer than the delay below. Nothing is sent while this window is focused, and typing, clicking or scrolling here cancels a pending alert."
            control={
              <Switch
                checked={settings.attentionAlertsEnabled}
                aria-label="Alert when the app is waiting on you"
                onCheckedChange={(checked) =>
                  onSave({ attentionAlertsEnabled: checked })
                }
              />
            }
          />
          <SettingsRow
            settingId="notifications.attention-delay"
            label="Delay before alerting"
            description="How long a session must be waiting on you before the alert goes out. The delay is read when a countdown starts, so changing it does not re-time one already running."
            control={
              <Select
                value={`${settings.attentionAlertDelaySecs}s`}
                onValueChange={(value) =>
                  onSave({
                    attentionAlertDelaySecs: Number(value.replace("s", "")),
                  })
                }
              >
                <SelectTrigger
                  aria-label="Delay before alerting"
                  className="w-48"
                >
                  <SelectValue>
                    {ATTENTION_DELAYS.includes(settings.attentionAlertDelaySecs)
                      ? undefined
                      : `${settings.attentionAlertDelaySecs}s`}
                  </SelectValue>
                </SelectTrigger>
                <SelectContent>
                  {ATTENTION_DELAYS.map((secs) => (
                    <SelectItem key={secs} value={`${secs}s`}>
                      {`${secs}s`}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            }
          />
          <SettingsRow
            settingId="notifications.attention-sound"
            label="Alert sound"
            description="The sound the app plays when an alert arrives, for the times you are not looking at this window. The app plays it itself rather than the system notification, so the cue arrives even when notifications are silent. Play preview plays the same file an alert plays."
            controlLayout="wide"
            control={
              <div className="flex w-full items-center justify-end gap-2">
                <Select
                  value={settings.attentionAlertSound}
                  onValueChange={(value) => {
                    onSave({ attentionAlertSound: value });
                    playAlertCue(value);
                  }}
                >
                  <SelectTrigger
                    aria-label="Alert sound"
                    className="min-w-0 flex-1"
                  >
                    <SelectValue>
                      {ALERT_SOUNDS.some(
                        (s) => s.value === settings.attentionAlertSound,
                      )
                        ? undefined
                        : settings.attentionAlertSound}
                    </SelectValue>
                  </SelectTrigger>
                  <SelectContent>
                    {ALERT_SOUNDS.map((sound) => (
                      <SelectItem key={sound.value} value={sound.value}>
                        {sound.label}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Button
                  type="button"
                  variant="tonal"
                  className="shrink-0"
                  onClick={() => playAlertCue(settings.attentionAlertSound)}
                  disabled={
                    alertSoundUrl(settings.attentionAlertSound) === undefined
                  }
                >
                  {alertSoundUrl(settings.attentionAlertSound) === undefined
                    ? "No sound to preview"
                    : "Play preview"}
                </Button>
              </div>
            }
          />
        </>
      ) : null}
    </SettingsGroupCard>
  );
}
