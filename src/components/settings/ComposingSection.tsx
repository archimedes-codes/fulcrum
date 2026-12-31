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
import { Button } from "@/components/ui/button";
import {
  SettingsBadge,
  SettingsDataRow,
  SettingsGroupCard,
  SettingsRow,
} from "./primitives";
import { mergeMailSettings } from "./AccountsSection";
import { SignaturesCard } from "./SignaturesCard";
import { resolveComposerIdentity } from "@/store/mailComposerIdentityDefault";
import {
  buildAvailableSignatures,
  NO_SIGNATURE_VALUE,
  resolveDefaultSignatureForIdentity,
} from "@/lib/mailSignatures";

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
  const error = useMail((s) => s.error);
  const activeAccountId = useMail((s) => s.activeAccountId);
  const accounts = useMail((s) => s.accounts);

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

  const handleMakeDefault = (accountId: string, identityId: string) => {
    if (settings === null) return;
    void saveSettings((current) =>
      current === null
        ? null
        : {
            ...current,
            defaultIdentityIds: {
              ...current.defaultIdentityIds,
              [accountId]: identityId,
            },
          },
    );
  };

  const handleIdentitySignatureChange = (
    identityId: string,
    selectedValue: string,
  ) => {
    if (settings === null) return;
    const storedValue =
      selectedValue === NO_SIGNATURE_VALUE ? "" : selectedValue;
    void saveSettings((current) =>
      current === null
        ? null
        : {
            ...current,
            identitySignatureIds: {
              ...(current.identitySignatureIds ?? {}),
              [identityId]: storedValue,
            },
          },
    );
  };

  const availableSignatures = useMemo(
    () => buildAvailableSignatures(effectiveSettings, identities),
    [effectiveSettings, identities],
  );

  const effectiveDefaultIds = new Map<string, string>();
  for (const accountId of new Set(identities.map((identity) => identity.accountId))) {
    const identityId = resolveComposerIdentity(
      undefined,
      accountId,
      identities,
      effectiveSettings,
      accountId,
    );
    if (identityId) effectiveDefaultIds.set(accountId, identityId);
  }

  const activeAccount = accounts.find((account) => account.id === activeAccountId);

  return (
    <div className="space-y-4">
      {error ? (
        <div
          role="alert"
          className="rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2 text-ui-sm text-destructive"
        >
          {error}
        </div>
      ) : null}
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
              From addresses synced for the active mail account
              {activeAccount ? ` (${activeAccount.email})` : ""}.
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
            identities.map((identity) => {
              const resolvedSig = resolveDefaultSignatureForIdentity(
                identity.id,
                identities,
                effectiveSettings,
              );
              const sigSelectValue = resolvedSig?.id ?? NO_SIGNATURE_VALUE;
              return (
                <SettingsDataRow
                  key={identity.id}
                  settingId={`composing.identity.${identity.id}`}
                >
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
                    <div className="flex shrink-0 flex-wrap items-center gap-2">
                      {availableSignatures.length > 0 ? (
                        <Select
                          value={sigSelectValue}
                          disabled={settings === null}
                          onValueChange={(val) =>
                            handleIdentitySignatureChange(identity.id, val)
                          }
                        >
                          <SelectTrigger
                            aria-label={`Default signature for ${identity.email}`}
                            data-testid={`identity-signature-select-${identity.id}`}
                            className="h-7 w-44 text-ui-xs"
                          >
                            <SelectValue />
                          </SelectTrigger>
                          <SelectContent>
                            <SelectItem value={NO_SIGNATURE_VALUE}>
                              No signature
                            </SelectItem>
                            {availableSignatures.map((sig) => (
                              <SelectItem key={sig.id} value={sig.id}>
                                {sig.name}
                              </SelectItem>
                            ))}
                          </SelectContent>
                        </Select>
                      ) : null}
                      {effectiveDefaultIds.get(identity.accountId) ===
                      identity.id ? (
                        <SettingsBadge>Default</SettingsBadge>
                      ) : (
                        <Button
                          type="button"
                          variant="outline"
                          size="xs"
                          disabled={settings === null}
                          aria-label={`Make ${identity.email} default`}
                          onClick={() =>
                            handleMakeDefault(identity.accountId, identity.id)
                          }
                        >
                          Make default
                        </Button>
                      )}
                    </div>
                  </div>
                </SettingsDataRow>
              );
            })
          )}
        </SettingsGroupCard>
      </div>

      <SignaturesCard
        settings={settings}
        effectiveSettings={effectiveSettings}
        identities={identities}
        onSaveSettings={(updater) => void saveSettings(updater)}
      />
    </div>
  );
}
