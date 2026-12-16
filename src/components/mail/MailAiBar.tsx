import { useState } from "react";
import {
  ChevronDown,
  ChevronRight,
  Languages,
  PenLine,
  ShieldAlert,
  Sparkles,
  X,
} from "lucide-react";
import { useMail } from "../../store/mail";
import { cacheKey, useMailAi } from "../../store/mailAi";
import { cn } from "../lib/utils";
import { MutedCaption } from "../MutedCaption";
import { Button } from "../ui/button";
import { Chip } from "../ui/chip";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "../ui/select";

const TARGET_LANGUAGES = [
  "English",
  "Spanish",
  "French",
  "German",
  "Japanese",
  "Chinese",
  "Portuguese",
  "Italian",
  "Korean",
] as const;

export default function MailAiBar() {
  const activeThread = useMail((s) => s.activeThread);

  const summaryByThread = useMailAi((s) => s.summaryByThread);
  const translationByMessage = useMailAi((s) => s.translationByMessage);
  const phishingByMessage = useMailAi((s) => s.phishingByMessage);
  const aiLoading = useMailAi((s) => s.aiLoading);
  const aiError = useMailAi((s) => s.aiError);
  const runSummarize = useMailAi((s) => s.runSummarize);
  const runTranslate = useMailAi((s) => s.runTranslate);
  const runPhishingCheck = useMailAi((s) => s.runPhishingCheck);
  const runQuickDraft = useMailAi((s) => s.runQuickDraft);
  const escalateToMailSession = useMailAi((s) => s.escalateToMailSession);
  const clearSummary = useMailAi((s) => s.clearSummary);
  const clearTranslation = useMailAi((s) => s.clearTranslation);
  const clearPhishing = useMailAi((s) => s.clearPhishing);
  const clearError = useMailAi((s) => s.clearError);

  const [targetLang, setTargetLang] = useState<string>("English");
  const [summaryOpen, setSummaryOpen] = useState(true);
  const [translationOpen, setTranslationOpen] = useState(true);
  const [phishingOpen, setPhishingOpen] = useState(true);
  const [checkedItems, setCheckedItems] = useState<Record<string, boolean>>({});

  if (!activeThread) return null;

  const { summary: threadSummary, messages } = activeThread;
  const accountId = threadSummary.accountId;
  const threadId = threadSummary.id;
  const latestMessage =
    messages.length > 0 ? messages[messages.length - 1] : null;
  const latestMessageId = latestMessage?.id ?? null;

  // EVERY read below goes through `cacheKey(accountId, …)`. JMAP ids are short
  // opaque strings two accounts routinely mint for different objects, so a bare
  // `threadId` / `messageId` read here is how one account's summary, translation
  // or phishing verdict rendered on another account's message.
  const summaryResult = summaryByThread[cacheKey(accountId, threadId)];
  const translationResult = latestMessageId
    ? translationByMessage[cacheKey(accountId, latestMessageId)]
    : undefined;
  const phishingResult = latestMessageId
    ? phishingByMessage[cacheKey(accountId, latestMessageId)]
    : undefined;

  const summarizing = Boolean(
    aiLoading[cacheKey(accountId, `summarize:${threadId}`)],
  );
  const translating = Boolean(
    latestMessageId &&
      aiLoading[cacheKey(accountId, `translate:${latestMessageId}`)],
  );
  const checkingPhishing = Boolean(
    latestMessageId &&
      aiLoading[cacheKey(accountId, `phishing:${latestMessageId}`)],
  );
  const drafting = Boolean(
    aiLoading[cacheKey(accountId, `quickDraft:${threadId}`)],
  );

  const toggleActionItem = (key: string) => {
    setCheckedItems((prev) => ({ ...prev, [key]: !prev[key] }));
  };

  const handleEscalateSummary = () => {
    if (!summaryResult) return;
    const context = [
      `Continue helping with email thread "${threadSummary.subject || "(no subject)"}".`,
      `Summary: ${summaryResult.summary}`,
      summaryResult.actionItems.length > 0
        ? `Action items: ${summaryResult.actionItems.join("; ")}`
        : "",
    ]
      .filter(Boolean)
      .join("\n");
    void escalateToMailSession(accountId, threadId, context);
  };

  const riskBadgeClass = phishingResult
    ? cn(
        "rounded-full px-2 py-0.5 text-ui-xs font-semibold uppercase tracking-wide",
        phishingResult.riskLevel === "high" &&
          "bg-destructive text-destructive-foreground",
        phishingResult.riskLevel === "medium" &&
          "bg-caution text-foreground-inverse",
        phishingResult.riskLevel === "low" &&
          "border border-m3-outline-variant bg-surface text-foreground",
      )
    : "";

  return (
    <div
      data-testid="mail-ai-bar"
      className="flex shrink-0 flex-col gap-2.5"
    >
      {/* Inline M3 AI Assist Chips tucked beneath the thread subject — no second
          full-width bordered chrome bar competing with the action toolbar above. */}
      <div className="flex flex-wrap items-center gap-1.5">
        <Chip
          variant="aiAssist"
          disabled={summarizing}
          onClick={() => {
            setSummaryOpen(true);
            void runSummarize(accountId, threadId);
          }}
        >
          {summarizing ? (
            <M3LoadingIndicator size="sm" tone="tertiary" label="Summarizing" />
          ) : (
            <Sparkles className="size-3.5 text-m3-on-tertiary-container" />
          )}
          Summarize
        </Chip>

        <div className="flex items-center gap-0.5">
          <Chip
            variant="aiAssist"
            disabled={!latestMessageId || translating}
            onClick={() => {
              if (!latestMessageId) return;
              setTranslationOpen(true);
              void runTranslate(accountId, latestMessageId, targetLang);
            }}
            className="rounded-r-[4px]"
          >
            {translating ? (
              <M3LoadingIndicator size="sm" tone="tertiary" label="Translating" />
            ) : (
              <Languages className="size-3.5 text-m3-on-tertiary-container" />
            )}
            Translate
          </Chip>
          <Select value={targetLang} onValueChange={setTargetLang}>
            <SelectTrigger
              variant="ghost"
              size="sm"
              aria-label="Target language"
              className="h-7 rounded-l-[4px] rounded-r-[8px] border-0 bg-m3-tertiary-container/50 px-2 text-ui-xs font-medium text-m3-on-tertiary-container hover:bg-m3-tertiary-container"
            >
              <SelectValue />
            </SelectTrigger>
            <SelectContent position="popper" align="start">
              {TARGET_LANGUAGES.map((lang) => (
                <SelectItem key={lang} value={lang}>
                  {lang}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>

        <Chip
          variant="aiAssist"
          disabled={!latestMessageId || checkingPhishing}
          onClick={() => {
            if (!latestMessageId) return;
            setPhishingOpen(true);
            void runPhishingCheck(accountId, latestMessageId);
          }}
        >
          {checkingPhishing ? (
            <M3LoadingIndicator size="sm" tone="tertiary" label="Checking phishing" />
          ) : (
            <ShieldAlert className="size-3.5 text-m3-on-tertiary-container" />
          )}
          Phishing Check
        </Chip>

        <Chip
          variant="aiAssist"
          disabled={drafting}
          onClick={() => void runQuickDraft(accountId, threadId)}
        >
          {drafting ? (
            <M3LoadingIndicator size="sm" tone="tertiary" label="Drafting reply" />
          ) : (
            <PenLine className="size-3.5 text-m3-on-tertiary-container" />
          )}
          Draft reply
        </Chip>
      </div>

      {aiError ? (
        <div
          data-testid="mail-ai-error"
          className="flex items-center justify-between gap-2 rounded-xl bg-destructive/10 px-3.5 py-2 text-ui-sm text-destructive"
        >
          <span className="min-w-0 flex-1 truncate">{aiError}</span>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            aria-label="Dismiss AI error"
            onClick={clearError}
          >
            <X className="size-3" />
          </Button>
        </div>
      ) : null}

      {summaryResult || translationResult || phishingResult ? (
        <div className="flex flex-col gap-2.5">
          {summaryResult ? (
            <div
              data-testid="mail-ai-summary-card"
              className="rounded-2xl border border-card-border bg-card p-3.5"
            >
              <div className="flex items-center justify-between gap-2">
                <button
                  type="button"
                  aria-label="Toggle summary"
                  aria-expanded={summaryOpen}
                  onClick={() => setSummaryOpen((prev) => !prev)}
                  className="flex items-center gap-2 m3-title-small-emph text-foreground"
                >
                  {summaryOpen ? (
                    <ChevronDown className="size-3.5 text-foreground-subtle" />
                  ) : (
                    <ChevronRight className="size-3.5 text-foreground-subtle" />
                  )}
                  <span className="inline-flex size-5 items-center justify-center rounded-full bg-m3-tertiary-container text-m3-on-tertiary-container">
                    <Sparkles className="size-3" />
                  </span>
                  <span>Summary</span>
                </button>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  aria-label="Dismiss summary"
                  onClick={() => clearSummary(accountId, threadId)}
                >
                  <X className="size-3" />
                </Button>
              </div>
              {summaryOpen ? (
                <div className="mt-2.5 flex flex-col gap-2 text-ui-sm text-foreground">
                  <p className="leading-relaxed">{summaryResult.summary}</p>
                  {summaryResult.keyPoints.length > 0 ? (
                    <ul className="list-disc space-y-1 pl-4 text-foreground-subtle">
                      {summaryResult.keyPoints.map((point, idx) => (
                        <li key={idx}>{point}</li>
                      ))}
                    </ul>
                  ) : null}
                  {summaryResult.actionItems.length > 0 ? (
                    <div className="flex flex-col gap-1.5 rounded-xl bg-m3-surface-low/80 p-2.5">
                      <MutedCaption className="m3-label-medium uppercase tracking-wider">
                        Action items
                      </MutedCaption>
                      {summaryResult.actionItems.map((item, idx) => {
                        // Account-scoped for the same reason the caches are: the
                        // bar stays mounted across an account switch, so a bare
                        // `threadId` key would carry A's ticked checklist onto B's
                        // colliding thread id.
                        const key = cacheKey(accountId, `${threadId}:${idx}`);
                        const checked = Boolean(checkedItems[key]);
                        return (
                          <label
                            key={key}
                            className="flex cursor-pointer items-center gap-2 text-ui-sm text-foreground"
                          >
                            <input
                              type="checkbox"
                              checked={checked}
                              onChange={() => toggleActionItem(key)}
                              className="size-3.5 rounded accent-primary"
                            />
                            <span
                              className={cn(
                                checked && "line-through text-foreground-subtle",
                              )}
                            >
                              {item}
                            </span>
                          </label>
                        );
                      })}
                    </div>
                  ) : null}
                  <div className="flex justify-end pt-1">
                    <Button
                      type="button"
                      variant="tertiary"
                      size="xs"
                      onClick={handleEscalateSummary}
                    >
                      Continue in Mail Session
                    </Button>
                  </div>
                </div>
              ) : null}
            </div>
          ) : null}

          {translationResult && latestMessageId ? (
            <div
              data-testid="mail-ai-translation-card"
              className="rounded-2xl border border-card-border bg-card p-3.5"
            >
              <div className="flex items-center justify-between gap-2">
                <button
                  type="button"
                  aria-label="Toggle translation"
                  aria-expanded={translationOpen}
                  onClick={() => setTranslationOpen((prev) => !prev)}
                  className="flex items-center gap-2 m3-title-small-emph text-foreground"
                >
                  {translationOpen ? (
                    <ChevronDown className="size-3.5 text-foreground-subtle" />
                  ) : (
                    <ChevronRight className="size-3.5 text-foreground-subtle" />
                  )}
                  <span className="inline-flex size-5 items-center justify-center rounded-full bg-m3-tertiary-container text-m3-on-tertiary-container">
                    <Languages className="size-3" />
                  </span>
                  <span>Translated to {translationResult.targetLanguage}</span>
                  <span className="rounded-full border border-m3-outline-variant bg-m3-surface-low px-2 py-0.5 font-mono text-ui-xs font-normal text-foreground-subtle">
                    {translationResult.modelUsed}
                  </span>
                </button>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  aria-label="Dismiss translation"
                  onClick={() => clearTranslation(accountId, latestMessageId)}
                >
                  <X className="size-3" />
                </Button>
              </div>
              {translationOpen ? (
                <p className="mt-2.5 whitespace-pre-wrap text-ui-sm leading-relaxed text-foreground">
                  {translationResult.translatedText}
                </p>
              ) : null}
            </div>
          ) : null}

          {phishingResult && latestMessageId ? (
            <div
              data-testid="mail-ai-phishing-card"
              className="rounded-2xl border border-card-border bg-card p-3.5"
            >
              <div className="flex items-center justify-between gap-2">
                <button
                  type="button"
                  aria-label="Toggle phishing check"
                  aria-expanded={phishingOpen}
                  onClick={() => setPhishingOpen((prev) => !prev)}
                  className="flex items-center gap-2 m3-title-small-emph text-foreground"
                >
                  {phishingOpen ? (
                    <ChevronDown className="size-3.5 text-foreground-subtle" />
                  ) : (
                    <ChevronRight className="size-3.5 text-foreground-subtle" />
                  )}
                  <ShieldAlert className="size-3.5 text-foreground-subtle" />
                  <span>Phishing Check</span>
                  <span
                    data-testid="phishing-risk-badge"
                    className={riskBadgeClass}
                  >
                    {phishingResult.riskLevel}
                  </span>
                </button>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  aria-label="Dismiss phishing check"
                  onClick={() => clearPhishing(accountId, latestMessageId)}
                >
                  <X className="size-3" />
                </Button>
              </div>
              {phishingOpen ? (
                <div className="mt-2.5 flex flex-col gap-2 text-ui-sm text-foreground">
                  <p className="leading-relaxed">{phishingResult.summary}</p>
                  <div className="flex flex-wrap gap-1.5">
                    <span className="rounded-full border border-m3-outline-variant bg-m3-surface-low px-2.5 py-0.5 text-ui-xs text-foreground-subtle">
                      SPF: {phishingResult.spf ?? "unknown"}
                    </span>
                    <span className="rounded-full border border-m3-outline-variant bg-m3-surface-low px-2.5 py-0.5 text-ui-xs text-foreground-subtle">
                      DKIM: {phishingResult.dkim ?? "unknown"}
                    </span>
                    <span className="rounded-full border border-m3-outline-variant bg-m3-surface-low px-2.5 py-0.5 text-ui-xs text-foreground-subtle">
                      DMARC: {phishingResult.dmarc ?? "unknown"}
                    </span>
                  </div>
                  {phishingResult.signals.length > 0 ? (
                    <ul className="list-disc space-y-1 pl-4 text-foreground-subtle">
                      {phishingResult.signals.map((signal, idx) => (
                        <li key={idx}>{signal}</li>
                      ))}
                    </ul>
                  ) : null}
                </div>
              ) : null}
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
