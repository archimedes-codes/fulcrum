import { useCallback, useEffect, useRef, useState } from "react";
import type { RefObject } from "react";
import { describeIpcError } from "@/lib/ipcError";
import {
  mailCancelComposeAssist,
  mailComposeAssist,
  type ComposeAssistAction,
  type ComposeAssistEvent,
  type ComposeAssistRequest,
  type ModelDto,
  type ProviderConfig,
} from "@/lib/tauri";
import {
  joinQuotedReplyBody,
  splitQuotedReplyBody,
} from "@/lib/mailSignatures";
import { useMail } from "@/store/mail";
import { defaultMailSettings } from "@/store/mailOptimistic";
import { useModelCatalog } from "@/store/modelCatalog";
import { useSettings } from "@/store/settings";

export interface PinnedSelection {
  start: number;
  end: number;
  text: string;
}

export type ComposeAiCardState =
  | { kind: "words"; mode: "reply" | "write" | "ask" }
  | { kind: "consent"; host: string; action: ComposeAssistAction }
  | { kind: "empty" }
  | {
      kind: "running";
      action: ComposeAssistAction;
      title: string;
      text: string;
      voiceCount: number | null;
      requestId: string;
    }
  | {
      kind: "done";
      action: ComposeAssistAction;
      title: string;
      text: string;
      voiceCount: number | null;
      cut: boolean;
      modelUsed: string;
    }
  | {
      kind: "error";
      action: ComposeAssistAction;
      title: string;
      message: string;
      partialText: string;
    };

export interface ComposeAiUndoState {
  prevBody: string;
  start: number;
  end: number;
}

export interface ResolvedProviderHost {
  host: string;
  hostname: string;
  isLoopback: boolean;
  providerName: string;
}

function isLoopbackHost(hostname: string): boolean {
  const normalized = hostname.toLowerCase();
  if (
    normalized === "localhost" ||
    normalized === "::1" ||
    normalized === "[::1]"
  ) {
    return true;
  }
  const match = /^127\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(normalized);
  if (!match) return false;
  return (
    Number(match[1]) <= 255 &&
    Number(match[2]) <= 255 &&
    Number(match[3]) <= 255
  );
}

export function resolveMailAiProviderHost(
  modelSpec: string | null | undefined,
  providers: readonly ProviderConfig[],
  models?: readonly Pick<ModelDto, "id" | "provider">[],
): ResolvedProviderHost | null {
  const trimmed = modelSpec?.trim();
  let explicitProviderId: string | null = null;
  if (trimmed) {
    if (trimmed.includes("/")) {
      const id = trimmed.slice(0, trimmed.indexOf("/")).trim();
      if (id) explicitProviderId = id;
    } else {
      const catalogModels = models ?? useModelCatalog.getState().models;
      const matched = catalogModels.find((m) => m.id === trimmed);
      if (matched?.provider) {
        explicitProviderId = matched.provider;
      }
    }
  }

  let provider: ProviderConfig | undefined;
  if (explicitProviderId) {
    provider = providers.find((p) => p.id === explicitProviderId);
    if (!provider) {
      return {
        host: explicitProviderId,
        hostname: explicitProviderId,
        isLoopback: false,
        providerName: explicitProviderId,
      };
    }
  } else {
    provider = providers[0];
  }

  if (!provider?.baseUrl) {
    return explicitProviderId
      ? {
          host: explicitProviderId,
          hostname: explicitProviderId,
          isLoopback: false,
          providerName: provider?.name || explicitProviderId,
        }
      : null;
  }
  try {
    const url = new URL(provider.baseUrl);
    const hostname = url.hostname.toLowerCase().replace(/^\[|\]$/g, "");
    return {
      host: url.host || hostname,
      hostname,
      isLoopback: isLoopbackHost(hostname),
      providerName: provider.name || provider.id,
    };
  } catch {
    return explicitProviderId
      ? {
          host: explicitProviderId,
          hostname: explicitProviderId,
          isLoopback: false,
          providerName: provider.name || explicitProviderId,
        }
      : null;
  }
}

export function titleForComposeAction(action: ComposeAssistAction): string {
  switch (action.kind) {
    case "reply":
      return "Reply";
    case "write":
      return "Write";
    case "improve":
      return "Improve";
    case "fixGrammar":
      return "Fix grammar";
    case "shorten":
      return "Shorten";
    case "expand":
      return "Expand";
    case "changeTone":
      switch (action.tone) {
        case "friendlier":
          return "Friendlier";
        case "moreFormal":
          return "More formal";
        case "moreDirect":
          return "More direct";
        case "moreConfident":
          return "More confident";
      }
    case "translate":
      return `Translate to ${action.language}`;
    case "ask":
      return "Ask";
  }
}

function isVoiceEligible(action: ComposeAssistAction): boolean {
  return (
    action.kind === "write" ||
    action.kind === "reply" ||
    action.kind === "improve" ||
    action.kind === "expand" ||
    action.kind === "ask"
  );
}

function isEditAction(action: ComposeAssistAction): boolean {
  return action.kind !== "write" && action.kind !== "reply";
}

export interface UseComposeAiParams {
  accountId: string;
  threadId: string | null;
  subject: string;
  to: string[];
  body: string;
  draftKey: string;
  bodyRef: RefObject<HTMLTextAreaElement | null>;
  setBody: (next: string) => void;
  markDirty: () => void;
  preserveQuotedTail?: boolean;
}

export function useComposeAi({
  accountId,
  threadId,
  subject,
  to,
  body,
  draftKey,
  bodyRef,
  setBody,
  markDirty,
  preserveQuotedTail = false,
}: UseComposeAiParams) {
  const [menuOpen, setMenuOpenState] = useState(false);
  const [pinnedSelection, setPinnedSelection] =
    useState<PinnedSelection | null>(null);
  const [card, setCard] = useState<ComposeAiCardState | null>(null);
  const [lastUndo, setLastUndo] = useState<ComposeAiUndoState | null>(null);

  const seqRef = useRef(0);
  const activeRequestIdRef = useRef<string | null>(null);
  const targetRangeRef = useRef<{ start: number; end: number } | null>(null);
  const mountedDraftKeyRef = useRef(draftKey);

  const cancelInFlight = useCallback(() => {
    const reqId = activeRequestIdRef.current;
    if (!reqId) return;
    activeRequestIdRef.current = null;
    void mailCancelComposeAssist(reqId).catch(() => {
      // Best-effort cancellation; backend ignores already-finished ids.
    });
  }, []);

  // Cancel any in-flight request on unmount or draft change, and clear card on draft switch.
  useEffect(() => {
    if (mountedDraftKeyRef.current !== draftKey) {
      mountedDraftKeyRef.current = draftKey;
      cancelInFlight();
      setCard(null);
      setMenuOpenState(false);
      setPinnedSelection(null);
      setLastUndo(null);
    }
    return () => {
      cancelInFlight();
    };
  }, [draftKey, cancelInFlight]);

  const snapshotSelection = useCallback((): PinnedSelection | null => {
    const el = bodyRef.current;
    if (!el) return null;
    const rawStart = el.selectionStart ?? 0;
    const rawEnd = el.selectionEnd ?? 0;
    const start = Math.min(rawStart, rawEnd);
    const end = Math.max(rawStart, rawEnd);
    if (start === end) return null;
    const text = body.slice(start, end);
    return text.trim().length > 0 ? { start, end, text } : null;
  }, [body, bodyRef]);

  const setMenuOpen = useCallback(
    (open: boolean) => {
      if (open) {
        setPinnedSelection(snapshotSelection());
      }
      setMenuOpenState(open);
    },
    [snapshotSelection],
  );

  const openMenu = useCallback(() => {
    setPinnedSelection(snapshotSelection());
    setMenuOpenState(true);
  }, [snapshotSelection]);

  const openWords = useCallback((mode: "reply" | "write" | "ask") => {
    setMenuOpenState(false);
    setCard({ kind: "words", mode });
  }, []);

  const runAction = useCallback(
    (action: ComposeAssistAction, opts?: { skipConsent?: boolean }) => {
      setMenuOpenState(false);

      const edit = isEditAction(action);
      const selection =
        edit && pinnedSelection && pinnedSelection.text.trim().length > 0
          ? pinnedSelection
          : null;

      if (edit) {
        const targetText = selection ? selection.text : body;
        if (targetText.trim().length === 0) {
          setCard({ kind: "empty" });
          return;
        }
      }

      const mailSettings = useMail.getState().settings ?? defaultMailSettings();
      const appSettings = useSettings.getState().settings;

      if (!opts?.skipConsent && mailSettings.writeLikeMe && isVoiceEligible(action)) {
        const effectiveModel =
          mailSettings.mailAiModel ?? appSettings?.defaultModel ?? null;
        const resolved = resolveMailAiProviderHost(
          effectiveModel,
          appSettings?.providers ?? [],
        );
        if (
          resolved &&
          !resolved.isLoopback &&
          !mailSettings.voiceAcknowledgedHosts.includes(resolved.host)
        ) {
          setCard({ kind: "consent", host: resolved.host, action });
          return;
        }
      }

      if (action.kind === "translate") {
        void useMail
          .getState()
          .saveSettings({
            ...mailSettings,
            lastTranslateLanguage: action.language,
          })
          .catch(() => {
            // Non-fatal preference persistence failure.
          });
      }

      cancelInFlight();
      targetRangeRef.current = selection
        ? { start: selection.start, end: selection.end }
        : null;

      const requestId = `compose-ai-${Date.now()}-${++seqRef.current}`;
      activeRequestIdRef.current = requestId;
      const title = titleForComposeAction(action);

      setCard({
        kind: "running",
        action,
        title,
        text: "",
        voiceCount: null,
        requestId,
      });

      const request: ComposeAssistRequest = {
        requestId,
        accountId,
        threadId,
        subject: subject || null,
        to,
        draftText: body,
        selectedText: selection ? selection.text : null,
        action,
        modelOverride: mailSettings.mailAiModel ?? null,
      };

      const onEvent = (event: ComposeAssistEvent) => {
        if (activeRequestIdRef.current !== requestId) return;
        switch (event.kind) {
          case "voiceUsed":
            setCard((prev) =>
              prev && prev.kind === "running" && prev.requestId === requestId
                ? { ...prev, voiceCount: event.count }
                : prev,
            );
            break;
          case "delta":
            setCard((prev) =>
              prev && prev.kind === "running" && prev.requestId === requestId
                ? { ...prev, text: prev.text + event.text }
                : prev,
            );
            break;
          case "done":
            activeRequestIdRef.current = null;
            setCard((prev) => {
              const voiceCount =
                prev && prev.kind === "running" ? prev.voiceCount : null;
              const fallbackText =
                prev && prev.kind === "running" ? prev.text : "";
              return {
                kind: "done",
                action,
                title,
                text: event.text || fallbackText,
                voiceCount,
                cut: event.cut,
                modelUsed: event.modelUsed,
              };
            });
            break;
          case "error":
            activeRequestIdRef.current = null;
            setCard((prev) => ({
              kind: "error",
              action,
              title,
              message: event.message,
              partialText: prev && prev.kind === "running" ? prev.text : "",
            }));
            break;
        }
      };

      void mailComposeAssist(request, onEvent).catch((err) => {
        if (activeRequestIdRef.current !== requestId) return;
        activeRequestIdRef.current = null;
        setCard((prev) => ({
          kind: "error",
          action,
          title,
          message: describeIpcError(err),
          partialText: prev && prev.kind === "running" ? prev.text : "",
        }));
      });
    },
    [accountId, threadId, subject, to, body, pinnedSelection, cancelInFlight],
  );

  const confirmConsent = useCallback(() => {
    if (!card || card.kind !== "consent") return;
    const { host, action } = card;
    const current = useMail.getState().settings ?? defaultMailSettings();
    const nextHosts = current.voiceAcknowledgedHosts.includes(host)
      ? current.voiceAcknowledgedHosts
      : [...current.voiceAcknowledgedHosts, host];
    void useMail
      .getState()
      .saveSettings({ ...current, voiceAcknowledgedHosts: nextHosts })
      .catch(() => {
        // Proceed with the user-confirmed action even if settings write fails.
      });
    runAction(action, { skipConsent: true });
  }, [card, runAction]);

  const submitWords = useCallback(
    (words: string) => {
      if (!card || card.kind !== "words") return;
      const trimmed = words.trim();
      if (card.mode === "reply") {
        runAction({ kind: "reply", instruction: trimmed || null });
        return;
      }
      if (!trimmed) return;
      if (card.mode === "write") {
        runAction({ kind: "write", instruction: trimmed });
      } else {
        runAction({ kind: "ask", instruction: trimmed });
      }
    },
    [card, runAction],
  );

  const stop = useCallback(() => {
    if (!card || card.kind !== "running") return;
    const { requestId, action, title, text } = card;
    activeRequestIdRef.current = null;
    setCard({
      kind: "error",
      action,
      title,
      message: "Stopped.",
      partialText: text,
    });
    void mailCancelComposeAssist(requestId).catch(() => {});
  }, [card]);

  const retry = useCallback(() => {
    if (!card) return;
    if (card.kind === "done" || card.kind === "error") {
      runAction(card.action, { skipConsent: true });
    }
  }, [card, runAction]);

  const discard = useCallback(() => {
    cancelInFlight();
    setCard(null);
    setMenuOpenState(false);
    bodyRef.current?.focus();
  }, [cancelInFlight, bodyRef]);

  const apply = useCallback(() => {
    if (!card || card.kind !== "done" || card.text.trim().length === 0) return;
    const range = targetRangeRef.current;
    let start = range ? Math.min(range.start, body.length) : 0;
    let end = range ? Math.min(range.end, body.length) : body.length;
    let nextBody = body.slice(0, start) + card.text + body.slice(end);
    if (!range && preserveQuotedTail) {
      const split = splitQuotedReplyBody(body);
      if (split.quote !== null) {
        start = 0;
        end = split.editable.length;
        nextBody = joinQuotedReplyBody(card.text, split.quote);
      }
    }
    const caret = start + card.text.length;

    setLastUndo({ prevBody: body, start, end });

    const el = bodyRef.current;
    if (el) {
      el.focus();
      el.setSelectionRange(start, end);
      try {
        if (typeof document.execCommand === "function") {
          document.execCommand("insertText", false, card.text);
        }
      } catch {
        // Fallback handled by React state update below.
      }
    }

    markDirty();
    setBody(nextBody);
    setCard(null);

    requestAnimationFrame(() => {
      const target = bodyRef.current;
      if (!target) return;
      target.focus();
      target.setSelectionRange(caret, caret);
    });
  }, [card, body, bodyRef, markDirty, preserveQuotedTail, setBody]);

  const undoLastApply = useCallback(() => {
    if (!lastUndo) return;
    const { prevBody } = lastUndo;
    markDirty();
    setBody(prevBody);
    setLastUndo(null);
    bodyRef.current?.focus();
  }, [lastUndo, markDirty, setBody, bodyRef]);

  return {
    menuOpen,
    setMenuOpen,
    openMenu,
    pinnedSelection,
    card,
    lastUndo,
    openWords,
    runAction,
    confirmConsent,
    submitWords,
    stop,
    retry,
    discard,
    apply,
    undoLastApply,
  };
}
