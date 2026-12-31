import type {
  AuthHeaderResult,
  EmailAddress,
  MailMessage,
} from "../../lib/tauri";

export function formatAddress(addr: EmailAddress): string {
  return addr.name?.trim() ? `${addr.name.trim()} <${addr.email}>` : addr.email;
}

export function formatAddressList(list: EmailAddress[]): string {
  return list.map(formatAddress).join(", ");
}

export function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function buildReplySubject(subject: string): string {
  return /^re:/i.test(subject.trim()) ? subject.trim() : `Re: ${subject}`;
}

export function buildForwardSubject(subject: string): string {
  return /^fwd?:/i.test(subject.trim()) ? subject.trim() : `Fwd: ${subject}`;
}

/**
 * Extracts a clean plain-text body for quoting in replies and forwards,
 * falling back from `textBody` to stripped `htmlBodySanitized` to `preview`.
 */
export function extractMessagePlainText(message: MailMessage): string {
  const plain = message.textBody?.trim();
  if (plain) return message.textBody!.replace(/\r\n/g, "\n").trim();

  if (message.htmlBodySanitized) {
    const stripped = message.htmlBodySanitized
      .replace(/<\s*br\s*\/?>/gi, "\n")
      .replace(/<\/\s*(p|div|li|tr|h[1-6]|blockquote)\s*>/gi, "\n")
      .replace(/<[^>]+>/g, "")
      .replace(/&nbsp;/gi, " ")
      .replace(/&amp;/gi, "&")
      .replace(/&lt;/gi, "<")
      .replace(/&gt;/gi, ">")
      .replace(/&quot;/gi, '"')
      .replace(/&#39;/gi, "'")
      .replace(/\n{3,}/g, "\n\n")
      .trim();
    if (stripped) return stripped;
  }

  return message.preview.trim();
}

/**
 * Formats a Gmail-style quoted reply block for the given message.
 */
export function buildQuotedReplyText(message: MailMessage): string {
  const source = extractMessagePlainText(message);
  if (!source) return "";
  const sender = formatAddressList(message.from) || "Unknown";
  const dateStr = new Date(message.receivedAt).toLocaleString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
    year: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
  const quotedLines = source
    .split("\n")
    .map((line) => (line.length > 0 ? `> ${line}` : ">"))
    .join("\n");
  return `\n\nOn ${dateStr}, ${sender} wrote:\n${quotedLines}`;
}

/**
 * Whether this message's authentication verdict ties its `From:` header to the
 * claimed sender domain via RFC 7489 DMARC alignment.
 */
export function headerAuthenticityConfirmed(
  auth: AuthHeaderResult | null,
): boolean {
  if (!auth) return false;
  return auth.dmarc?.trim().toLowerCase() === "pass";
}
