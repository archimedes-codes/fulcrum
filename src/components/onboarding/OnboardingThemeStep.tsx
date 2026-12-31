import type { ReactElement } from "react";
import { MonitorIcon, MoonIcon, SunIcon } from "lucide-react";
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
      <p className="text-ui-base leading-6 text-foreground-subtle">
        Choose light, dark, or system mode and a color palette. Changes apply
        live right away.
      </p>

      <div className="space-y-2.5">
        <div className="m3-title-medium-emph text-foreground">Mode</div>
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
                  "m3-morph-pill flex items-center gap-3 rounded-2xl p-4 text-left focus-visible:outline-2 focus-visible:outline-primary",
                  selected
                    ? "bg-m3-secondary-container text-m3-on-secondary-container"
                    : "bg-m3-surface-low text-foreground hover:bg-m3-surface-high",
                )}
              >
                <div
                  className={cn(
                    "flex size-10 shrink-0 items-center justify-center rounded-full",
                    selected
                      ? "bg-primary text-primary-foreground"
                      : "bg-m3-surface-high text-foreground-subtle",
                  )}
                >
                  <Icon className="size-4" aria-hidden="true" />
                </div>
                <div className="min-w-0">
                  <div
                    className={cn(
                      selected ? "m3-label-large-emph" : "m3-label-large",
                    )}
                  >
                    {label}
                  </div>
                  <div className="text-ui-sm">{description}</div>
                </div>
              </button>
            );
          })}
        </div>
      </div>

      <div className="space-y-2.5">
        <div>
          <div className="m3-title-medium-emph text-foreground">Palette</div>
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
