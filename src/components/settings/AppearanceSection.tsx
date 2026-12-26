import { useEffect, type ReactElement } from "react";
import { MAX_FONT_PX, MIN_FONT_PX } from "@/lib/settings";
import type { AppSettings, MailPreviewAction } from "@/lib/tauri";
import { useMail } from "@/store/mail";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  SettingsDataRow,
  SettingsGroupCard,
  SettingsRow,
  closedSelectValue,
  openSelectItems,
} from "./primitives";
import { FontSizeInput, SpinnerStylePicker } from "./controls";
import PalettePicker from "./PalettePicker";
import { RANDOM_SPINNER_STYLE } from "@/lib/braille-loader";
import { mergeMailSettings } from "./AccountsSection";

/** The Theme picker's options — its CLOSED vocabulary (Radix renders no label
 * for a value outside it), and the single source for both the select's items
 * and the membership check. */
const THEME_OPTIONS = [
  { value: "system", label: "System (follow the OS)" },
  { value: "dark", label: "Dark" },
  { value: "light", label: "Light" },
] as const;

const UI_FONT_OPTIONS = [
  { value: "default", label: "Default (Noto Sans)" },
  { value: "ui-serif, Georgia, serif", label: "Serif" },
  {
    value: "ui-monospace, SFMono-Regular, Menlo, monospace",
    label: "Monospace",
  },
  { value: '"Noto Sans"', label: "Noto Sans" },
  { value: '"Roboto Flex"', label: "Roboto Flex" },
  { value: '"Fira Sans"', label: "Fira Sans" },
  { value: '"Martel Sans"', label: "Martel Sans" },
] as const;

const CODE_FONT_OPTIONS = [
  { value: "default", label: "Default (Fira Code)" },
  { value: '"JetBrains Mono"', label: "JetBrains Mono" },
  { value: '"Fira Code"', label: "Fira Code" },
  { value: '"Cascadia Code"', label: "Cascadia Code" },
  { value: "Menlo", label: "Menlo" },
  { value: "Consolas", label: "Consolas" },
] as const;

const PREVIEW_ACTION_OPTIONS: readonly {
  id: MailPreviewAction;
  label: string;
}[] = [
  { id: "archive", label: "Archive" },
  { id: "star", label: "Star" },
  { id: "markRead", label: "Mark read" },
  { id: "junk", label: "Junk" },
  { id: "trash", label: "Trash" },
];

/** The Appearance section's props (every piece of state stays in `SettingsPage`). */
interface AppearanceSectionProps {
  settings: AppSettings | null;
  /** The immediate-save pattern. */
  onSave: (patch: Partial<AppSettings>) => void;
}

/** The Appearance section: theme / palette / font size / fonts / thinking spinner / quick actions. */
export default function AppearanceSection({
  settings,
  onSave,
}: AppearanceSectionProps): ReactElement | null {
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
  const uiFont = openSelectItems(settings.font.uiFamily, UI_FONT_OPTIONS);
  const codeFont = openSelectItems(settings.font.codeFamily, CODE_FONT_OPTIONS);
  const themeValues = THEME_OPTIONS.map((option) => option.value);

  const handleTogglePreviewAction = (action: MailPreviewAction) => {
    const current = new Set(effectiveMailSettings.previewActions);
    if (current.has(action)) current.delete(action);
    else current.add(action);
    const ordered = PREVIEW_ACTION_OPTIONS.map((o) => o.id).filter((id) =>
      current.has(id),
    );
    void saveMailSettings({
      ...effectiveMailSettings,
      previewActions: ordered,
    });
  };

  return (
    <SettingsGroupCard>
      <SettingsRow
        settingId="appearance.theme"
        label="Theme"
        control={
          <Select
            value={closedSelectValue(settings.theme, themeValues, "light")}
            onValueChange={(value) =>
              onSave({ theme: value as AppSettings["theme"] })
            }
          >
            <SelectTrigger aria-label="Theme" className="w-48">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {THEME_OPTIONS.map((option) => (
                <SelectItem key={option.value} value={option.value}>
                  {option.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        }
      />
      <SettingsDataRow settingId="appearance.palette">
        <div className="flex flex-col gap-3">
          <div>
            <div className="text-ui-base font-medium text-foreground">Palette</div>
            <div className="mt-1 text-ui-base leading-6 text-foreground-subtle">
              Which hues the app wears. Following the Theme setting is each palette's own choice: Dracula is dark-only — it overrides the Theme setting (including System).
            </div>
          </div>
          <PalettePicker
            theme={settings.theme}
            palette={settings.palette}
            onChange={(palette) => onSave({ palette })}
          />
        </div>
      </SettingsDataRow>
      <SettingsRow
        settingId="appearance.font-size"
        label="Font size"
        description="The UI base size (12–20px)"
        control={
          <FontSizeInput
            value={settings.font.sizePx}
            min={MIN_FONT_PX}
            max={MAX_FONT_PX}
            ariaLabel="Font size"
            onChange={(sizePx) =>
              onSave({ font: { ...settings.font, sizePx } })
            }
          />
        }
      />
      <SettingsRow
        settingId="appearance.ui-font"
        label="UI font"
        control={
          <Select
            value={uiFont.value}
            onValueChange={(value) =>
              onSave({
                font: {
                  ...settings.font,
                  uiFamily: value === "default" ? null : value,
                },
              })
            }
          >
            <SelectTrigger aria-label="UI font" className="w-48">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {uiFont.items.map((option) => (
                <SelectItem key={option.value} value={option.value}>
                  {option.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        }
      />
      <SettingsRow
        settingId="appearance.code-font"
        label="Code font"
        control={
          <Select
            value={codeFont.value}
            onValueChange={(value) =>
              onSave({
                font: {
                  ...settings.font,
                  codeFamily: value === "default" ? null : value,
                },
              })
            }
          >
            <SelectTrigger aria-label="Code font" className="w-48">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {codeFont.items.map((option) => (
                <SelectItem key={option.value} value={option.value}>
                  {option.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        }
      />
      <SettingsDataRow settingId="appearance.spinner">
        <SpinnerStylePicker
          value={settings.spinnerStyle ?? RANDOM_SPINNER_STYLE}
          onChange={(spinnerStyle) => onSave({ spinnerStyle })}
          header={
            <div>
              <div className="text-ui-base font-medium text-foreground">
                Thinking spinner
              </div>
              <div className="mt-1 text-ui-base leading-6 text-foreground-subtle">
                The animation the composer's working indicator runs while the agent is busy. Random picks a new spinner whenever the thinking text changes.
              </div>
            </div>
          }
        />
      </SettingsDataRow>
      <SettingsRow
        settingId="appearance.quick-actions"
        label="Thread list quick actions"
        description="Choose which action icons appear on the right side of each conversation preview."
        controlLayout="wide"
        control={
          <div className="flex flex-wrap items-center justify-end gap-1.5">
            {PREVIEW_ACTION_OPTIONS.map((opt) => {
              const enabled = effectiveMailSettings.previewActions.includes(
                opt.id,
              );
              return (
                <Button
                  key={opt.id}
                  type="button"
                  variant={enabled ? "secondary" : "outline"}
                  size="xs"
                  aria-pressed={enabled}
                  onClick={() => handleTogglePreviewAction(opt.id)}
                >
                  {opt.label}
                </Button>
              );
            })}
          </div>
        }
      />
    </SettingsGroupCard>
  );
}
