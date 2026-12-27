import { useEffect, useMemo, type ReactElement } from "react";
import { XIcon } from "lucide-react";

import type { MailMarkReadMode } from "@/lib/tauri";
import { useMail } from "@/store/mail";
import { useModelCatalog } from "@/store/modelCatalog";
import { MutedCaption } from "@/components/MutedCaption";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import {
  SettingsGroupCard,
  SettingsRow,
  closedSelectValue,
  openSelectItems,
} from "./primitives";
import { mergeMailSettings } from "./AccountsSection";

const MARK_READ_OPTIONS: readonly { value: MailMarkReadMode; label: string }[] = [
  { value: "immediately", label: "Immediately" },
  { value: "after2s", label: "After 2 seconds" },
  { value: "manually", label: "Manually" },
];

const MARK_READ_VALUES = MARK_READ_OPTIONS.map((opt) => opt.value);

const DEFAULT_TRANSLATION_MODEL = "__default__";

export default function ReadingSection(): ReactElement {
  const settings = useMail((s) => s.settings);
  const loadedOnce = useMail((s) => s.loadedOnce);
  const loadInitial = useMail((s) => s.loadInitial);
  const saveSettings = useMail((s) => s.saveSettings);
  const catalogModels = useModelCatalog((s) => s.models);

  useEffect(() => {
    if (!loadedOnce) {
      void loadInitial();
    }
  }, [loadedOnce, loadInitial]);

  const effectiveSettings = mergeMailSettings(settings);

  const translationModelSelect = useMemo(() => {
    const seen = new Set<string>();
    const options: { value: string; label: string }[] = [
      { value: DEFAULT_TRANSLATION_MODEL, label: "Default session model" },
    ];
    for (const model of catalogModels) {
      const key = `${model.provider}/${model.id}`;
      if (seen.has(key)) continue;
      seen.add(key);
      options.push({ value: key, label: key });
    }
    return openSelectItems(
      effectiveSettings.translationModel ?? DEFAULT_TRANSLATION_MODEL,
      options,
    );
  }, [catalogModels, effectiveSettings.translationModel]);

  const handleMarkReadModeChange = (val: string) => {
    const mode = val as MailMarkReadMode;
    void saveSettings({
      ...effectiveSettings,
      markReadMode: mode,
      markReadOnView: mode !== "manually",
    });
  };

  const handleTranslationModelChange = (val: string) => {
    void saveSettings({
      ...effectiveSettings,
      translationModel: val === DEFAULT_TRANSLATION_MODEL ? null : val,
    });
  };

  const handleRemoteImagesDefaultChange = (checked: boolean) => {
    void saveSettings({
      ...effectiveSettings,
      remoteImagesEnabledByDefault: checked,
    });
  };

  const handleRemoveAllowedDomain = (domain: string) => {
    void saveSettings({
      ...effectiveSettings,
      remoteImageAllowedDomains:
        effectiveSettings.remoteImageAllowedDomains.filter((d) => d !== domain),
    });
  };

  return (
    <SettingsGroupCard>
      <SettingsRow
        settingId="reading.mark-read-mode"
        label="Mark as read"
        description="When an unread conversation is marked as read after you open it."
        control={
          <Select
            value={closedSelectValue(
              effectiveSettings.markReadMode,
              MARK_READ_VALUES,
              "immediately",
            )}
            onValueChange={handleMarkReadModeChange}
          >
            <SelectTrigger aria-label="Mark as read" className="w-48">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {MARK_READ_OPTIONS.map((opt) => (
                <SelectItem key={opt.value} value={opt.value}>
                  {opt.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        }
      />

      <SettingsRow
        settingId="reading.translation-model"
        label="Translation model"
        description="Optional separate model for translating email messages (uses the default session model when unset)."
        controlLayout="wide"
        control={
          <div className="flex w-full items-center justify-end">
            <Select
              value={translationModelSelect.value}
              onValueChange={handleTranslationModelChange}
            >
              <SelectTrigger
                aria-label="Translation model"
                className="w-48 sm:w-64"
              >
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {translationModelSelect.items.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
        }
      />

      <SettingsRow
        settingId="reading.remote-images-default"
        label="Load remote images by default"
        description="When enabled, remote content and tracking pixels from every sender are loaded automatically when you open an email. Leave off to keep automatic loading limited to allowed domains with passing DMARC; other senders require Load remote images."
        control={
          <Switch
            checked={effectiveSettings.remoteImagesEnabledByDefault}
            aria-label="Load remote images by default"
            onCheckedChange={handleRemoteImagesDefaultChange}
          />
        }
      />

      <SettingsRow
        settingId="reading.remote-images"
        label="Allowed remote-image domains"
        description="Sender domains remembered when you click Load remote images."
        controlLayout="wide"
        control={
          effectiveSettings.remoteImageAllowedDomains.length === 0 ? (
            <MutedCaption className="text-right">None yet</MutedCaption>
          ) : (
            <div className="flex flex-wrap items-center justify-end gap-1.5">
              {effectiveSettings.remoteImageAllowedDomains.map((domain) => (
                <span
                  key={domain}
                  className="inline-flex items-center gap-1 rounded-md border border-border bg-surface px-2 py-0.5 text-ui-xs text-foreground"
                >
                  <span>{domain}</span>
                  <button
                    type="button"
                    aria-label={`Remove allowed domain ${domain}`}
                    onClick={() => handleRemoveAllowedDomain(domain)}
                    className="text-foreground-subtle hover:text-foreground"
                  >
                    <XIcon className="size-3" />
                  </button>
                </span>
              ))}
            </div>
          )
        }
      />
    </SettingsGroupCard>
  );
}
