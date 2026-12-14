import { useCallback, useEffect, useMemo, useState, type ReactElement } from "react";
import {
  ArrowLeftIcon,
  ArrowRightIcon,
  CheckIcon,
  XIcon,
} from "lucide-react";
import {
  getProviderBudget,
  listKnownProviders,
  listModels,
  listSessions,
  type KnownProvider,
  type ModelDto,
  type ProviderBudgetRowDto,
  type ProviderConfig,
} from "@/lib/tauri";
import {
  buildAddProviderPatch,
  buildCommitProviderPatch,
  resolveThinkingLevelOptions,
  type AddProviderTemplate,
} from "@/lib/providerSettings";
import { ONBOARDING_STEPS } from "@/lib/onboarding";
import { useSettingsDocument } from "@/hooks/useSettingsDocument";
import { useModelCatalog } from "@/store/modelCatalog";
import { useSessions } from "@/store/sessions";
import { useOnboarding } from "@/store/onboarding";
import { Button } from "@/components/ui/button";
import { FulcrumLogo } from "@/components/FulcrumLogo";
import { cn } from "@/components/lib/utils";
import OnboardingProviderStep from "./OnboardingProviderStep";
import OnboardingThemeStep from "./OnboardingThemeStep";
import OnboardingWorkflowsStep from "./OnboardingWorkflowsStep";
import OnboardingSkillsStep from "./OnboardingSkillsStep";
import OnboardingSpaceStep from "./OnboardingSpaceStep";

interface OnboardingFlowProps {
  onFinish: () => void;
}

export default function OnboardingFlow({
  onFinish,
}: OnboardingFlowProps): ReactElement {
  const { settings, patch: update } = useSettingsDocument();
  const step = useOnboarding((s) => s.step);
  const setStep = useOnboarding((s) => s.setStep);
  const dismiss = useOnboarding((s) => s.dismiss);

  const [models, setModels] = useState<ModelDto[]>([]);
  const [knownProviders, setKnownProviders] = useState<KnownProvider[]>([]);
  const [budgets, setBudgets] = useState<
    Record<string, ProviderBudgetRowDto[] | undefined>
  >({});

  useEffect(() => {
    listModels()
      .then(setModels)
      .catch(() => {});
    listKnownProviders()
      .then(setKnownProviders)
      .catch(() => setKnownProviders([]));
    getProviderBudget()
      .then((all) =>
        setBudgets(
          Object.fromEntries(all.map((dto) => [dto.providerId, dto.rows])),
        ),
      )
      .catch(() => {});
  }, []);

  const { thinkingLevelUnion, storedLevelOutsideUnion } = useMemo(
    () => resolveThinkingLevelOptions(models, settings?.defaultThinkingLevel),
    [models, settings?.defaultThinkingLevel],
  );

  const commitProviderField = (
    index: number,
    patch: Partial<ProviderConfig>,
  ) => {
    if (settings === null) return;
    const { nextSettings, providerId } = buildCommitProviderPatch(
      settings,
      index,
      patch,
    );
    update(nextSettings);
    void listModels(providerId).then(setModels).catch(() => {});
  };

  const addProvider = (template?: AddProviderTemplate) => {
    if (settings === null) return;
    const { nextSettings, addedId } = buildAddProviderPatch(settings, template);
    update(nextSettings);
    useModelCatalog.getState().loadModels(addedId).catch(() => {});
  };

  const removeProvider = (id: string) => {
    if (settings === null) return;
    update({ providers: settings.providers.filter((p) => p.id !== id) });
  };

  const refreshProvider = (id: string): Promise<void> => {
    getProviderBudget(id)
      .then((all) =>
        setBudgets(
          Object.fromEntries(all.map((dto) => [dto.providerId, dto.rows])),
        ),
      )
      .catch(() => {});
    return listModels(id)
      .then(setModels)
      .then(() =>
        listSessions(true).then((rows) =>
          useSessions.getState().mergeRefreshedSessionRows(rows),
        ),
      )
      .then(() => useModelCatalog.getState().loadModels(id))
      .catch(() => {});
  };

  const cleanupSkillsSpace = useCallback(async () => {
    const { skillsSessionCwd, skillsSpaceExistedBefore } =
      useOnboarding.getState();
    if (skillsSessionCwd !== null && !skillsSpaceExistedBefore) {
      try {
        await useSessions.getState().removeSpace(skillsSessionCwd);
      } catch {
        // Best-effort cleanup of the temporary ~/.agents tab.
      }
    }
  }, []);

  const handleClose = async () => {
    await cleanupSkillsSpace();
    dismiss();
    onFinish();
  };

  const currentStep = ONBOARDING_STEPS[step] ?? ONBOARDING_STEPS[0]!;
  const isFirst = step === 0;
  const isLast = step === ONBOARDING_STEPS.length - 1;
  const isSkillsStep = currentStep.id === "skills";
  const hasProvider = (settings?.providers.length ?? 0) > 0;

  return (
    <div
      className="m-1 flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-xl bg-chat"
      data-testid="onboarding-flow"
    >
      {/* Top bar: brand + stepper + skip */}
      <header className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-b border-border bg-panel/60 px-6 py-3.5">
        <div className="flex items-center gap-2.5">
          <FulcrumLogo className="size-5 text-foreground" />
          <span className="text-ui-base font-semibold text-foreground">
            Welcome to Fulcrum
          </span>
        </div>

        <nav
          aria-label="Onboarding steps"
          className="flex flex-wrap items-center gap-1.5"
        >
          {ONBOARDING_STEPS.map((item, idx) => {
            const active = idx === step;
            const done = idx < step;
            return (
              <button
                key={item.id}
                type="button"
                aria-current={active ? "step" : undefined}
                onClick={() => setStep(idx)}
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-ui-sm transition-colors",
                  active
                    ? "border-primary bg-primary/15 font-medium text-foreground"
                    : done
                      ? "border-card-border bg-card text-foreground hover:bg-hover"
                      : "border-transparent text-foreground-subtle hover:bg-hover hover:text-foreground",
                )}
              >
                <span
                  className={cn(
                    "flex size-4 items-center justify-center rounded-full text-[11px] font-medium",
                    active
                      ? "bg-primary text-primary-foreground"
                      : done
                        ? "bg-primary/20 text-primary"
                        : "bg-panel text-foreground-subtle",
                  )}
                >
                  {done ? (
                    <CheckIcon className="size-2.5" aria-hidden="true" />
                  ) : (
                    idx + 1
                  )}
                </span>
                <span>{item.shortLabel}</span>
              </button>
            );
          })}
        </nav>

        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={() => void handleClose()}
        >
          <XIcon className="size-3.5" aria-hidden="true" />
          Skip setup
        </Button>
      </header>

      {/* Main step body */}
      <main
        className={cn(
          "flex min-h-0 flex-1 flex-col",
          isSkillsStep ? "overflow-hidden" : "overflow-y-auto",
        )}
      >
        <div
          className={cn(
            "mx-auto flex w-full flex-1 flex-col px-6 py-6",
            isSkillsStep ? "min-h-0 max-w-5xl" : "max-w-3xl",
          )}
        >
          {currentStep.id === "providers" && (
            <OnboardingProviderStep
              settings={settings}
              models={models}
              knownProviders={knownProviders}
              thinkingLevelUnion={thinkingLevelUnion}
              storedLevelOutsideUnion={storedLevelOutsideUnion}
              budgets={budgets}
              onSave={update}
              onCommitField={commitProviderField}
              onRefresh={refreshProvider}
              onRemove={removeProvider}
              onAdd={addProvider}
            />
          )}
          {currentStep.id === "theme" && (
            <OnboardingThemeStep settings={settings} onSave={update} />
          )}
          {currentStep.id === "workflows" && <OnboardingWorkflowsStep />}
          {currentStep.id === "skills" && (
            <OnboardingSkillsStep
              hasProvider={hasProvider}
              onGoToProviders={() => setStep(0)}
            />
          )}
          {currentStep.id === "space" && (
            <OnboardingSpaceStep
              onCleanupSkillsSpace={cleanupSkillsSpace}
              onComplete={onFinish}
            />
          )}
        </div>
      </main>

      {/* Footer navigation */}
      <footer className="flex shrink-0 items-center justify-between border-t border-border bg-panel/60 px-6 py-3">
        <Button
          type="button"
          variant="outline"
          disabled={isFirst}
          onClick={() => setStep(step - 1)}
        >
          <ArrowLeftIcon className="size-4" aria-hidden="true" />
          Back
        </Button>

        <span className="text-ui-sm text-foreground-subtle">
          Step {step + 1} of {ONBOARDING_STEPS.length}
        </span>

        {isLast ? (
          <Button
            type="button"
            variant="ghost"
            onClick={() => void handleClose()}
          >
            Finish later
          </Button>
        ) : (
          <Button type="button" onClick={() => setStep(step + 1)}>
            Continue
            <ArrowRightIcon className="size-4" aria-hidden="true" />
          </Button>
        )}
      </footer>
    </div>
  );
}
