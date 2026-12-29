export const ONBOARDING_STEPS = [
  { id: "mail", shortLabel: "Email account", title: "Connect your email" },
  {
    id: "providers",
    shortLabel: "AI provider",
    title: "Connect an AI provider",
  },
  { id: "model", shortLabel: "Model", title: "Choose your default model" },
  {
    id: "writing",
    shortLabel: "Writing style",
    title: "Make drafts sound like you",
  },
  {
    id: "views",
    shortLabel: "Smart Views",
    title: "Organize your inbox with Smart Views",
  },
  {
    id: "assistant",
    shortLabel: "Assistant",
    title: "Meet your mail assistant",
  },
  { id: "theme", shortLabel: "Appearance", title: "Pick your theme" },
] as const;

export type OnboardingStepId = (typeof ONBOARDING_STEPS)[number]["id"];
