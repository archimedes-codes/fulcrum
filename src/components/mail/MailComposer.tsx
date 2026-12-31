import { useEffect, useRef, useState } from "react";
import {
  Maximize2,
  MoreHorizontal,
  Paperclip,
  Send,
  Sparkles,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import {
  mailUploadAttachment,
  type DraftAttachment,
  type DraftInput,
} from "../../lib/tauri";
import { describeIpcError } from "../../lib/ipcError";
import { useAppMode } from "../../store/appMode";
import { useMail } from "../../store/mail";
import { IpcErrorLine } from "../IpcErrorLine";
import { cn } from "../lib/utils";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "../ui/select";
import { Textarea } from "../ui/textarea";
import {
  FORMAT_ACTIONS,
  applyMarkdownFormat,
  formatAddressesForInput,
  parseAddressInput,
  seedAttachmentsFromDraft,
  type MailFormatKind,
} from "./mailComposerHelpers";
import {
  MailComposerAttachments,
  MailComposerHeader,
} from "./MailComposerAttachments";
import { MailComposeAiCard } from "./MailComposeAiCard";
import { MailComposeAiMenu } from "./MailComposeAiMenu";
import { MailSignaturePicker } from "./MailSignaturePicker";
import { useComposeAi } from "./useComposeAi";
import {
  buildAvailableSignatures,
  detectSignatureInBody,
  insertSignatureIntoBody,
  joinQuotedReplyBody,
  replaceSignatureInBody,
  resolveDefaultSignatureForIdentity,
  splitQuotedReplyBody,
} from "../../lib/mailSignatures";

export interface MailComposerProps {
  /** Below `xl:`, brings the non-expanded composer above an overlay `MailSessionSidecar`. */
  raised?: boolean;
  onBringToFront?: () => void;
}

export default function MailComposer({
  raised = true,
  onBringToFront,
}: MailComposerProps = {}) {
  const composerDraft = useMail((s) => s.composerDraft);
  const draftAgentNotice = useMail((s) => s.draftAgentNotice);
  const composerSeed = useMail((s) => s.composerSeed);
  const identities = useMail((s) => s.identities);
  const settings = useMail((s) => s.settings);
  const closeComposer = useMail((s) => s.closeComposer);
  const discardDraft = useMail((s) => s.discardDraft);
  const saveDraft = useMail((s) => s.saveDraft);
  const queueSend = useMail((s) => s.queueSend);
  const mailSidecarOpen = useAppMode((s) => s.mailSidecarOpen);

  const [identityId, setIdentityId] = useState<string>(
    composerDraft?.identityId ?? identities[0]?.id ?? "",
  );
  const [toText, setToText] = useState(
    composerDraft ? formatAddressesForInput(composerDraft.to) : "",
  );
  const [ccText, setCcText] = useState(
    composerDraft ? formatAddressesForInput(composerDraft.cc) : "",
  );
  const [bccText, setBccText] = useState(
    composerDraft ? formatAddressesForInput(composerDraft.bcc) : "",
  );
  const [showCcBcc, setShowCcBcc] = useState(
    Boolean(
      composerDraft &&
        (composerDraft.cc.length > 0 || composerDraft.bcc.length > 0),
    ),
  );
  const [subject, setSubject] = useState(composerDraft?.subject ?? "");
  const [body, setBody] = useState(composerDraft?.textBody ?? "");
  const [attachments, setAttachments] = useState<DraftAttachment[]>(
    composerDraft
      ? seedAttachmentsFromDraft(
          composerDraft.attachments,
          composerDraft.attachmentBlobIds,
        )
      : [],
  );
  const [confirmDiscard, setConfirmDiscard] = useState(false);
  const [saveState, setSaveState] = useState<"idle" | "saving" | "saved">("idle");
  const [sending, setSending] = useState(false);
  const [uploadingCount, setUploadingCount] = useState(0);
  const [uploadError, setUploadError] = useState<string | null>(null);
  const [draggingFiles, setDraggingFiles] = useState(false);
  const [minimized, setMinimized] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [activeSignatureId, setActiveSignatureId] = useState<string | null>(
    null,
  );
  const [collapsedQuote, setCollapsedQuote] = useState<string | null>(null);
  const [quoteExpanded, setQuoteExpanded] = useState(false);

  const dirtyRef = useRef(false);
  const syncedKeyRef = useRef<string>("");
  const htmlVouchRef = useRef<{ html: string | null; text: string } | null>(null);
  const appliedSignatureBlockRef = useRef<string | null>(null);
  const signatureOverriddenRef = useRef(false);
  const bodyRef = useRef<HTMLTextAreaElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const dragDepthRef = useRef(0);

  const draftKey = composerDraft
    ? `${composerSeed}:${composerDraft.inReplyTo ?? ""}:${draftAgentNotice ? "agent" : "user"}`
    : "";

  useEffect(() => {
    if (!composerDraft) return;
    if (syncedKeyRef.current === draftKey) return;
    syncedKeyRef.current = draftKey;
    dirtyRef.current = false;
    signatureOverriddenRef.current = false;
    const initialIdentityId =
      composerDraft.identityId ?? identities[0]?.id ?? "";
    htmlVouchRef.current = composerDraft.htmlBody
      ? { html: composerDraft.htmlBody, text: composerDraft.textBody }
      : null;
    setIdentityId(initialIdentityId);
    setToText(formatAddressesForInput(composerDraft.to));
    setCcText(formatAddressesForInput(composerDraft.cc));
    setBccText(formatAddressesForInput(composerDraft.bcc));
    setShowCcBcc(composerDraft.cc.length > 0 || composerDraft.bcc.length > 0);
    setSubject(composerDraft.subject);

    // Auto-insert the identity's default signature on fresh compositions and
    // replies/forwards; leave already-saved server drafts and agent drafts as-is.
    // On fresh replies, collapse the quoted original email behind Gmail's `•••`
    // toggle so the compose box stays clean while still sending the full quote.
    if (!composerDraft.draftId && !draftAgentNotice) {
      const split = composerDraft.inReplyTo
        ? splitQuotedReplyBody(composerDraft.textBody)
        : { editable: composerDraft.textBody, quote: null };
      setCollapsedQuote(split.quote);
      setQuoteExpanded(false);
      const defaultSig = resolveDefaultSignatureForIdentity(
        initialIdentityId,
        identities,
        settings,
      );
      if (defaultSig) {
        const applied = insertSignatureIntoBody(
          split.editable,
          defaultSig.body,
        );
        setBody(applied.body);
        setActiveSignatureId(defaultSig.id);
        appliedSignatureBlockRef.current = applied.appliedBlock;
        requestAnimationFrame(() => bodyRef.current?.setSelectionRange(0, 0));
      } else {
        setBody(split.editable);
        setActiveSignatureId(null);
        appliedSignatureBlockRef.current = null;
      }
    } else {
      setCollapsedQuote(null);
      setQuoteExpanded(false);
      setBody(composerDraft.textBody);
      const detected = detectSignatureInBody(
        composerDraft.textBody,
        buildAvailableSignatures(settings, identities),
      );
      setActiveSignatureId(detected?.id ?? null);
      appliedSignatureBlockRef.current = detected?.appliedBlock ?? null;
    }

    setAttachments(
      seedAttachmentsFromDraft(
        composerDraft.attachments,
        composerDraft.attachmentBlobIds,
      ),
    );
    setSaveState("idle");
    setConfirmDiscard(false);
    setUploadError(null);
    setMinimized(false);
  }, [composerDraft, draftAgentNotice, draftKey, identities, settings]);

  const buildDraftPayload = (): DraftInput | null => {
    const current = useMail.getState().composerDraft;
    if (!current) return null;
    const fullTextBody = joinQuotedReplyBody(body, collapsedQuote);
    return {
      ...current,
      identityId: identityId || identities[0]?.id || null,
      to: parseAddressInput(toText),
      cc: parseAddressInput(ccText),
      bcc: parseAddressInput(bccText),
      subject,
      textBody: fullTextBody,
      htmlBody:
        htmlVouchRef.current !== null && htmlVouchRef.current.text === fullTextBody
          ? htmlVouchRef.current.html
          : null,
      attachmentBlobIds: attachments.map((a) => a.blobId),
      attachments,
    };
  };

  // Debounced auto-save to JMAP Draft
  useEffect(() => {
    if (!composerDraft || !dirtyRef.current || !composerDraft.accountId) return;
    const timer = window.setTimeout(() => {
      const payload = buildDraftPayload();
      if (!payload) return;
      setSaveState("saving");
      void saveDraft(payload).then((saved) => {
        if (saved) {
          dirtyRef.current = false;
          setSaveState("saved");
        } else {
          setSaveState("idle");
        }
      });
    }, 1200);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [identityId, toText, ccText, bccText, subject, body, attachments]);

  const markDirty = () => {
    dirtyRef.current = true;
    setSaveState("idle");
  };

  const handleAiSetBody = (nextBody: string) => {
    setBody(nextBody);
    const detected = detectSignatureInBody(
      nextBody,
      buildAvailableSignatures(settings, identities),
    );
    setActiveSignatureId(detected?.id ?? null);
    appliedSignatureBlockRef.current = detected?.appliedBlock ?? null;
  };

  const composeAi = useComposeAi({
    accountId: composerDraft?.accountId ?? "",
    threadId: composerDraft?.threadId ?? null,
    subject,
    to: parseAddressInput(toText).map((addr) => addr.email),
    body,
    draftKey,
    bodyRef,
    setBody: handleAiSetBody,
    markDirty,
    preserveQuotedTail: quoteExpanded || Boolean(composerDraft?.inReplyTo),
  });

  if (!composerDraft) return null;

  const hasServerDraft = Boolean(composerDraft.draftId);
  const headerTitle =
    subject.trim() || (composerDraft.inReplyTo ? "Reply" : "New Message");

  const handleDiscard = () => {
    if (hasServerDraft && !confirmDiscard) {
      setConfirmDiscard(true);
      return;
    }
    void discardDraft();
  };

  const handleSend = async () => {
    if (sending || uploadingCount > 0) return;
    const payload = buildDraftPayload();
    if (!payload) return;
    const resolvedIdentityId = payload.identityId ?? identities[0]?.id ?? "";
    if (!resolvedIdentityId) return;

    setSending(true);
    try {
      let draftEmailId = payload.draftId;
      if (!draftEmailId || dirtyRef.current) {
        const saved = await saveDraft(payload);
        if (!saved) return;
        draftEmailId = saved.draftEmailId;
        dirtyRef.current = false;
      }
      const toSummary =
        payload.to.map((addr) => addr.email).join(", ") || "recipients";
      await queueSend({
        draftEmailId,
        identityId: resolvedIdentityId,
        subject: payload.subject || "(no subject)",
        toSummary,
      });
    } finally {
      setSending(false);
    }
  };

  const uploadFiles = async (fileList: FileList | File[]) => {
    const files = Array.from(fileList);
    if (files.length === 0 || !composerDraft.accountId) return;
    setUploadError(null);
    setUploadingCount((n) => n + files.length);
    const uploaded: DraftAttachment[] = [];
    const errors: string[] = [];

    for (const file of files) {
      try {
        const buffer = await file.arrayBuffer();
        const bytes = Array.from(new Uint8Array(buffer));
        const result = await mailUploadAttachment(
          composerDraft.accountId,
          file.name || "attachment",
          file.type || "application/octet-stream",
          bytes,
        );
        uploaded.push(result);
      } catch (err) {
        errors.push(`${file.name || "File"}: ${describeIpcError(err)}`);
      } finally {
        setUploadingCount((n) => Math.max(0, n - 1));
      }
    }

    if (uploaded.length > 0) {
      markDirty();
      setAttachments((prev) => {
        const seen = new Set(prev.map((a) => a.blobId));
        return [...prev, ...uploaded.filter((u) => !seen.has(u.blobId))];
      });
    }
    if (errors.length > 0) {
      setUploadError(errors.join(" · "));
    }
  };

  const removeAttachment = (blobId: string) => {
    markDirty();
    setAttachments((prev) => prev.filter((a) => a.blobId !== blobId));
  };

  const applyFormat = (kind: MailFormatKind) => {
    const el = bodyRef.current;
    const start = el?.selectionStart ?? body.length;
    const end = el?.selectionEnd ?? body.length;
    const { nextText, nextStart, nextEnd } = applyMarkdownFormat(
      body,
      start,
      end,
      kind,
    );
    markDirty();
    setBody(nextText);
    requestAnimationFrame(() => {
      const target = bodyRef.current;
      if (!target) return;
      target.focus();
      target.setSelectionRange(nextStart, nextEnd);
    });
  };

  if (minimized) {
    return (
      <section
        data-testid="mail-composer"
        data-minimized="true"
        aria-label="Email composer"
        className={cn(
          "fixed bottom-4 z-30 flex items-center justify-between gap-2 rounded-[20px] border border-m3-outline-variant bg-popover px-4 py-2.5 shadow-xl transition-[right,width] duration-300",
          mailSidecarOpen
            ? "left-4 w-[min(20rem,calc(100vw-2rem))] xl:left-auto xl:right-[412px]"
            : "right-22 w-[min(20rem,calc(100vw-6.5rem))]",
        )}
      >
        <button
          type="button"
          onClick={() => {
            onBringToFront?.();
            setMinimized(false);
          }}
          className="flex min-w-0 flex-1 items-center gap-2 text-left"
        >
          <span className="truncate m3-title-small-emph text-foreground">
            {headerTitle}
          </span>
          {attachments.length > 0 ? (
            <span className="inline-flex shrink-0 items-center gap-0.5 rounded-full bg-m3-surface-high px-1.5 py-0.5 text-ui-xs text-foreground-subtle m3-tabular">
              <Paperclip className="size-3" />
              {attachments.length}
            </span>
          ) : null}
        </button>
        <div className="flex shrink-0 items-center gap-0.5">
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            aria-label="Restore composer"
            title="Restore"
            onClick={() => {
              onBringToFront?.();
              setMinimized(false);
            }}
          >
            <Maximize2 className="size-3" />
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            aria-label="Close composer"
            title="Close (keep draft)"
            onClick={closeComposer}
          >
            <X className="size-3.5" />
          </Button>
        </div>
      </section>
    );
  }

  return (
    <section
      data-testid="mail-composer"
      aria-label="Email composer"
      onPointerDown={onBringToFront}
      onFocusCapture={onBringToFront}
      onKeyDown={(e) => {
        if (
          (e.metaKey || e.ctrlKey) &&
          !e.shiftKey &&
          !e.altKey &&
          !e.repeat &&
          e.key.toLowerCase() === "j"
        ) {
          if (!composerDraft.accountId) return;
          e.preventDefault();
          composeAi.openMenu();
        }
      }}
      onDragEnter={(e) => {
        if (!e.dataTransfer?.types.includes("Files")) return;
        e.preventDefault();
        dragDepthRef.current += 1;
        setDraggingFiles(true);
      }}
      onDragOver={(e) => {
        if (!e.dataTransfer?.types.includes("Files")) return;
        e.preventDefault();
      }}
      onDragLeave={(e) => {
        if (!e.dataTransfer?.types.includes("Files")) return;
        e.preventDefault();
        dragDepthRef.current = Math.max(0, dragDepthRef.current - 1);
        if (dragDepthRef.current === 0) setDraggingFiles(false);
      }}
      onDrop={(e) => {
        if (!e.dataTransfer?.files?.length) return;
        e.preventDefault();
        dragDepthRef.current = 0;
        setDraggingFiles(false);
        void uploadFiles(e.dataTransfer.files);
      }}
      className={cn(
        "fixed flex flex-col overflow-hidden rounded-[28px] border border-m3-outline-variant bg-popover shadow-2xl transition-[right,width] duration-300",
        expanded ? "inset-6 z-50" : raised ? "z-40" : "z-30",
        !expanded &&
          "bottom-4 h-[min(clamp(540px,76vh,680px),calc(100vh-5rem))]",
        !expanded &&
          (mailSidecarOpen
            ? "left-4 w-[min(clamp(480px,46vw,640px),calc(100vw-2rem))] xl:left-auto xl:right-[412px] xl:w-[clamp(480px,46vw,calc(100vw-27rem))]"
            : "right-22 w-[min(clamp(560px,50vw,680px),calc(100vw-6.5rem))]"),
      )}
    >
      <MailComposerHeader
        isReply={Boolean(composerDraft.inReplyTo)}
        saveState={saveState}
        expanded={expanded}
        onMinimize={() => setMinimized(true)}
        onToggleExpand={() => setExpanded((v) => !v)}
        onClose={closeComposer}
      />

      {draftAgentNotice ? (
        <div
          data-testid="mail-composer-agent-notice"
          className="mx-5 mt-3 flex shrink-0 items-center gap-2 rounded-2xl bg-m3-tertiary-container px-3.5 py-2 text-ui-sm font-medium text-m3-on-tertiary-container"
        >
          <Sparkles className="size-3.5 shrink-0" />
          <span>Draft prepared by agent — review before sending.</span>
        </div>
      ) : null}

      <div className="grid shrink-0 grid-cols-[56px_1fr] items-center gap-x-2 gap-y-2 border-b border-m3-outline-variant/60 px-5 py-3">
        {identities.length > 0 ? (
          <>
            <label
              htmlFor="mail-composer-from"
              className="text-ui-sm text-foreground-subtle"
            >
              From
            </label>
            <Select
              value={identityId || identities[0]?.id}
              onValueChange={(val) => {
                markDirty();
                setIdentityId(val);
                if (!signatureOverriddenRef.current) {
                  const nextSig = resolveDefaultSignatureForIdentity(
                    val,
                    identities,
                    settings,
                  );
                  const next = replaceSignatureInBody(
                    body,
                    appliedSignatureBlockRef.current,
                    nextSig?.body ?? null,
                  );
                  setBody(next.body);
                  setActiveSignatureId(nextSig?.id ?? null);
                  appliedSignatureBlockRef.current = next.appliedBlock;
                }
              }}
            >
              <SelectTrigger id="mail-composer-from" className="w-full">
                <SelectValue placeholder="Select identity" />
              </SelectTrigger>
              <SelectContent>
                {identities.map((id) => (
                  <SelectItem key={id.id} value={id.id}>
                    {id.name ? `${id.name} <${id.email}>` : id.email}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </>
        ) : null}

        <label
          htmlFor="mail-composer-to"
          className="text-ui-sm text-foreground-subtle"
        >
          To
        </label>
        <div className="flex items-center gap-1.5">
          <Input
            id="mail-composer-to"
            placeholder="recipient@example.com"
            value={toText}
            onChange={(e) => {
              markDirty();
              setToText(e.target.value);
            }}
          />
          {!showCcBcc ? (
            <Button
              type="button"
              variant="ghost"
              size="xs"
              onClick={() => setShowCcBcc(true)}
            >
              Cc/Bcc
            </Button>
          ) : null}
        </div>

        {showCcBcc ? (
          <>
            <label
              htmlFor="mail-composer-cc"
              className="text-ui-sm text-foreground-subtle"
            >
              Cc
            </label>
            <Input
              id="mail-composer-cc"
              placeholder="cc@example.com"
              value={ccText}
              onChange={(e) => {
                markDirty();
                setCcText(e.target.value);
              }}
            />

            <label
              htmlFor="mail-composer-bcc"
              className="text-ui-sm text-foreground-subtle"
            >
              Bcc
            </label>
            <Input
              id="mail-composer-bcc"
              placeholder="bcc@example.com"
              value={bccText}
              onChange={(e) => {
                markDirty();
                setBccText(e.target.value);
              }}
            />
          </>
        ) : null}

        <label
          htmlFor="mail-composer-subject"
          className="text-ui-sm text-foreground-subtle"
        >
          Subject
        </label>
        <Input
          id="mail-composer-subject"
          placeholder="Subject"
          value={subject}
          onChange={(e) => {
            markDirty();
            setSubject(e.target.value);
          }}
        />
      </div>

      <div className="relative flex min-h-0 flex-1 flex-col px-5 py-3.5">
        {composeAi.card ? (
          <MailComposeAiCard
            card={composeAi.card}
            isBodyEmpty={body.trim().length === 0}
            onSubmitWords={composeAi.submitWords}
            onConfirmConsent={composeAi.confirmConsent}
            onStop={composeAi.stop}
            onRetry={composeAi.retry}
            onApply={composeAi.apply}
            onDiscard={composeAi.discard}
          />
        ) : composeAi.lastUndo ? (
          <div className="mb-2 flex shrink-0 items-center justify-end">
            <Button
              type="button"
              variant="ghost"
              size="xs"
              data-testid="mail-compose-ai-undo"
              onClick={composeAi.undoLastApply}
            >
              Undo AI edit
            </Button>
          </div>
        ) : null}
        <Textarea
          ref={bodyRef}
          id="mail-composer-body"
          aria-label="Message"
          placeholder="Write your message…"
          value={body}
          onChange={(e) => {
            markDirty();
            setBody(e.target.value);
          }}
          onKeyDown={(e) => {
            if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
              e.preventDefault();
              void handleSend();
            }
          }}
          className="h-full min-h-40 flex-1 resize-none border-0 bg-transparent p-0 shadow-none focus-visible:ring-0"
        />

        {collapsedQuote ? (
          <div className="mt-2 flex shrink-0 items-center">
            <button
              type="button"
              data-testid="mail-composer-quote-toggle"
              aria-label="Show trimmed content"
              title="Show trimmed content"
              onClick={() => {
                setBody(joinQuotedReplyBody(body, collapsedQuote));
                setCollapsedQuote(null);
                setQuoteExpanded(true);
              }}
              className="inline-flex h-5 cursor-pointer items-center justify-center rounded-full border border-m3-outline-variant/80 bg-m3-surface-high px-2 text-foreground-subtle transition-colors hover:bg-hover hover:text-foreground"
            >
              <MoreHorizontal className="size-3.5" />
            </button>
          </div>
        ) : null}

        {draggingFiles ? (
          <div
            data-testid="mail-composer-dropzone"
            className="pointer-events-none absolute inset-3 flex flex-col items-center justify-center gap-2 rounded-2xl border-2 border-dashed border-primary bg-popover/95 text-ui-sm font-medium text-foreground backdrop-blur-xs"
          >
            <Upload className="size-5 text-primary" />
            <span>Drop files to attach</span>
          </div>
        ) : null}
      </div>

      {uploadError ? (
        <div className="shrink-0 px-5 pb-2">
          <IpcErrorLine error={uploadError} />
        </div>
      ) : null}

      <MailComposerAttachments
        attachments={attachments}
        uploadingCount={uploadingCount}
        onRemove={removeAttachment}
      />

      <input
        ref={fileInputRef}
        type="file"
        multiple
        data-testid="mail-composer-file-input"
        className="hidden"
        onChange={(e) => {
          if (e.target.files?.length) {
            void uploadFiles(e.target.files);
          }
          e.target.value = "";
        }}
      />

      <footer className="flex shrink-0 items-center justify-between gap-2 border-t border-m3-outline-variant/70 px-4 py-2.5">
        <div className="flex items-center gap-0.5 rounded-full border border-m3-outline-variant/55 bg-m3-surface-low/80 p-0.5">
          <MailComposeAiMenu
            open={composeAi.menuOpen}
            onOpenChange={composeAi.setMenuOpen}
            isReplying={Boolean(composerDraft.inReplyTo)}
            disabled={!composerDraft.accountId}
            onOpenWords={composeAi.openWords}
            onRunAction={(action) => composeAi.runAction(action)}
          />
          <span
            aria-hidden="true"
            className="mx-1 h-4 w-px bg-m3-outline-variant"
          />
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            aria-label="Attach files"
            title="Attach files"
            disabled={!composerDraft.accountId}
            onClick={() => fileInputRef.current?.click()}
          >
            <Paperclip className="size-3.5" />
          </Button>
          <span
            aria-hidden="true"
            className="mx-1 h-4 w-px bg-m3-outline-variant"
          />
          {FORMAT_ACTIONS.map(({ kind, label, icon: Icon }) => (
            <Button
              key={kind}
              type="button"
              variant="ghost"
              size="icon-sm"
              aria-label={label}
              title={label}
              onClick={() => applyFormat(kind)}
            >
              <Icon className="size-3.5" />
            </Button>
          ))}
          <MailSignaturePicker
            options={buildAvailableSignatures(settings, identities)}
            activeSignatureId={activeSignatureId}
            onSelect={(sigId) => {
              signatureOverriddenRef.current = true;
              const options = buildAvailableSignatures(settings, identities);
              const chosen = sigId
                ? (options.find((opt) => opt.id === sigId) ?? null)
                : null;
              const next = replaceSignatureInBody(
                body,
                appliedSignatureBlockRef.current,
                chosen?.body ?? null,
              );
              markDirty();
              setBody(next.body);
              setActiveSignatureId(chosen?.id ?? null);
              appliedSignatureBlockRef.current = next.appliedBlock;
            }}
          />
        </div>

        <div className="flex items-center gap-2">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            data-testid="mail-composer-discard"
            onClick={handleDiscard}
          >
            <Trash2 className="size-3.5" />
            {confirmDiscard
              ? "Delete draft?"
              : hasServerDraft
                ? "Discard draft"
                : "Discard"}
          </Button>
          <Button
            type="button"
            variant="default"
            size="sm"
            disabled={sending || uploadingCount > 0}
            onClick={() => void handleSend()}
            title="Send (⌘Enter)"
            className="bg-primary px-4 font-semibold text-primary-foreground shadow-xs"
          >
            <Send className="size-3.5" />
            Send
          </Button>
        </div>
      </footer>
    </section>
  );
}
