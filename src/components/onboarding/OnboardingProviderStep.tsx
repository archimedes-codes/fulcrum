import type { ReactElement } from "react";
import { CheckCircle2Icon, CpuIcon } from "lucide-react";
import type {
  AppSettings,
  KnownProvider,
  ModelDto,
  ProviderBudgetRowDto,
  ProviderConfig,
} from "@/lib/tauri";
import type { AddProviderTemplate } from "@/lib/providerSettings";
import ProviderSection from "@/components/settings/ProviderSection";

interface OnboardingProviderStepProps {
  settings: AppSettings | null;
  models: ModelDto[];
  knownProviders: KnownProvider[];
  thinkingLevelUnion: string[];
  storedLevelOutsideUnion: string | null;
  budgets: Record<string, ProviderBudgetRowDto[] | undefined>;
  onSave: (patch: Partial<AppSettings>) => void;
  onCommitField: (index: number, patch: Partial<ProviderConfig>) => void;
  onRefresh: (id: string) => Promise<void>;
  onRemove: (id: string) => void;
  onAdd: (template?: AddProviderTemplate) => void;
}

export default function OnboardingProviderStep({
  settings,
  models,
  knownProviders,
  thinkingLevelUnion,
  storedLevelOutsideUnion,
  budgets,
  onSave,
  onCommitField,
  onRefresh,
  onRemove,
  onAdd,
}: OnboardingProviderStepProps): ReactElement {
  const providerCount = settings?.providers.length ?? 0;
  const discoveredCount = models.length;

  return (
    <div className="space-y-5" data-testid="onboarding-step-providers">
      <div className="space-y-1.5">
        <div className="flex items-center gap-2 text-primary">
          <CpuIcon className="size-4" aria-hidden="true" />
          <span className="text-ui-sm font-medium">AI provider</span>
        </div>
        <h2 className="text-xl font-semibold tracking-tight text-foreground">
          Connect an AI provider
        </h2>
        <p className="text-ui-base leading-6 text-foreground-subtle">
          Sign in or enter a key, then refresh to discover models. When you use AI,
          relevant mail content may be shared with your provider.
        </p>
      </div>

      {providerCount > 0 ? (
        <div className="flex items-center gap-2 rounded-lg border border-card-border bg-panel px-3.5 py-2.5 text-ui-sm text-foreground">
          <CheckCircle2Icon
            className="size-4 shrink-0 text-primary"
            aria-hidden="true"
          />
          <span>
            {providerCount} {providerCount === 1 ? "provider" : "providers"}{" "}
            configured
            {discoveredCount > 0
              ? ` · ${discoveredCount} ${discoveredCount === 1 ? "model" : "models"} discovered`
              : " — paste your key or refresh to discover models"}
          </span>
        </div>
      ) : (
        <div className="rounded-lg border border-card-border bg-panel px-3.5 py-2.5 text-ui-sm text-foreground-subtle">
          Pick one of the providers below (or add a custom OpenAI / Anthropic
          endpoint) to get started. You can always change or add more later in{" "}
          <span className="font-medium text-foreground">Settings → Models</span>.
        </div>
      )}

      {settings === null ? (
        <div className="rounded-xl border border-card-border bg-card px-4 py-6 text-ui-base text-foreground-subtle">
          Loading provider settings…
        </div>
      ) : (
        <ProviderSection
          providersOnly
          settings={settings}
          models={models}
          knownProviders={knownProviders}
          onSave={onSave}
          thinkingLevelUnion={thinkingLevelUnion}
          storedLevelOutsideUnion={storedLevelOutsideUnion}
          onCommitField={onCommitField}
          budgets={budgets}
          onRefresh={onRefresh}
          onRemove={onRemove}
          onAdd={onAdd}
        />
      )}
    </div>
  );
}
