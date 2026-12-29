import { useEffect, useMemo, useState, type ReactElement } from "react";
import { ArrowLeftIcon, ArrowRightIcon, XIcon } from "lucide-react";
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
      className="m-1 flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-xl bg-chat"
      data-testid="onboarding-flow"
    >
      <header className="flex items-center justify-between border-b border-border px-6 py-3">
        <div className="flex items-center gap-2.5 font-semibold">
          <FulcrumLogo className="size-5" /> Welcome to Fulcrum
        </div>
        <Button variant="ghost" onClick={close}>
          <XIcon className="size-4" />
          Skip setup
        </Button>
      </header>
      <div className="flex min-h-0 flex-1 flex-col md:flex-row">
        <nav
          aria-label="Onboarding steps"
          className="flex shrink-0 gap-1 overflow-auto bg-panel/60 p-3 md:w-52 md:flex-col"
        >
          {visible.map(({ id, shortLabel, title }, index) => (
            <div key={id} className="shrink-0">
              {(index === 0 || index === 3) && (
                <p className="mb-2 mt-4 hidden px-3 text-ui-xs font-medium uppercase tracking-wide text-foreground-subtle md:block">
                  {index === 0 ? "Get connected" : "Make it yours"}
                </p>
              )}
              <button
                type="button"
                title={title}
                aria-current={current.id === id ? "step" : undefined}
                className={cn(
                  "flex w-full items-center gap-3 whitespace-nowrap rounded-xl px-3 py-2.5 text-ui-base",
                  current.id === id
                    ? "bg-m3-secondary-container font-medium text-m3-on-secondary-container"
                    : "text-foreground-subtle hover:bg-hover",
                )}
                onClick={() => go(id)}
              >
                <span className="text-ui-xs tabular-nums">0{index + 1}</span>
                {shortLabel}
              </button>
            </div>
          ))}
        </nav>
        <main key={current.id} className="min-w-0 flex-1 overflow-y-auto">
          <div className="mx-auto max-w-3xl space-y-5 px-6 py-8">
            {!choosingAI && current.id !== "theme" && (
              <h2 className="text-xl font-semibold tracking-tight">
                {current.title}
              </h2>
            )}
            {current.id === "mail" && (
              <>
                <p>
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
                <h2 className="text-xl font-semibold tracking-tight">
                  {current.title}
                </h2>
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
                        className="flex cursor-pointer items-center gap-3 rounded-xl border border-card-border bg-panel p-4 hover:bg-hover"
                      >
                        <input
                          type="radio"
                          name="default-model"
                          checked={settings?.defaultModel === key}
                          onChange={() => update({ defaultModel: key })}
                        />
                        <span className="min-w-0 break-all">
                          {model.id}
                          <span className="block text-ui-sm text-foreground-subtle">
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
                  <blockquote key={prompt} className="rounded-xl bg-panel p-4">
                    {prompt}
                  </blockquote>
                ))}
                {account && (
                  <Button
                    variant="outline"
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
      <footer className="flex flex-wrap items-center gap-3 border-t border-border px-6 py-3">
        <Button
          variant="ghost"
          disabled={!previous}
          onClick={() => previous && go(previous.id)}
        >
          <ArrowLeftIcon className="size-4" /> Back
        </Button>
        <span className="mr-auto text-ui-sm text-foreground-subtle">
          Step {position + 1} of {visible.length}
        </span>
        {choosingAI && (
          <Button
            variant="ghost"
            onClick={() => {
              go("views", true);
            }}
          >
            Set up AI later
          </Button>
        )}
        <Button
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
          <ArrowRightIcon className="size-4" />
        </Button>
      </footer>
    </div>
  );
}
