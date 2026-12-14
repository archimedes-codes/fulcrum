export type OnboardingStepId = "providers" | "theme";

export interface OnboardingStepMeta {
  id: OnboardingStepId;
  shortLabel: string;
  title: string;
}

export const ONBOARDING_STEPS: readonly OnboardingStepMeta[] = [
  { id: "providers", shortLabel: "Models", title: "Connect a model provider" },
  { id: "theme", shortLabel: "Theme", title: "Choose your theme" },
] as const;
