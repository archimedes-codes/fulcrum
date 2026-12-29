import type { ReactElement } from "react";
import { MonitorIcon, MoonIcon, PaletteIcon, SunIcon } from "lucide-react";
import type { AppSettings } from "@/lib/tauri";
import PalettePicker from "@/components/settings/PalettePicker";
import { cn } from "@/components/lib/utils";

interface OnboardingThemeStepProps {
  settings: AppSettings | null;
  onSave: (patch: Partial<AppSettings>) => void;
}

const MODE_CHOICES = [
  {
    value: "system" as const,
    label: "System",
    description: "Match your OS",
    icon: MonitorIcon,
  },
  {
    value: "dark" as const,
    label: "Dark",
    description: "Always dark",
    icon: MoonIcon,
  },
  {
    value: "light" as const,
    label: "Light",
    description: "Always light",
    icon: SunIcon,
  },
];

export default function OnboardingThemeStep({
  settings,
  onSave,
}: OnboardingThemeStepProps): ReactElement {
  const currentTheme = settings?.theme ?? "dark";
  const currentPalette = settings?.palette ?? null;

  return (
    <div className="space-y-6" data-testid="onboarding-step-theme">
      <div className="space-y-1.5">
        <div className="flex items-center gap-2 text-primary">
          <PaletteIcon className="size-4" aria-hidden="true" />
          <span className="text-ui-sm font-medium">Appearance</span>
        </div>
        <h2 className="text-xl font-semibold tracking-tight text-foreground">
          Pick your theme
        </h2>
        <p className="text-ui-base leading-6 text-foreground-subtle">
          Choose light, dark, or system mode and a color palette. Changes apply
          live right away.
        </p>
      </div>

      <div className="space-y-2.5">
        <div className="text-ui-base font-medium text-foreground">Mode</div>
        <div
          role="radiogroup"
          aria-label="Theme mode"
          className="grid grid-cols-1 gap-2.5 sm:grid-cols-3"
        >
          {MODE_CHOICES.map(({ value, label, description, icon: Icon }) => {
            const selected = currentTheme === value;
            return (
              <button
                key={value}
                type="button"
                role="radio"
                aria-checked={selected}
                onClick={() => onSave({ theme: value })}
                className={cn(
                  "flex items-center gap-3 rounded-xl border p-3.5 text-left transition-colors",
                  selected
                    ? "border-primary bg-primary/10 text-foreground"
                    : "border-card-border bg-card text-foreground hover:bg-hover",
                )}
              >
                <div
                  className={cn(
                    "flex size-9 shrink-0 items-center justify-center rounded-lg border",
                    selected
                      ? "border-primary/40 bg-primary/15 text-primary"
                      : "border-card-border bg-panel text-foreground-subtle",
                  )}
                >
                  <Icon className="size-4" aria-hidden="true" />
                </div>
                <div className="min-w-0">
                  <div className="text-ui-base font-medium">{label}</div>
                  <div className="text-ui-sm text-foreground-subtle">
                    {description}
                  </div>
                </div>
              </button>
            );
          })}
        </div>
      </div>

      <div className="space-y-2.5">
        <div>
          <div className="text-ui-base font-medium text-foreground">
            Palette
          </div>
          <p className="mt-0.5 text-ui-sm text-foreground-subtle">
            Dracula is dark-only and overrides the mode above.
          </p>
        </div>
        <PalettePicker
          theme={currentTheme}
          palette={currentPalette}
          onChange={(palette) => onSave({ palette })}
        />
      </div>
    </div>
  );
}
