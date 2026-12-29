import { useEffect, useMemo, useState, type ReactElement } from "react";
import {
  ArrowLeftIcon,
  ArrowRightIcon,
  Cpu,
  Mail,
  Palette,
  PenLine,
  FolderSearch,
  Sparkles,
  Boxes,
  XIcon,
} from "lucide-react";
import {
  getProviderBudget,
  listKnownProviders,
  listSessions,
  type KnownProvider,
  type ProviderBudgetRowDto,
  type ProviderConfig,
} from "@/lib/tauri";
import {
  buildAddProviderPatch,
  buildCommitProviderPatch,
  resolveThinkingLevelOptions,
  type AddProviderTemplate,
} from "@/lib/providerSettings";
import { useMail } from "@/store/mail";
import { useAppMode } from "@/store/appMode";
import AccountsSection from "@/components/settings/AccountsSection";
import SmartViewsRulesSection from "@/components/settings/SmartViewsRulesSection";
import { MailAiSettingsCard } from "@/components/settings/MailAiSettingsCard";
import { ONBOARDING_STEPS, type OnboardingStepId } from "@/lib/onboarding";
import { useSettingsDocument } from "@/hooks/useSettingsDocument";
import { useModelCatalog } from "@/store/modelCatalog";
import { useSessions } from "@/store/sessions";
import { useOnboarding } from "@/store/onboarding";
import { Button } from "@/components/ui/button";
import { FulcrumLogo } from "@/components/FulcrumLogo";
import { cn } from "@/components/lib/utils";
import OnboardingProviderStep from "./OnboardingProviderStep";
import OnboardingThemeStep from "./OnboardingThemeStep";

const stepIcons = {
  mail: Mail,
  providers: Boxes,
  model: Cpu,
  writing: PenLine,
  views: FolderSearch,
  assistant: Sparkles,
  theme: Palette,
};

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

  const catalog = useModelCatalog((s) => s.models);
  const models = useMemo(
    () =>
      catalog.filter((model) =>
        settings?.providers.some((provider) => provider.id === model.provider),
      ),
    [catalog, settings?.providers],
  );
  const account = useMail((s) => s.activeAccountId);
  const mailSettings = useMail((s) => s.settings);
  const mailError = useMail((s) => s.error);
  const skipAI = useOnboarding((s) => s.skipAI);
  const [knownProviders, setKnownProviders] = useState<KnownProvider[]>([]);
  const [budgets, setBudgets] = useState<
    Record<string, ProviderBudgetRowDto[] | undefined>
  >({});

  useEffect(() => {
    void useModelCatalog.getState().loadModels();
    // Resuming past the account screen bypasses its initial mail load.
    const mail = useMail.getState();
    if (!mail.loadedOnce && !mail.loading) void mail.loadInitial();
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
    void useModelCatalog.getState().loadModels(providerId);
  };

  const addProvider = (template?: AddProviderTemplate) => {
    if (settings === null) return;
    const { nextSettings, addedId } = buildAddProviderPatch(settings, template);
    update(nextSettings);
    useModelCatalog
      .getState()
      .loadModels(addedId)
      .catch(() => {});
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
    return useModelCatalog
      .getState()
      .loadModels(id)
      .then(() =>
        listSessions(true).then((rows) =>
          useSessions.getState().mergeRefreshedSessionRows(rows),
        ),
      )
      .catch(() => {});
  };

  const close = () => {
    dismiss();
    onFinish();
  };
  const current = ONBOARDING_STEPS[step];
  const StepIcon = stepIcons[current.id];
  const choices = models.filter((model) => model.selectable);
  const hasModel = choices.some(
    (model) => `${model.provider}/${model.id}` === settings?.defaultModel,
  );
  const ai = hasModel && !skipAI;
  const visible = ONBOARDING_STEPS.filter(
    ({ id }) =>
      ai || (id !== "writing" && id !== "assistant") || id === current.id,
  );
  const position = visible.indexOf(current);
  const go = (id: OnboardingStepId, deferAI = skipAI) => {
    setStep(
      ONBOARDING_STEPS.findIndex((s) => s.id === id),
      id === "writing" || id === "assistant" ? false : deferAI,
    );
  };
  const choosingAI = current.id === "providers" || current.id === "model";
  const next = visible[position + 1];
  const previous = visible[position - 1];

  return (
    <div
      className="m-1 flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-2xl bg-background bg-[linear-gradient(var(--m3-surface-container),var(--m3-surface-container))] text-foreground"
      data-testid="onboarding-flow"
    >
      <header className="flex items-center justify-between gap-2 px-4 py-2 md:px-6">
        <div className="m3-title-medium-emph flex items-center gap-2.5">
          <FulcrumLogo className="size-6 text-primary" /> Fulcrum
        </div>
        <Button
          className="h-12 px-4 m3-label-large"
          variant="ghost"
          onClick={close}
        >
          <XIcon className="size-4" />
          Skip setup
        </Button>
      </header>
      <div className="flex min-h-0 flex-1 flex-col md:flex-row">
        <nav
          aria-label="Onboarding steps"
          className="shrink-0 overflow-y-auto px-4 pb-2 md:w-60 md:px-3"
        >
          <select
            aria-label="Setup step"
            value={current.id}
            className="m3-label-large h-12 w-full rounded-xl bg-m3-surface-high px-4 text-foreground md:hidden"
            onChange={(event) => go(event.target.value as OnboardingStepId)}
          >
            {visible.map(({ id, shortLabel }) => (
              <option key={id} value={id}>
                {shortLabel}
              </option>
            ))}
          </select>
          {visible.map(({ id, shortLabel, title }, index) => {
            const Icon = stepIcons[id];
            return (
              <div key={id} className="hidden md:block">
                {(index === 0 || index === 3) && (
                  <p className="m3-label-medium-emph mb-2 mt-5 px-4 text-foreground">
                    {index === 0 ? "Get connected" : "Make it yours"}
                  </p>
                )}
                <button
                  type="button"
                  title={title}
                  aria-current={current.id === id ? "step" : undefined}
                  className={cn(
                    "m3-morph-pill flex min-h-12 w-full items-center gap-3 rounded-full px-4 py-2 text-left focus-visible:outline-2 focus-visible:outline-primary",
                    current.id === id
                      ? "m3-label-large-emph bg-m3-secondary-container text-m3-on-secondary-container"
                      : "m3-label-large text-foreground hover:bg-hover",
                  )}
                  onClick={() => go(id)}
                >
                  <Icon aria-hidden="true" className="size-6 shrink-0" />
                  {shortLabel}
                </button>
              </div>
            );
          })}
        </nav>
        <main
          key={current.id}
          aria-labelledby="setup-heading"
          className="min-h-0 min-w-0 flex-1 overflow-y-auto rounded-[var(--m3-shape-xl)] bg-background md:mr-3"
        >
          <div className="mx-auto max-w-3xl space-y-5 px-5 py-6 md:px-8 md:py-10 [&>p]:text-ui-base [&>p]:leading-6 [&>p]:text-foreground">
            <div
              className={cn(
                "flex items-center gap-4",
                current.id === "mail" && "flex-col text-center",
              )}
            >
              <div
                aria-hidden="true"
                className={cn(
                  "grid shrink-0 place-items-center",
                  current.id === "mail"
                    ? "size-20 rounded-[var(--m3-shape-xl)] bg-m3-primary-container text-m3-on-primary-container"
                    : cn(
                        "size-12 rounded-full",
                        choosingAI ||
                          current.id === "assistant" ||
                          current.id === "writing"
                          ? "bg-m3-tertiary-container text-m3-on-tertiary-container"
                          : "bg-m3-secondary-container text-m3-on-secondary-container",
                      ),
                )}
              >
                <StepIcon
                  className={cn(current.id === "mail" ? "size-10" : "size-6")}
                />
              </div>
              <h2
                aria-live="polite"
                id="setup-heading"
                className="m3-headline-small-emph"
              >
                {current.title}
              </h2>
            </div>
            {current.id === "mail" && (
              <>
                <p className="mx-auto max-w-md text-center">
                  Connect Fastmail to start syncing. You can keep setting up
                  while mail arrives. Only you can send email.
                </p>
                <AccountsSection connectionOnly />
              </>
            )}
            {current.id === "providers" && (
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
            {current.id === "model" && (
              <>
                <p>
                  New assistant sessions use this model. Writing help follows it
                  unless you chose a separate mail model in Settings.
                </p>
                {choices.length === 0 && (
                  <p role="status">
                    No models available yet. Connect or refresh a provider, or
                    set up AI later.
                  </p>
                )}
                <fieldset className="space-y-2">
                  <legend className="sr-only">Default model</legend>
                  {choices.map((model) => {
                    const key = `${model.provider}/${model.id}`;
                    return (
                      <label
                        key={key}
                        className={cn(
                          "m3-morph-pill flex min-h-12 cursor-pointer items-center gap-4 rounded-2xl px-4 py-3 focus-within:outline-2 focus-within:outline-primary",
                          settings?.defaultModel === key
                            ? "m3-title-medium-emph bg-m3-secondary-container text-m3-on-secondary-container"
                            : "m3-title-medium bg-m3-surface-low hover:bg-m3-surface-high",
                        )}
                      >
                        <input
                          type="radio"
                          className="size-5 shrink-0 accent-primary"
                          name="default-model"
                          checked={settings?.defaultModel === key}
                          onChange={() => update({ defaultModel: key })}
                        />
                        <span className="min-w-0 break-all">
                          {model.id}
                          <span className="block text-ui-sm font-normal">
                            {model.provider}
                          </span>
                        </span>
                      </label>
                    );
                  })}
                </fieldset>
              </>
            )}
            {current.id === "writing" && (
              <>
                <p>
                  In the composer, ask AI to write or improve a reply. Review
                  the result before inserting it. Style matching is optional.
                </p>
                {mailError && <p role="alert">{mailError}</p>}
                {settings && mailSettings ? (
                  <MailAiSettingsCard
                    writingOnly
                    models={models}
                    providers={settings.providers}
                    defaultModel={settings.defaultModel}
                  />
                ) : (
                  <p>Waiting for mail settings…</p>
                )}
              </>
            )}
            {current.id === "views" && (
              <>
                <p>
                  Smart Views are saved searches that update as mail arrives.
                  They never move your messages.
                </p>
                <p>
                  Try <code>has:attachment</code> for files or{" "}
                  <code>is:unread</code> for unread mail.{" "}
                  {ai &&
                    "Or describe a view to your AI provider and preview the results before saving."}
                </p>
                {account ? (
                  <SmartViewsRulesSection viewsOnly allowAI={ai} />
                ) : (
                  <Button variant="outline" onClick={() => go("mail")}>
                    Connect email to customize views
                  </Button>
                )}
              </>
            )}
            {current.id === "assistant" && (
              <>
                <p>
                  Open Mail Assistant from your inbox and try one of these
                  requests. Your assistant can draft, but it cannot send.
                </p>
                {[
                  "Summarize what I missed in my inbox yesterday.",
                  "Find my latest invoice and tell me when it’s due.",
                  "Draft a short reply to my most recent meeting invitation.",
                ].map((prompt) => (
                  <blockquote
                    key={prompt}
                    className="rounded-2xl bg-m3-surface-low p-4 text-ui-base"
                  >
                    {prompt}
                  </blockquote>
                ))}
                {account && (
                  <Button
                    variant="tertiary"
                    className="h-12 px-5 m3-label-large-emph"
                    onClick={() => {
                      useAppMode.getState().setMailSidecarOpen(true);
                      close();
                    }}
                  >
                    Finish and open Mail Assistant
                  </Button>
                )}
              </>
            )}
            {current.id === "theme" && (
              <OnboardingThemeStep settings={settings} onSave={update} />
            )}
          </div>
        </main>
      </div>
      <footer className="flex flex-wrap items-center gap-2 px-4 py-3 md:px-6">
        <Button
          variant="ghost"
          className="h-12 px-4 m3-label-large"
          disabled={!previous}
          onClick={() => previous && go(previous.id)}
        >
          <ArrowLeftIcon className="size-4" /> Back
        </Button>
        <span className="m3-label-medium m3-tabular mr-auto text-foreground">
          Step {position + 1} of {visible.length}
        </span>
        {choosingAI && (
          <Button
            variant="ghost"
            className="h-12 px-4 m3-label-large"
            onClick={() => {
              go("views", true);
            }}
          >
            Set up AI later
          </Button>
        )}
        <Button
          className="h-12 gap-2 px-6 m3-label-large-emph"
          disabled={current.id === "model" && !hasModel}
          onClick={() =>
            current.id === "model"
              ? go("writing")
              : next
                ? go(next.id)
                : close()
          }
        >
          {next ? "Continue" : "Open inbox"}
          <ArrowRightIcon className="size-5" />
        </Button>
      </footer>
    </div>
  );
}
