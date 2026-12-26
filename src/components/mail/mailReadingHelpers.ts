import type { AuthHeaderResult, EmailAddress } from "../../lib/tauri";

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
 * Whether this message's authentication verdict ties its `From:` header to the
 * claimed sender domain via RFC 7489 DMARC alignment.
 */
export function headerAuthenticityConfirmed(
  auth: AuthHeaderResult | null,
): boolean {
  if (!auth) return false;
  return auth.dmarc?.trim().toLowerCase() === "pass";
}
