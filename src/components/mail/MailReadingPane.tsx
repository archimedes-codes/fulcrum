import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  AlertTriangle,
  ArrowUpDown,
  BellOff,
  ChevronDown,
  ChevronRight,
  Download,
  Forward,
  Info,
  Mail,
  Pencil,
  Reply,
  ReplyAll,
  Shield,
  ShieldAlert,
  ShieldCheck,
} from "lucide-react";
import {
  externalOpen,
  mailDownloadAttachment,
  type MailAttachment,
  type MailMessage,
} from "../../lib/tauri";
import { replyThreadHeaders } from "../../lib/replyThreadHeaders";
import { useMail, draftSeedFromMessage } from "../../store/mail";
import { useMailSmartViews } from "../../store/mailSmartViews";
import { useMailSnooze } from "../../store/mailSnooze";
import { defaultMailSettings, senderDomainOf } from "../../store/mailOptimistic";
import { ReadingTriageActions } from "./ReadingTriageActions";
import { readingMailActions } from "./mailReadingActions";
import {
  authBadgeOf,
  headerMismatchSignals,
} from "../../lib/mailHeaderSignals";
import {
  inspectEmailLink,
  tokenizePlainTextLinks,
  type InspectedEmailLink,
} from "../../lib/mailLinkSafety";
import { cn } from "../lib/utils";
import { MutedCaption } from "../MutedCaption";
import { Button } from "../ui/button";
import { Chip } from "../ui/chip";
import {
  EmailLinkHoverPreview,
  EmailLinksInspector,
} from "./EmailLinkSafetyBar";
import CategoryPickerChip from "./CategoryPickerChip";
import MailAiBar from "./MailAiBar";
import SafeEmailHtml from "./SafeEmailHtml";
import { SenderAvatar } from "./SenderAvatar";
import {
  buildForwardSubject,
  buildQuotedReplyText,
  buildReplySubject,
  extractMessagePlainText,
  formatAddressList,
  formatFileSize,
  headerAuthenticityConfirmed,
} from "./mailReadingHelpers";

function PlainTextBody({
  text,
  senderDomain,
  onOpenLink,
  headerActions,
}: {
  text: string;
  senderDomain?: string | null;
  onOpenLink: (href: string) => void;
  headerActions?: ReactNode;
}) {
  const [hoveredLink, setHoveredLink] = useState<InspectedEmailLink | null>(
    null,
  );
  const [highlightedHref, setHighlightedHref] = useState<string | null>(null);
  const [showLinks, setShowLinks] = useState(false);

  const { lines, uniqueLinks } = useMemo(() => {
    const rawLines = text.split(/\r?\n/);
    const seen = new Set<string>();
    const links: InspectedEmailLink[] = [];
    const parsedLines = rawLines.map((line) => {
      const segments = tokenizePlainTextLinks(line).map((seg) => {
        if (!seg.href) return { ...seg, info: null as InspectedEmailLink | null };
        const info = inspectEmailLink(seg.href, seg.text, senderDomain);
        if (!seen.has(seg.href)) {
          seen.add(seg.href);
          links.push(info);
        }
        return { ...seg, info };
      });
      return {
        quoted: line.trimStart().startsWith(">"),
        segments,
        empty: line.length === 0,
      };
    });
    return { lines: parsedLines, uniqueLinks: links };
  }, [text, senderDomain]);

  return (
    <div className="flex flex-col gap-2">
      <EmailLinksInspector
        links={uniqueLinks}
        open={showLinks}
        onToggleOpen={() => setShowLinks((v) => !v)}
        onOpenLink={onOpenLink}
        onHighlightHref={setHighlightedHref}
        trailingActions={headerActions}
      />
      <pre
        data-testid="mail-plain-text-body"
        className="whitespace-pre-wrap break-words rounded-xl bg-white p-4 font-sans text-ui-sm leading-relaxed text-[#1f2328]"
      >
        {lines.map((line, index) => (
          <span
            key={index}
            className={cn(
              "block",
              line.quoted ? "text-[#57606a]" : "text-[#1f2328]",
            )}
          >
            {line.empty
              ? "\u00A0"
              : line.segments.map((seg, segIdx) =>
                  seg.href && seg.info ? (
                    <button
                      key={segIdx}
                      type="button"
                      title={seg.href}
                      onClick={() => onOpenLink(seg.href!)}
                      onMouseEnter={() => setHoveredLink(seg.info)}
                      onMouseLeave={() =>
                        setHoveredLink((cur) =>
                          cur?.href === seg.href ? null : cur,
                        )
                      }
                      onFocus={() => setHoveredLink(seg.info)}
                      onBlur={() =>
                        setHoveredLink((cur) =>
                          cur?.href === seg.href ? null : cur,
                        )
                      }
                      className={cn(
                        "inline cursor-pointer rounded-xs border-0 bg-transparent p-0 font-inherit text-[#0284c7] underline decoration-[#0284c7]/60 hover:decoration-[#0284c7] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[#0284c7]",
                        highlightedHref === seg.href && "bg-sky-500/15 ring-1 ring-sky-500",
                      )}
                    >
                      {seg.text}
                    </button>
                  ) : (
                    <span key={segIdx}>{seg.text}</span>
                  ),
                )}
          </span>
        ))}
      </pre>
      {hoveredLink ? (
        <div className="sticky bottom-2 z-10">
          <EmailLinkHoverPreview link={hoveredLink} />
        </div>
      ) : null}
    </div>
  );
}

function MessageCard({
  message,
  expanded,
  onToggleExpand,
  onReply,
  onForward,
  onEditDraft,
}: {
  message: MailMessage;
  expanded: boolean;
  onToggleExpand: () => void;
  onReply: (message: MailMessage, all: boolean) => void;
  onForward: (message: MailMessage) => void;
  onEditDraft: (message: MailMessage) => void;
}) {
  const [showDetails, setShowDetails] = useState(false);
  const [downloadingBlob, setDownloadingBlob] = useState<string | null>(null);
  const allowedDomains = useMail((s) => s.settings?.remoteImageAllowedDomains);
  const remoteImagesEnabledByDefault = useMail(
    (s) => s.settings?.remoteImagesEnabledByDefault,
  );
  const senderDomain = senderDomainOf(message.from[0]?.email);
  // The remembered domain only earns anything when the auth verdict backs up the
  // `From:` header it is read from — see `headerAuthenticityConfirmed`.
  const domainAllowed =
    senderDomain !== null &&
    (allowedDomains?.includes(senderDomain) ?? false) &&
    headerAuthenticityConfirmed(message.authResults);

  const accountEmail = useMail(
    (s) => s.accounts.find((a) => a.id === message.accountId)?.email ?? null,
  );
  const authBadge = useMemo(
    () => authBadgeOf(message.authResults),
    [message.authResults],
  );
  const mismatchSignals = useMemo(
    () => headerMismatchSignals(message, accountEmail),
    [message, accountEmail],
  );
  const senderLabel =
    message.from[0]?.name?.trim() || message.from[0]?.email || "Unknown";

  const handleDownload = async (attachment: MailAttachment) => {
    setDownloadingBlob(attachment.blobId);
    try {
      const downloaded = await mailDownloadAttachment(
        message.accountId,
        attachment.blobId,
        attachment.name ?? attachment.blobId,
      );
      await externalOpen(downloaded.filePath);
    } finally {
      setDownloadingBlob(null);
    }
  };

  if (!expanded) {
    return (
      <button
        type="button"
        data-testid={`mail-message-folded-${message.id}`}
        onClick={onToggleExpand}
        className="flex w-full items-center gap-2.5 rounded-2xl bg-m3-surface-low px-4 py-2.5 text-left transition-colors duration-150 hover:bg-m3-surface-high"
      >
        <ChevronRight className="size-3.5 shrink-0 text-foreground-subtle" />
        <SenderAvatar
          name={message.from[0]?.name}
          email={message.from[0]?.email}
          size="sm"
        />
        <span className="shrink-0 m3-title-small-emph text-foreground">
          {senderLabel}
        </span>
        <MutedCaption className="min-w-0 flex-1 truncate">
          {message.preview}
        </MutedCaption>
        <MutedCaption className="shrink-0 m3-tabular">
          {new Date(message.receivedAt).toLocaleString()}
        </MutedCaption>
      </button>
    );
  }

  return (
    <article
      data-testid={`mail-message-expanded-${message.id}`}
      className="flex flex-col gap-3.5 rounded-[20px] border border-card-border bg-card p-4 sm:p-5"
    >
      <div className="flex items-start justify-between gap-3">
        <div className="flex min-w-0 flex-1 items-start gap-3">
          <SenderAvatar
            name={message.from[0]?.name}
            email={message.from[0]?.email}
            size="md"
            className="mt-0.5"
          />
          <div className="flex min-w-0 flex-1 flex-col gap-1">
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={onToggleExpand}
                className="flex items-center gap-1 m3-title-small-emph text-foreground hover:underline"
              >
                <ChevronDown className="size-3.5 shrink-0 text-foreground-subtle" />
                <span>{senderLabel}</span>
              </button>
              {message.from[0]?.email ? (
                <MutedCaption className="truncate">
                  {message.from[0].email}
                </MutedCaption>
              ) : null}
            </div>
            <div className="flex flex-wrap items-center gap-1.5">
              <MutedCaption className="truncate">
                To: {formatAddressList(message.to) || "Undisclosed"}
              </MutedCaption>
              {authBadge ? (
                <span
                  data-testid={`mail-auth-badge-${message.id}`}
                  title={authBadge.tooltip}
                  className={cn(
                    "inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-ui-xs font-medium",
                    authBadge.severity === "pass" &&
                      "bg-emerald-500/12 text-emerald-400",
                    authBadge.severity === "warn" &&
                      "bg-warning/15 text-warning",
                    authBadge.severity === "neutral" &&
                      "bg-m3-surface-high text-foreground-subtle",
                  )}
                >
                  {authBadge.severity === "pass" ? (
                    <ShieldCheck className="size-3 shrink-0" />
                  ) : authBadge.severity === "warn" ? (
                    <ShieldAlert className="size-3 shrink-0" />
                  ) : (
                    <Shield className="size-3 shrink-0" />
                  )}
                  <span>{authBadge.summary}</span>
                </span>
              ) : null}
              {mismatchSignals.map((sig) => (
                <span
                  key={sig.id}
                  data-testid={`mail-header-signal-${sig.id}`}
                  title={sig.detail}
                  className={cn(
                    "inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-ui-xs font-medium",
                    sig.severity === "warn" && "bg-warning/15 text-warning",
                    sig.severity === "info" &&
                      "bg-m3-surface-high text-foreground-subtle",
                  )}
                >
                  {sig.severity === "warn" ? (
                    <AlertTriangle className="size-3 shrink-0" />
                  ) : (
                    <Info className="size-3 shrink-0" />
                  )}
                  <span>{sig.label}</span>
                </span>
              ))}
              <Button
                type="button"
                variant="ghost"
                size="xs"
                aria-expanded={showDetails}
                onClick={() => setShowDetails((prev) => !prev)}
              >
                Details
              </Button>
            </div>
          </div>
        </div>
        <MutedCaption className="shrink-0 m3-tabular">
          {new Date(message.receivedAt).toLocaleString()}
        </MutedCaption>
      </div>

      {showDetails ? (
        <div
          data-testid={`mail-message-details-${message.id}`}
          className="flex flex-col gap-1 rounded-xl border border-m3-outline-variant/75 bg-m3-surface-low px-3.5 py-2.5 text-ui-sm text-foreground-subtle"
        >
          <div>
            <span className="font-medium text-foreground">From: </span>
            {formatAddressList(message.from)}
          </div>
          {message.replyTo.length > 0 ? (
            <div>
              <span className="font-medium text-foreground">Reply-To: </span>
              {formatAddressList(message.replyTo)}
            </div>
          ) : null}
          <div>
            <span className="font-medium text-foreground">To: </span>
            {formatAddressList(message.to)}
          </div>
          {message.cc.length > 0 ? (
            <div>
              <span className="font-medium text-foreground">Cc: </span>
              {formatAddressList(message.cc)}
            </div>
          ) : null}
          {mismatchSignals.map((sig) => (
            <div key={sig.id} className="text-ui-xs text-warning">
              {sig.detail}
            </div>
          ))}
        </div>
      ) : null}

      {message.attachments.length > 0 ? (
        <div className="flex flex-wrap gap-1.5">
          {message.attachments.map((att) => (
            <Chip
              key={att.blobId}
              variant="assist"
              disabled={downloadingBlob === att.blobId}
              onClick={() => void handleDownload(att)}
            >
              <Download className="size-3 text-foreground-subtle" />
              <span>{att.name || att.blobId}</span>
              <MutedCaption className="m3-tabular">
                ({formatFileSize(att.size)})
              </MutedCaption>
            </Chip>
          ))}
        </div>
      ) : null}

      <div className="min-w-0">
        {(() => {
          const replyActions = (
            <div
              data-testid="mail-reply-actions"
              className="flex flex-wrap items-center gap-0.5"
            >
              {message.isDraft ? (
                <Button
                  type="button"
                  variant="tonal"
                  size="xs"
                  data-testid="mail-edit-draft"
                  onClick={() => onEditDraft(message)}
                  className="rounded-l-full rounded-r-[6px] bg-m3-primary-container font-semibold text-m3-on-primary-container hover:brightness-105"
                >
                  <Pencil className="size-3" />
                  Edit draft
                </Button>
              ) : null}
              <Button
                type="button"
                variant={message.isDraft ? "secondary" : "tonal"}
                size="xs"
                onClick={() => onReply(message, false)}
                className={cn(
                  message.isDraft
                    ? "rounded-[6px] bg-m3-surface-high text-foreground hover:bg-hover"
                    : "rounded-l-full rounded-r-[6px] bg-m3-primary-container font-semibold text-m3-on-primary-container hover:brightness-105",
                )}
              >
                <Reply className="size-3" />
                Reply
              </Button>
              <Button
                type="button"
                variant="secondary"
                size="xs"
                onClick={() => onReply(message, true)}
                className="rounded-[6px] bg-m3-surface-high text-foreground hover:bg-hover"
              >
                <ReplyAll className="size-3" />
                Reply All
              </Button>
              <Button
                type="button"
                variant="secondary"
                size="xs"
                onClick={() => onForward(message)}
                className="rounded-l-[6px] rounded-r-full bg-m3-surface-high text-foreground hover:bg-hover"
              >
                <Forward className="size-3" />
                Forward
              </Button>
            </div>
          );
          return message.htmlBodySanitized ? (
            <SafeEmailHtml
              key={message.id}
              html={message.htmlBodySanitized}
              hasRemoteImages={message.hasRemoteImages}
              senderDomain={senderDomain}
              autoLoadRemoteImages={
                remoteImagesEnabledByDefault === true || domainAllowed
              }
              onAllowRemoteImagesDomain={(domain) =>
                void useMail.getState().allowRemoteImagesDomain(domain)
              }
              onOpenLink={(href) => void externalOpen(href)}
              headerActions={replyActions}
            />
          ) : (
            <PlainTextBody
              text={message.textBody ?? message.preview}
              senderDomain={senderDomain}
              onOpenLink={(href) => void externalOpen(href)}
              headerActions={replyActions}
            />
          );
        })()}
      </div>
    </article>
  );
}

export default function MailReadingPane() {
  const activeAccountId = useMail((s) => s.activeAccountId);
  const activeThread = useMail((s) => s.activeThread);
  const searchResults = useMail((s) => s.searchResults);
  const mailboxes = useMail((s) => s.mailboxes);
  const activeMailboxId = useMail((s) => s.activeMailboxId);
  const accounts = useMail((s) => s.accounts);
  const identities = useMail((s) => s.identities);
  const error = useMail((s) => s.error);
  const mutateSelected = useMail((s) => s.mutateSelected);
  const openComposer = useMail((s) => s.openComposer);
  const editDraft = useMail((s) => s.editDraft);
  const settings = useMail((s) => s.settings);
  const saveSettings = useMail((s) => s.saveSettings);
  const snoozes = useMailSnooze((s) => s.snoozes);
  const snoozedViewActive = useMailSnooze((s) => s.snoozedViewActive);
  const snoozeThread = useMailSnooze((s) => s.snoozeThread);
  const unsnoozeThread = useMailSnooze((s) => s.unsnoozeThread);
  const activeSmartViewId = useMailSmartViews((s) => s.activeSmartViewId);
  const smartViewThreads = useMailSmartViews((s) => s.threads);
  const dismissReminder = useMailSmartViews((s) => s.dismissReminder);

  const [expandedIds, setExpandedIds] = useState<Set<string>>(new Set());

  const threadId = activeThread?.summary.id ?? null;
  const latestMessageId =
    activeThread && activeThread.messages.length > 0
      ? activeThread.messages[activeThread.messages.length - 1]!.id
      : null;

  useEffect(() => {
    if (latestMessageId) {
      setExpandedIds(new Set([latestMessageId]));
    } else {
      setExpandedIds(new Set());
    }
  }, [threadId, latestMessageId]);

  const toggleExpanded = (messageId: string) => {
    setExpandedIds((prev) => {
      const next = new Set(prev);
      if (next.has(messageId)) next.delete(messageId);
      else next.add(messageId);
      return next;
    });
  };

  if (!activeThread) {
    return (
      <section
        data-testid="mail-reading-pane"
        className="m-1 flex min-w-0 flex-1 flex-col items-center justify-center overflow-hidden rounded-[20px] bg-chat p-6 text-center"
      >
        <div className="mb-3 flex size-14 items-center justify-center rounded-[20px] bg-m3-secondary-container text-m3-on-secondary-container">
          <Mail className="size-6" />
        </div>
        <p className="m3-title-medium-emph text-foreground">
          {accounts.length === 0 ? "No account connected" : "Ready to read"}
        </p>
        <MutedCaption as="p" className="mt-1 max-w-xs">
          {accounts.length === 0
            ? "Connect a Fastmail account in Settings to read email."
            : "Select a conversation to read."}
        </MutedCaption>
        {error ? (
          <p className="mt-3 rounded-xl bg-destructive/10 px-3 py-1.5 text-ui-sm text-destructive">
            {error}
          </p>
        ) : null}
      </section>
    );
  }

  const { summary, messages } = activeThread;
  const actions = readingMailActions({
    summary,
    messages,
    mailboxes,
    activeMailboxId,
    activeAccountId,
    searching: searchResults !== null,
    snoozes,
    snoozedViewActive,
    smartViewActive: activeSmartViewId !== null,
  });
  const ownEmails = new Set<string>();
  const activeAccount = accounts.find((a) => a.id === summary.accountId);
  if (activeAccount?.email) {
    ownEmails.add(activeAccount.email.trim().toLowerCase());
  }
  for (const identity of identities) {
    if (identity.accountId === summary.accountId && identity.email) {
      ownEmails.add(identity.email.trim().toLowerCase());
    }
  }
  const latestNonSelfSender = [...messages]
    .reverse()
    .map((m) => m.from[0]?.email?.trim())
    .find((email) => email && !ownEmails.has(email.toLowerCase()));
  const categorySenderEmail =
    latestNonSelfSender ??
    messages[0]?.from[0]?.email ??
    summary.participants[0]?.email ??
    null;
  const handleEditDraftMessage = (target: MailMessage) => {
    void editDraft(draftSeedFromMessage(target));
  };

  const handleReplyMessage = (target: MailMessage, all: boolean) => {
    // Reply on a draft means "keep writing it", not "answer it". Answering your own
    // draft composed a SECOND message (`inReplyTo: draft.id`, no `draftId`), whose
    // autosave minted a second draft and orphaned the first.
    if (target.isDraft) {
      void editDraft(draftSeedFromMessage(target));
      return;
    }
    const to = target.replyTo.length > 0 ? target.replyTo : target.from;
    const cc = all
      ? [...target.to, ...target.cc].filter(
          (addr) => !to.some((t) => t.email === addr.email),
        )
      : [];
    openComposer({
      accountId: target.accountId,
      threadId: target.threadId,
      ...replyThreadHeaders(target),
      to,
      cc,
      subject: buildReplySubject(target.subject),
      textBody: buildQuotedReplyText(target),
    });
  };

  const handleForwardMessage = (target: MailMessage) => {
    const quoted = extractMessagePlainText(target);
    openComposer({
      accountId: target.accountId,
      threadId: null,
      to: [],
      subject: buildForwardSubject(target.subject),
      textBody: `\n\n---------- Forwarded message ----------\nFrom: ${formatAddressList(target.from)}\nSubject: ${target.subject}\n\n${quoted}`,
    });
  };

  const threadMessageOrder = settings?.threadMessageOrder ?? "oldestFirst";
  const orderedMessages =
    threadMessageOrder === "newestFirst" ? [...messages].reverse() : messages;

  const handleToggleThreadOrder = () => {
    const nextOrder =
      threadMessageOrder === "newestFirst" ? "oldestFirst" : "newestFirst";
    void saveSettings((current) => ({
      ...(current ?? defaultMailSettings()),
      threadMessageOrder: nextOrder,
    }));
  };

  return (
    <section
      data-testid="mail-reading-pane"
      className="m-1 flex min-w-0 flex-1 flex-col overflow-hidden rounded-[20px] bg-chat"
    >
      {/* Single clean M3 action bar: borderless thread triage pills + message order toggle */}
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-m3-outline-variant/70 px-5 py-2.5">
        <ReadingTriageActions
          summary={summary}
          actions={actions}
          activeAccountId={activeAccountId}
          mutateSelected={mutateSelected}
          snoozeThread={snoozeThread}
          unsnoozeThread={unsnoozeThread}
        />
        <Button
          type="button"
          variant="ghost"
          size="xs"
          data-testid="mail-thread-order-toggle"
          onClick={handleToggleThreadOrder}
          title={
            threadMessageOrder === "newestFirst"
              ? "Showing newest message first (click for oldest first)"
              : "Showing oldest message first (click for newest first)"
          }
          className="gap-1.5 text-foreground-subtle hover:text-foreground"
        >
          <ArrowUpDown className="size-3.5" />
          <span>
            {threadMessageOrder === "newestFirst"
              ? "Newest first"
              : "Oldest first"}
          </span>
        </Button>
      </div>

      {error ? (
        <div className="border-b border-m3-outline-variant/60 bg-destructive/10 px-5 py-1.5 text-ui-sm text-destructive">
          {error}
        </div>
      ) : null}

      <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-6 py-5">
        <div className="flex flex-col gap-3">
          <div className="flex flex-wrap items-start justify-between gap-2">
            <h1 className="min-w-0 flex-1 m3-title-large-emph text-foreground">
              {summary.subject || "(no subject)"}
            </h1>
            <div className="flex flex-wrap items-center gap-1.5">
              <CategoryPickerChip
                accountId={summary.accountId}
                threadId={summary.id}
                category={summary.smartCategory}
                senderEmail={categorySenderEmail}
              />
              {smartViewThreads.find((i) => i.thread.id === summary.id)
                ?.reminder ? (
                <Chip
                  variant="assist"
                  data-testid="mail-reading-dismiss-reminder"
                  onClick={() =>
                    void dismissReminder(summary.accountId, summary.id)
                  }
                  icon={<BellOff className="size-3.5 text-foreground-subtle" />}
                >
                  Dismiss reminder
                </Chip>
              ) : null}
            </div>
          </div>
          {/* MailAiBar slot tucked directly beneath the subject as inline M3 Assist Chips */}
          <div data-testid="mail-ai-bar-slot">
            <MailAiBar />
          </div>
        </div>
        {orderedMessages.map((msg) => (
          <MessageCard
            key={msg.id}
            message={msg}
            expanded={expandedIds.has(msg.id)}
            onToggleExpand={() => toggleExpanded(msg.id)}
            onReply={handleReplyMessage}
            onForward={handleForwardMessage}
            onEditDraft={handleEditDraftMessage}
          />
        ))}
      </div>
    </section>
  );
}
