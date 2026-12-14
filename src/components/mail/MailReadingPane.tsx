import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Archive,
  ChevronDown,
  ChevronRight,
  Download,
  Forward,
  Info,
  Mail,
  MailOpen,
  Pencil,
  Reply,
  ReplyAll,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Star,
  Trash2,
} from "lucide-react";
import {
  externalOpen,
  mailDownloadAttachment,
  type AuthHeaderResult,
  type EmailAddress,
  type MailAttachment,
  type MailMessage,
} from "../../lib/tauri";
import { useMail, draftSeedFromMessage } from "../../store/mail";
import { senderDomainOf } from "../../store/mailOptimistic";
import { replyThreadHeaders } from "../../lib/replyThreadHeaders";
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
import {
  EmailLinkHoverPreview,
  EmailLinksInspector,
} from "./EmailLinkSafetyBar";
import MailAiBar from "./MailAiBar";
import SafeEmailHtml from "./SafeEmailHtml";

function formatAddress(addr: EmailAddress): string {
  return addr.name?.trim() ? `${addr.name.trim()} <${addr.email}>` : addr.email;
}

function formatAddressList(list: EmailAddress[]): string {
  return list.map(formatAddress).join(", ");
}

function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function buildReplySubject(subject: string): string {
  return /^re:/i.test(subject.trim()) ? subject.trim() : `Re: ${subject}`;
}

function buildForwardSubject(subject: string): string {
  return /^fwd?:/i.test(subject.trim()) ? subject.trim() : `Fwd: ${subject}`;
}

/**
 * Whether this message's authentication verdict ties its `From:` header to the
 * claimed sender domain via RFC 7489 DMARC alignment.
 *
 * THE INVARIANT: `From:` is attacker-chosen. It is a display string, not evidence
 * of who sent the message, so nothing that grants a sender a privilege may key on
 * it alone. That is why the remembered-domain remote-image opt-in (a per-DOMAIN
 * decision the user made for a genuine message from that domain) is gated on
 * `dmarc=pass` — the ONLY verdict in `AuthHeaderResult` that guarantees alignment
 * with the visible `From:` domain.
 *
 * Both SPF and bare DKIM are deliberately excluded: SPF checks the envelope
 * sender, and an unaligned `dkim=pass` only proves *some* domain (such as the
 * attacker's own `d=attacker.com`) signed the message while forging
 * `From: alerts@github.com`.
 *
 * `AuthHeaderResult` carries raw RFC 8601 header fragments, and nothing upstream
 * normalizes their case (`formatAuthSummary` above prints them verbatim), so the
 * comparison is case-insensitive. A missing or non-pass DMARC verdict returns
 * `false`, leaving the manual "Load remote images" prompt standing.
 */
function headerAuthenticityConfirmed(auth: AuthHeaderResult | null): boolean {
  if (!auth) return false;
  return auth.dmarc?.trim().toLowerCase() === "pass";
}

function PlainTextBody({
  text,
  senderDomain,
  onOpenLink,
}: {
  text: string;
  senderDomain?: string | null;
  onOpenLink: (href: string) => void;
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
      />
      <pre
        data-testid="mail-plain-text-body"
        className="whitespace-pre-wrap break-words rounded-md bg-white p-3 font-sans text-ui-sm leading-relaxed text-[#1f2328]"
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
}: {
  message: MailMessage;
  expanded: boolean;
  onToggleExpand: () => void;
}) {
  const [showDetails, setShowDetails] = useState(false);
  const [downloadingBlob, setDownloadingBlob] = useState<string | null>(null);
  const allowedDomains = useMail((s) => s.settings?.remoteImageAllowedDomains);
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
        className="flex w-full items-center gap-2 rounded-lg border border-border bg-surface px-3 py-2 text-left transition-colors hover:bg-surface-hover"
      >
        <ChevronRight className="size-3.5 shrink-0 text-foreground-subtle" />
        <span className="shrink-0 text-ui-sm font-medium text-foreground">
          {senderLabel}
        </span>
        <MutedCaption className="min-w-0 flex-1 truncate">
          {message.preview}
        </MutedCaption>
        <MutedCaption className="shrink-0">
          {new Date(message.receivedAt).toLocaleString()}
        </MutedCaption>
      </button>
    );
  }

  return (
    <article
      data-testid={`mail-message-expanded-${message.id}`}
      className="flex flex-col gap-3 rounded-lg border border-border bg-card p-4"
    >
      <div className="flex items-start justify-between gap-2">
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onToggleExpand}
              className="flex items-center gap-1 text-ui-sm font-semibold text-foreground hover:underline"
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
          <div className="flex flex-wrap items-center gap-2">
            <MutedCaption className="truncate">
              To: {formatAddressList(message.to) || "Undisclosed"}
            </MutedCaption>
            {authBadge ? (
              <span
                data-testid={`mail-auth-badge-${message.id}`}
                title={authBadge.tooltip}
                className={cn(
                  "inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-ui-xs",
                  authBadge.severity === "pass" &&
                    "bg-emerald-500/10 text-emerald-400",
                  authBadge.severity === "warn" &&
                    "bg-warning/15 text-warning",
                  authBadge.severity === "neutral" &&
                    "bg-surface text-foreground-subtle",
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
                  "inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-ui-xs",
                  sig.severity === "warn" && "bg-warning/15 text-warning",
                  sig.severity === "info" &&
                    "bg-surface text-foreground-subtle",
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
        <MutedCaption className="shrink-0">
          {new Date(message.receivedAt).toLocaleString()}
        </MutedCaption>
      </div>

      {showDetails ? (
        <div
          data-testid={`mail-message-details-${message.id}`}
          className="flex flex-col gap-1 rounded-md border border-border bg-surface px-3 py-2 text-ui-sm text-foreground-subtle"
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
            <Button
              key={att.blobId}
              type="button"
              variant="outline"
              size="xs"
              disabled={downloadingBlob === att.blobId}
              onClick={() => void handleDownload(att)}
            >
              <Download className="size-3" />
              <span>{att.name || att.blobId}</span>
              <MutedCaption>({formatFileSize(att.size)})</MutedCaption>
            </Button>
          ))}
        </div>
      ) : null}

      <div className="min-w-0">
        {message.htmlBodySanitized ? (
          <SafeEmailHtml
            key={message.id}
            html={message.htmlBodySanitized}
            hasRemoteImages={message.hasRemoteImages}
            senderDomain={senderDomain}
            autoLoadRemoteImages={domainAllowed}
            onAllowRemoteImagesDomain={(domain) =>
              void useMail.getState().allowRemoteImagesDomain(domain)
            }
            onOpenLink={(href) => void externalOpen(href)}
          />
        ) : (
          <PlainTextBody
            text={message.textBody ?? message.preview}
            senderDomain={senderDomain}
            onOpenLink={(href) => void externalOpen(href)}
          />
        )}
      </div>
    </article>
  );
}

export default function MailReadingPane() {
  const activeThread = useMail((s) => s.activeThread);
  const accounts = useMail((s) => s.accounts);
  const error = useMail((s) => s.error);
  const mutateSelected = useMail((s) => s.mutateSelected);
  const openComposer = useMail((s) => s.openComposer);
  const editDraft = useMail((s) => s.editDraft);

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
        className="m-1 flex min-w-0 flex-1 flex-col items-center justify-center overflow-hidden rounded-xl bg-chat p-6 text-center"
      >
        <Mail className="mb-2 size-8 text-foreground-subtlest" />
        <MutedCaption as="p">
          {accounts.length === 0
            ? "Connect a Fastmail account in Settings to read email."
            : "Select a conversation to read."}
        </MutedCaption>
        {error ? (
          <p className="mt-2 text-ui-sm text-destructive">{error}</p>
        ) : null}
      </section>
    );
  }

  const { summary, messages } = activeThread;
  const allMessageIds = messages.map((m) => m.id);
  const allSeen = messages.every((m) => m.isSeen);
  const latest = messages[messages.length - 1];
  // A thread whose newest message is a draft IS a draft the user wrote, not a
  // message they received. `MailMessage.isDraft` has been on the wire since the
  // first commit and was read by nothing, which is why the Drafts mailbox looked
  // exactly like the Inbox and offered Reply — the wrong verb for a message that
  // already exists and just needs finishing.
  const isDraftThread = Boolean(latest?.isDraft);

  const handleReply = (all: boolean) => {
    if (!latest) return;
    // Reply on a draft means "keep writing it", not "answer it". Answering your own
    // draft composed a SECOND message (`inReplyTo: draft.id`, no `draftId`), whose
    // autosave minted a second draft and orphaned the first.
    if (latest.isDraft) {
      void editDraft(draftSeedFromMessage(latest));
      return;
    }
    const to = latest.replyTo.length > 0 ? latest.replyTo : latest.from;
    const cc = all
      ? [...latest.to, ...latest.cc].filter(
          (addr) => !to.some((t) => t.email === addr.email),
        )
      : [];
    openComposer({
      accountId: latest.accountId,
      threadId: latest.threadId,
      ...replyThreadHeaders(latest),
      to,
      cc,
      subject: buildReplySubject(latest.subject),
    });
  };

  const handleForward = () => {
    if (!latest) return;
    const quoted = latest.textBody ?? latest.preview;
    openComposer({
      accountId: latest.accountId,
      threadId: null,
      to: [],
      subject: buildForwardSubject(latest.subject),
      textBody: `\n\n---------- Forwarded message ----------\nFrom: ${formatAddressList(latest.from)}\nSubject: ${latest.subject}\n\n${quoted}`,
    });
  };

  return (
    <section
      data-testid="mail-reading-pane"
      className="m-1 flex min-w-0 flex-1 flex-col overflow-hidden rounded-xl bg-chat"
    >
      <div className="flex shrink-0 flex-wrap items-center gap-1 border-b border-border px-3 py-2">
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={() => void mutateSelected(allMessageIds, { kind: "archive" })}
        >
          <Archive className="size-3.5" />
          Archive
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={() =>
            void mutateSelected(allMessageIds, {
              kind: "setFlagged",
              flagged: !summary.isFlagged,
            })
          }
        >
          <Star
            className={cn(
              "size-3.5",
              summary.isFlagged ? "text-warning" : "text-foreground-subtle",
            )}
          />
          {summary.isFlagged ? "Unstar" : "Star"}
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={() =>
            void mutateSelected(allMessageIds, {
              kind: "markSeen",
              seen: !allSeen,
            })
          }
        >
          <MailOpen className="size-3.5" />
          {allSeen ? "Mark unread" : "Mark read"}
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={() => void mutateSelected(allMessageIds, { kind: "trash" })}
        >
          <Trash2 className="size-3.5" />
          Trash
        </Button>

        <div className="mx-1 h-4 w-px bg-border" />

        {isDraftThread ? (
          // The draft is already on the server, so the affordance that matters is
          // CONTINUING it. The Reply buttons below stay and delegate to the same
          // action, so the shortcut a user reaches for by habit cannot duplicate.
          <Button
            type="button"
            variant="ghost"
            size="sm"
            data-testid="mail-edit-draft"
            onClick={() => latest && void editDraft(draftSeedFromMessage(latest))}
          >
            <Pencil className="size-3.5" />
            Edit draft
          </Button>
        ) : null}

        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={() => handleReply(false)}
        >
          <Reply className="size-3.5" />
          Reply
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={() => handleReply(true)}
        >
          <ReplyAll className="size-3.5" />
          Reply All
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={handleForward}
        >
          <Forward className="size-3.5" />
          Forward
        </Button>

      </div>


      {/* MailAiBar slot (Task 13) */}
      <div data-testid="mail-ai-bar-slot">
        <MailAiBar />
      </div>

      {error ? (
        <div className="border-b border-border bg-destructive/10 px-4 py-1.5 text-ui-sm text-destructive">
          {error}
        </div>
      ) : null}

      <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-4 py-3">
        <h1 className="text-ui-lg font-semibold text-foreground">
          {summary.subject || "(no subject)"}
        </h1>
        {messages.map((msg) => (
          <MessageCard
            key={msg.id}
            message={msg}
            expanded={expandedIds.has(msg.id)}
            onToggleExpand={() => toggleExpanded(msg.id)}
          />
        ))}
      </div>
    </section>
  );
}
