import { useState } from "react";
import type { ReactElement } from "react";
import { ShieldCheck, Sparkles } from "lucide-react";
import { describeIpcError } from "@/lib/ipcError";
import {
  mailTestAiWriting,
  type MailSettings,
  type ModelDto,
  type ProviderConfig,
  type TestAiWritingResult,
} from "@/lib/tauri";
import { useMail } from "@/store/mail";
import { defaultMailSettings } from "@/store/mailOptimistic";
import { resolveMailAiProviderHost } from "@/components/mail/useComposeAi";
import { cn } from "@/components/lib/utils";
import { Button } from "@/components/ui/button";
import { M3LoadingIndicator } from "@/components/ui/M3LoadingIndicator";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import {
  SettingsDataRow,
  SettingsGroupCard,
  SettingsRow,
} from "./primitives";

const DEFAULT_MODEL_SENTINEL = "__default__";

const ANSWER_TOKEN_LIMITS = [
  { value: 5_000, label: "5,000" },
  { value: 10_000, label: "10,000" },
  { value: 20_000, label: "20,000" },
  { value: 50_000, label: "50,000" },
] as const;

type TryState =
  | { kind: "idle" }
  | { kind: "running" }
  | { kind: "ok"; result: TestAiWritingResult }
  | { kind: "error"; message: string };

export interface MailAiSettingsCardProps {
  models: ModelDto[];
  providers: ProviderConfig[];
  writingOnly?: boolean;
  defaultModel?: string | null;
}

export function MailAiSettingsCard({
  models,
  providers,
  writingOnly = false,
  defaultModel = null,
}: MailAiSettingsCardProps): ReactElement {
  const storedSettings = useMail((s) => s.settings);
  const saveMailSettings = useMail((s) => s.saveSettings);
  const mailSettings: MailSettings = storedSettings ?? defaultMailSettings();

  const [tryState, setTryState] = useState<TryState>({ kind: "idle" });

  const savePatch = (patch: Partial<MailSettings>) => {
    void saveMailSettings({ ...mailSettings, ...patch });
  };

  const modelKeys = models.map((m) => `${m.provider}/${m.id}`);
  const storedModel = mailSettings.mailAiModel;
  const selectValue = storedModel || DEFAULT_MODEL_SENTINEL;
  const hasStoredOutsideList =
    Boolean(storedModel) && !modelKeys.includes(storedModel!);

  const effectiveModel = storedModel ?? defaultModel ?? null;
  const resolvedHost = resolveMailAiProviderHost(effectiveModel, providers);
  const writeLikeMeDescription = resolvedHost
    ? resolvedHost.isLoopback
      ? `Matches your tone using up to 10 sent emails. Stays on this device (${resolvedHost.host}).`
      : `Matches your tone using up to 10 sanitized sent emails. Sent to ${resolvedHost.host} with your request.`
    : "Matches your tone using up to 10 sanitized sent emails when writing or rewriting mail.";

  const handleTry = async () => {
    if (tryState.kind === "running") return;
    setTryState({ kind: "running" });
    try {
      const result = await mailTestAiWriting(writingOnly ? effectiveModel : mailSettings.mailAiModel);
      setTryState({ kind: "ok", result });
    } catch (err) {
      setTryState({ kind: "error", message: describeIpcError(err) });
    }
  };

  return (
    <div data-testid="mail-ai-settings-card" className="space-y-4">
      <SettingsGroupCard>
        {!writingOnly && <>
        <SettingsRow
          settingId="models.mailAiModel"
          label="Mail AI model"
          description="Model used for composer writing help (uses your default model when unset)."
          control={
            <Select
              value={selectValue}
              onValueChange={(value) =>
                savePatch({
                  mailAiModel: value === DEFAULT_MODEL_SENTINEL ? null : value,
                })
              }
            >
              <SelectTrigger aria-label="Mail AI model" className="w-48">
                <SelectValue placeholder="Default model" />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value={DEFAULT_MODEL_SENTINEL}>
                  Default model
                </SelectItem>
                {modelKeys.map((key) => (
                  <SelectItem key={key} value={key}>
                    {key}
                  </SelectItem>
                ))}
                {hasStoredOutsideList && storedModel ? (
                  <SelectItem value={storedModel}>{storedModel}</SelectItem>
                ) : null}
              </SelectContent>
            </Select>
          }
        />

        <SettingsRow
          settingId="models.answerTokenLimit"
          label="Answer length limit"
          description="Maximum tokens generated per inline writing help response."
          controlLayout="wide"
          control={
            <div
              role="group"
              aria-label="Answer length limit"
              className="inline-flex rounded-full border border-m3-outline-variant bg-m3-surface-low p-0.5"
            >
              {ANSWER_TOKEN_LIMITS.map(({ value, label }) => {
                const active = mailSettings.answerTokenLimit === value;
                return (
                  <button
                    key={value}
                    type="button"
                    aria-pressed={active}
                    onClick={() => savePatch({ answerTokenLimit: value })}
                    className={cn(
                      "rounded-full px-2.5 py-1 text-ui-xs font-medium transition-colors m3-tabular",
                      active
                        ? "bg-m3-secondary-container text-m3-on-secondary-container"
                        : "text-foreground-subtle hover:text-foreground",
                    )}
                  >
                    {label}
                  </button>
                );
              })}
            </div>
          }
        />

        </>}
        <SettingsRow
          settingId="models.writeLikeMe"
          label="Write like me"
          description={writeLikeMeDescription}
          control={
            <Switch
              checked={mailSettings.writeLikeMe}
              aria-label="Write like me"
              onCheckedChange={(checked) => savePatch({ writeLikeMe: checked })}
            />
          }
        />

        <SettingsRow
          settingId="models.tryAiWriting"
          label="Try it"
          description={writingOnly ? `Test ${effectiveModel} with a built-in grammar sample, not your email.` : "Run a quick grammar-fix check against your Mail AI model."}
          control={
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={tryState.kind === "running"}
              onClick={() => void handleTry()}
            >
              {tryState.kind === "running" ? (
                <>
                  <M3LoadingIndicator size="sm" label="Testing AI writing" />
                  <span>Testing…</span>
                </>
              ) : (
                <>
                  <Sparkles className="size-3.5" />
                  <span>Try</span>
                </>
              )}
            </Button>
          }
          detail={
            tryState.kind === "ok" ? (
              tryState.result.cut ? (
                <p
                  data-testid="mail-ai-try-result"
                  className="text-ui-xs text-caution"
                >
                  Reached length limit ({tryState.result.modelUsed}): &ldquo;
                  {tryState.result.fixedText}&rdquo;
                </p>
              ) : (
                <p
                  data-testid="mail-ai-try-result"
                  className="text-ui-xs text-foreground"
                >
                  It works: &ldquo;{tryState.result.fixedText}&rdquo;{" "}
                  <span className="text-foreground-subtle">
                    ({tryState.result.modelUsed})
                  </span>
                </p>
              )
            ) : tryState.kind === "error" ? (
              <p
                data-testid="mail-ai-try-error"
                className="text-ui-xs text-destructive"
              >
                {tryState.message}
              </p>
            ) : null
          }
        />
      </SettingsGroupCard>

      <SettingsGroupCard>
        <SettingsDataRow>
          <div className="flex items-center gap-2 m3-title-small-emph text-foreground">
            <ShieldCheck className="size-4 text-primary" />
            <span>How it works</span>
          </div>
          <ul className="mt-2 list-disc space-y-1 pl-5 text-ui-sm leading-5 text-foreground-subtle">
            <li>
              Fulcrum talks straight to your chosen provider — there is no
              Fulcrum cloud proxy in between.
            </li>
            <li>
              Inline writing help has no tools and changes nothing in your draft
              until you click Insert or Replace.
            </li>
            <li>
              Fulcrum&apos;s agent can never send email — sending is always
              human-triggered with Undo Send protection.
            </li>
          </ul>
        </SettingsDataRow>
      </SettingsGroupCard>
    </div>
  );
}
