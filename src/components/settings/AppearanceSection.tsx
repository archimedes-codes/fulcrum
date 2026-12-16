import type { ReactElement } from "react";
import { MAX_FONT_PX, MIN_FONT_PX } from "@/lib/settings";
import type { AppSettings } from "@/lib/tauri";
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
import {
  EMPTY_STATE_ANIMATION_OPTIONS,
  EmptyStateAnimationPicker,
  FontSizeInput,
  SpinnerStylePicker,
} from "./controls";
import PalettePicker from "./PalettePicker";
import { RANDOM_SPINNER_STYLE } from "@/lib/braille-loader";

/** The Theme picker's options — its CLOSED vocabulary (Radix renders no label
 * for a value outside it), and the single source for both the select's items
 * and the membership check. */
const THEME_OPTIONS = [
  { value: "system", label: "System (follow the OS)" },
  { value: "dark", label: "Dark" },
  { value: "light", label: "Light" },
] as const;

/** The UI font's offered families (the saved value is the QUOTED CSS family
 * name for a web font — `applySettingsFont` splices it into the `--font-sans`
 * stack, where an unquoted multi-word name would not be a valid family. The
 * stack's tail (system + CJK fallbacks) still applies when a web font is
 * unavailable, e.g. offline). The `"default"` sentinel (saved as `null`) is the
 * APP DEFAULT — Noto Sans, which the `index.css` `--font-sans` stack resolves
 * to first, with the system tail as the offline fallback. */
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

/** The Code font's offered families (the `"default"` sentinel and the quoted
 * web-font names follow the UI font's conventions; the value is spliced into
 * the `--font-mono` stack). The default is Fira Code — the `index.css`
 * `--font-mono` stack resolves to it first, with the system + CJK tail as the
 * offline fallback. */
const CODE_FONT_OPTIONS = [
  { value: "default", label: "Default (Fira Code)" },
  { value: '"JetBrains Mono"', label: "JetBrains Mono" },
  { value: '"Fira Code"', label: "Fira Code" },
  { value: '"Cascadia Code"', label: "Cascadia Code" },
  { value: "Menlo", label: "Menlo" },
  { value: "Consolas", label: "Consolas" },
] as const;

/** The Empty-session animation picker's CLOSED vocabulary, derived from the
 * picker's own option list (`controls.tsx`) so the membership check and the
 * cells are one document. `null` is not in it — it is the stored default, and it
 * resolves to `"animated"` (ADR 0070's app default). */
const FILM_ANIMATION_VALUES = EMPTY_STATE_ANIMATION_OPTIONS.map(
  (option) => option.value,
);

/** The Appearance section's props (every piece of state stays in `SettingsPage`). */
interface AppearanceSectionProps {
  settings: AppSettings | null;
  /** The immediate-save pattern. */
  onSave: (patch: Partial<AppSettings>) => void;
}

/** The Appearance section: theme / font size / fonts / thinking spinner. */
export default function AppearanceSection({
  settings,
  onSave,
}: AppearanceSectionProps): ReactElement | null {
  if (settings === null) return null;
  // The font families have an OPEN vocabulary — `applySettingsFont` splices
  // ANY non-null family into the CSS stack — so a stored family the list does
  // not offer (a hand-edited `"Georgia"`) is genuinely applied and is surfaced
  // as its own option rather than coerced to the default, which would lie
  // about the font on screen (the app's pattern for a stored value outside a
  // select's list, as in the default-thinking-level picker).
  const uiFont = openSelectItems(settings.font.uiFamily, UI_FONT_OPTIONS);
  const codeFont = openSelectItems(settings.font.codeFamily, CODE_FONT_OPTIONS);
  const themeValues = THEME_OPTIONS.map((option) => option.value);
  return (
    <SettingsGroupCard>
      <SettingsRow
        label="Theme"
        control={
          <Select
            // A `theme` outside the vocabulary (a hand-edited file) resolves to
            // the LIGHT mode — `resolveTheme`'s final branch treats anything not
            // `dark` as light — so that is the mode the trigger names, rather
            // than the documented `dark` default (which would describe the
            // default while the window rendered light).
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
      <SettingsDataRow>
        {/* The Palette row is a LIST of live previews rather than a select: a
            Palette is a whole look, and a name in a dropdown cannot show it.
            `PalettePicker` owns the save rule — the Default card saves `null`
            (ADR 0027), every other card saves its own id, and an off-list stored
            value renders as Default rather than blanking the group. */}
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
      <SettingsDataRow>
        <SpinnerStylePicker
          // `?? RANDOM_SPINNER_STYLE` mirrors the hook's own fallback: an unset
          // setting IS random, so the picker shows Random as selected without
          // writing anything to disk. Defaulting the DISPLAY here must not be
          // what decides the behaviour — `useSpinnerStyle` is the single source.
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
        label="Empty-session animation"
        description="The animation the transcript shows when a session has no messages yet. Reduced-motion settings always stop it."
        controlLayout="wide"
        control={
          // The vocabulary is CLOSED (`off` / `static` / `animated`) and the
          // stored default is `null`, so `closedSelectValue`'s rule applies: an
          // off-list value (a hand-edited `"spatial"`) reads back as the
          // default — Animated, which is what `resolveFilmMode` actually shows —
          // and is rendered, never re-saved. Each click writes a real value:
          // unlike `palette`'s `null` sentinel, Animated writing `"animated"` is
          // the user's explicit choice and this default is genuinely animated.
          <EmptyStateAnimationPicker
            value={closedSelectValue(
              settings.emptyStateAnimation,
              FILM_ANIMATION_VALUES,
              "animated",
            )}
            onChange={(emptyStateAnimation) => onSave({ emptyStateAnimation })}
          />
        }
      />
    </SettingsGroupCard>
  );
}
