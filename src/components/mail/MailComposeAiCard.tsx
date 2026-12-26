import { useEffect, useRef, useState } from "react";
import { AlertTriangle, Lock, Sparkles, X } from "lucide-react";
import { useAppMode } from "@/store/appMode";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { M3LoadingIndicator } from "@/components/ui/M3LoadingIndicator";
import type { ComposeAiCardState } from "./useComposeAi";

const REPLY_QUICK_CHIPS = [
  "Accept",
  "Decline politely",
  "Ask for more time",
] as const;

export interface MailComposeAiCardProps {
  card: ComposeAiCardState;
  isBodyEmpty: boolean;
  onSubmitWords: (words: string) => void;
  onConfirmConsent: () => void;
  onStop: () => void;
  onRetry: () => void;
  onApply: () => void;
  onDiscard: () => void;
}

export function MailComposeAiCard({
  card,
  isBodyEmpty,
  onSubmitWords,
  onConfirmConsent,
  onStop,
  onRetry,
  onApply,
  onDiscard,
}: MailComposeAiCardProps) {
  const [words, setWords] = useState("");
  const cardRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (card.kind === "words") {
      setWords("");
    }
  }, [card.kind, card.kind === "words" ? card.mode : ""]);

  useEffect(() => {
    if (card.kind !== "words") {
      cardRef.current?.focus();
    }
  }, [card.kind]);

  if (card.kind === "words") {
    const isReply = card.mode === "reply";
    const heading =
      card.mode === "reply"
        ? "Reply"
        : card.mode === "write"
          ? "Write"
          : "Ask";
    const placeholder =
      card.mode === "reply"
        ? "What should the reply say? (optional)"
        : card.mode === "write"
          ? "What should this email say?"
          : "What would you like to change?";
    const canSubmit = isReply || words.trim().length > 0;

    return (
      <div
        data-testid="mail-compose-ai-card"
        className="mb-2.5 flex shrink-0 flex-col gap-2 rounded-2xl border border-m3-outline-variant bg-m3-surface-low p-3"
      >
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-ui-xs font-medium text-foreground">
            <Sparkles className="size-3.5 text-primary" />
            <span>{heading}</span>
          </div>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            aria-label="Discard"
            onClick={onDiscard}
          >
            <X className="size-3.5" />
          </Button>
        </div>

        {isReply ? (
          <div className="flex flex-wrap gap-1.5">
            {REPLY_QUICK_CHIPS.map((chip) => (
              <Button
                key={chip}
                type="button"
                variant="outline"
                size="xs"
                onClick={() => onSubmitWords(chip)}
                className="rounded-full"
              >
                {chip}
              </Button>
            ))}
          </div>
        ) : null}

        <div className="flex items-center gap-1.5">
          <Input
            autoFocus
            aria-label={heading}
            placeholder={placeholder}
            value={words}
            onChange={(e) => setWords(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && canSubmit) {
                e.preventDefault();
                onSubmitWords(words);
              } else if (e.key === "Escape") {
                e.preventDefault();
                onDiscard();
              }
            }}
            className="h-8 flex-1 text-ui-sm"
          />
          <Button
            type="button"
            variant="default"
            size="xs"
            disabled={!canSubmit}
            onClick={() => onSubmitWords(words)}
          >
            Go
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="xs"
            onClick={onDiscard}
          >
            Cancel
          </Button>
        </div>
      </div>
    );
  }

  if (card.kind === "consent") {
    return (
      <div
        ref={cardRef}
        data-testid="mail-compose-ai-card"
        tabIndex={-1}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.preventDefault();
            onDiscard();
          }
        }}
        className="mb-2.5 flex shrink-0 flex-col gap-2 rounded-2xl border border-m3-outline-variant bg-m3-surface-low p-3"
      >
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 text-ui-xs font-medium text-foreground">
            <Lock className="size-3.5 text-primary" />
            <span>Write like me</span>
          </div>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            aria-label="Discard"
            onClick={onDiscard}
          >
            <X className="size-3.5" />
          </Button>
        </div>
        <p className="text-ui-xs leading-5 text-foreground-subtle">
          Write like me sends up to 10 sanitized sent emails to{" "}
          <span className="font-medium text-foreground">{card.host}</span> with
          your request.
        </p>
        <div className="flex items-center gap-1.5">
          <Button
            type="button"
            variant="default"
            size="xs"
            onClick={onConfirmConsent}
          >
            Continue
          </Button>
          <Button type="button" variant="ghost" size="xs" onClick={onDiscard}>
            Cancel
          </Button>
        </div>
      </div>
    );
  }

  if (card.kind === "empty") {
    return (
      <div
        ref={cardRef}
        data-testid="mail-compose-ai-card"
        tabIndex={-1}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.preventDefault();
            onDiscard();
          }
        }}
        className="mb-2.5 flex shrink-0 items-center justify-between gap-2 rounded-2xl border border-m3-outline-variant bg-m3-surface-low px-3 py-2.5"
      >
        <span className="text-ui-xs text-foreground-subtle">
          Write something first, or select the text to change.
        </span>
        <Button type="button" variant="ghost" size="xs" onClick={onDiscard}>
          Dismiss
        </Button>
      </div>
    );
  }

  const canApply = card.kind === "done" && card.text.trim().length > 0;
  const applyLabel = isBodyEmpty ? "Insert" : "Replace";
  const voiceCount = card.kind !== "error" ? card.voiceCount : null;
  const modelUsed = card.kind === "done" ? card.modelUsed : null;

  return (
    <div
      ref={cardRef}
      data-testid="mail-compose-ai-card"
      tabIndex={-1}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          onDiscard();
        } else if (
          e.key === "Enter" &&
          canApply &&
          !(e.target instanceof HTMLButtonElement)
        ) {
          e.preventDefault();
          onApply();
        }
      }}
      className="mb-2.5 flex shrink-0 flex-col gap-2 rounded-2xl border border-m3-outline-variant bg-m3-surface-low p-3"
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 flex-wrap items-center gap-1.5 text-ui-xs">
          <Sparkles className="size-3.5 shrink-0 text-primary" />
          <span className="font-medium text-foreground">{card.title}</span>
          {modelUsed ? (
            <span className="truncate text-foreground-subtle">{modelUsed}</span>
          ) : null}
          {voiceCount !== null && voiceCount > 0 ? (
            <span className="text-foreground-subtle">
              · like {voiceCount} of your emails
            </span>
          ) : null}
        </div>
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          aria-label="Discard"
          onClick={onDiscard}
        >
          <X className="size-3.5" />
        </Button>
      </div>

      {card.kind === "running" && card.text.length === 0 ? (
        <div className="flex items-center gap-2 py-1 text-ui-xs text-foreground-subtle">
          <M3LoadingIndicator size="sm" label="Thinking" />
          <span>Thinking…</span>
        </div>
      ) : card.kind === "error" ? (
        <div className="flex flex-col gap-1.5">
          {card.partialText ? (
            <div
              data-testid="mail-compose-ai-output"
              className="max-h-[220px] overflow-y-auto whitespace-pre-wrap text-ui-sm text-foreground"
            >
              {card.partialText}
            </div>
          ) : null}
          <p className="text-ui-xs text-destructive">{card.message}</p>
        </div>
      ) : (
        <div
          data-testid="mail-compose-ai-output"
          className="max-h-[220px] overflow-y-auto whitespace-pre-wrap text-ui-sm text-foreground"
        >
          {card.text}
        </div>
      )}

      {card.kind === "done" && card.cut ? (
        <div
          data-testid="mail-compose-ai-cut-warning"
          className="flex items-center justify-between gap-2 rounded-xl border border-caution/40 bg-caution/10 px-2.5 py-1.5 text-ui-xs text-foreground"
        >
          <div className="flex items-center gap-1.5">
            <AlertTriangle className="size-3.5 shrink-0 text-caution" />
            <span>Response reached your answer length limit and may be cut off.</span>
          </div>
          <Button
            type="button"
            variant="ghost"
            size="xs"
            onClick={() => useAppMode.getState().requestSettingsSection("models")}
          >
            Change limit
          </Button>
        </div>
      ) : null}

      <div className="flex items-center gap-1.5">
        {card.kind !== "error" ? (
          <Button
            type="button"
            variant="default"
            size="xs"
            disabled={!canApply}
            onClick={onApply}
          >
            {applyLabel}
          </Button>
        ) : null}
        {card.kind === "running" ? (
          <Button type="button" variant="outline" size="xs" onClick={onStop}>
            Stop
          </Button>
        ) : null}
        {card.kind === "done" || card.kind === "error" ? (
          <Button type="button" variant="outline" size="xs" onClick={onRetry}>
            Try again
          </Button>
        ) : null}
        <Button type="button" variant="ghost" size="xs" onClick={onDiscard}>
          Discard
        </Button>
      </div>
    </div>
  );
}
