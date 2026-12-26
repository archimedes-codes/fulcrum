import { useEffect, useMemo, type ReactElement } from "react";

import { useMail } from "@/store/mail";
import { MutedCaption } from "@/components/MutedCaption";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  SettingsBadge,
  SettingsDataRow,
  SettingsGroupCard,
  SettingsRow,
} from "./primitives";
import { mergeMailSettings } from "./AccountsSection";

const UNDO_SEND_OPTIONS: readonly { value: string; label: string }[] = [
  { value: "0", label: "0s" },
  { value: "5", label: "5s" },
  { value: "8", label: "8s" },
  { value: "15", label: "15s" },
  { value: "30", label: "30s" },
];

export default function ComposingSection(): ReactElement {
  const settings = useMail((s) => s.settings);
  const identities = useMail((s) => s.identities);
  const loadedOnce = useMail((s) => s.loadedOnce);
  const loadInitial = useMail((s) => s.loadInitial);
  const saveSettings = useMail((s) => s.saveSettings);

  useEffect(() => {
    if (!loadedOnce) {
      void loadInitial();
    }
  }, [loadedOnce, loadInitial]);

  const effectiveSettings = mergeMailSettings(settings);

  const undoSelect = useMemo(() => {
    const stored = String(effectiveSettings.undoSendSecs);
    const hasMatch = UNDO_SEND_OPTIONS.some((opt) => opt.value === stored);
    return {
      value: stored,
      items: hasMatch
        ? UNDO_SEND_OPTIONS
        : [...UNDO_SEND_OPTIONS, { value: stored, label: `${stored}s` }],
    };
  }, [effectiveSettings.undoSendSecs]);

  const handleUndoSendChange = (val: string) => {
    const secs = Number(val);
    if (!Number.isFinite(secs)) return;
    void saveSettings({
      ...effectiveSettings,
      undoSendSecs: secs,
    });
  };

  // Mark the first identity per account as Default for display clarity.
  const defaultIdentityIds = useMemo(() => {
    const seenAccounts = new Set<string>();
    const defaults = new Set<string>();
    for (const identity of identities) {
      if (!seenAccounts.has(identity.accountId)) {
        seenAccounts.add(identity.accountId);
        defaults.add(identity.id);
      }
    }
    return defaults;
  }, [identities]);

  return (
    <div className="space-y-4">
      <SettingsGroupCard>
        <SettingsRow
          settingId="composing.undo-send"
          label="Undo Send delay"
          description="How long outgoing emails stay queued locally before dispatch so you can cancel accidental sends."
          control={
            <Select
              value={undoSelect.value}
              onValueChange={handleUndoSendChange}
            >
              <SelectTrigger aria-label="Undo Send delay" className="w-48">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {undoSelect.items.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          }
        />
      </SettingsGroupCard>

      <div data-setting-id="composing.identities">
        <SettingsGroupCard>
          <div className="border-b border-border px-5 py-3.5">
            <div className="m3-title-small-emph text-foreground">
              Sender identities
            </div>
            <div className="mt-1 text-ui-sm leading-5 text-foreground-subtle">
              From addresses synced from your connected mail accounts.
            </div>
          </div>

          {identities.length === 0 ? (
            <SettingsDataRow>
              <MutedCaption as="p">
                No sender identities synced yet. Connect an account in Accounts
                to load your From addresses.
              </MutedCaption>
            </SettingsDataRow>
          ) : (
            identities.map((identity) => (
              <SettingsDataRow key={identity.id}>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-ui-base font-medium text-foreground">
                      {identity.name || identity.email}
                    </div>
                    {identity.name ? (
                      <div className="truncate text-ui-sm text-foreground-subtle">
                        {identity.email}
                      </div>
                    ) : null}
                  </div>
                  {defaultIdentityIds.has(identity.id) ? (
                    <SettingsBadge>Default</SettingsBadge>
                  ) : null}
                </div>
              </SettingsDataRow>
            ))
          )}
        </SettingsGroupCard>
      </div>
    </div>
  );
}
