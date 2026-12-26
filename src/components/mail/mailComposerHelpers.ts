import {
  Bold,
  Code,
  Italic,
  Link2,
  List,
  ListOrdered,
  Quote,
} from "lucide-react";
import type { DraftAttachment, EmailAddress } from "../../lib/tauri";

export type MailFormatKind =
  | "bold"
  | "italic"
  | "code"
  | "bullet"
  | "numbered"
  | "quote"
  | "link";

export const FORMAT_ACTIONS: {
  kind: MailFormatKind;
  label: string;
  icon: typeof Bold;
}[] = [
  { kind: "bold", label: "Bold", icon: Bold },
  { kind: "italic", label: "Italic", icon: Italic },
  { kind: "code", label: "Inline code", icon: Code },
  { kind: "bullet", label: "Bullet list", icon: List },
  { kind: "numbered", label: "Numbered list", icon: ListOrdered },
  { kind: "quote", label: "Quote", icon: Quote },
  { kind: "link", label: "Insert link", icon: Link2 },
];

export function formatAddressesForInput(addresses: EmailAddress[]): string {
  return addresses
    .map((a) => (a.name?.trim() ? `${a.name.trim()} <${a.email}>` : a.email))
    .join(", ");
}

export function parseAddressInput(raw: string): EmailAddress[] {
  return raw
    .split(/[,;]/)
    .map((part) => part.trim())
    .filter(Boolean)
    .map((entry) => {
      const match = entry.match(/^(.*)<([^>]+)>$/);
      if (match) {
        const name = match[1]?.trim() || null;
        const email = match[2]?.trim() || "";
        return { name, email };
      }
      return { name: null, email: entry };
    })
    .filter((addr) => addr.email.length > 0);
}

export function formatAttachmentSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(bytes < 10 * 1024 ? 1 : 0)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function seedAttachmentsFromDraft(
  attachments: DraftAttachment[] | undefined,
  blobIds: string[],
): DraftAttachment[] {
  if (attachments && attachments.length > 0) return attachments;
  return blobIds.map((blobId) => ({
    blobId,
    name: blobId,
    mimeType: "application/octet-stream",
    size: 0,
  }));
}

export function applyMarkdownFormat(
  text: string,
  selectionStart: number,
  selectionEnd: number,
  kind: MailFormatKind,
): { nextText: string; nextStart: number; nextEnd: number } {
  const start = Math.max(0, Math.min(selectionStart, text.length));
  const end = Math.max(start, Math.min(selectionEnd, text.length));
  const selected = text.slice(start, end);
  const before = text.slice(0, start);
  const after = text.slice(end);

  const wrap = (prefix: string, suffix: string, placeholder: string) => {
    const inner = selected || placeholder;
    const nextText = `${before}${prefix}${inner}${suffix}${after}`;
    return {
      nextText,
      nextStart: start + prefix.length,
      nextEnd: start + prefix.length + inner.length,
    };
  };

  const prefixLines = (prefixFor: (index: number) => string, placeholder: string) => {
    const raw = selected || placeholder;
    const needsLeadingNewline = before.length > 0 && !before.endsWith("\n");
    const lead = needsLeadingNewline ? "\n" : "";
    const formatted = raw
      .split("\n")
      .map((line, i) => `${prefixFor(i)}${line}`)
      .join("\n");
    const nextText = `${before}${lead}${formatted}${after}`;
    const offset = start + lead.length;
    return {
      nextText,
      nextStart: offset,
      nextEnd: offset + formatted.length,
    };
  };

  switch (kind) {
    case "bold":
      return wrap("**", "**", "bold text");
    case "italic":
      return wrap("*", "*", "italic text");
    case "code":
      return wrap("`", "`", "code");
    case "bullet":
      return prefixLines(() => "- ", "List item");
    case "numbered":
      return prefixLines((i) => `${i + 1}. `, "List item");
    case "quote":
      return prefixLines(() => "> ", "Quoted text");
    case "link": {
      const label = selected || "link text";
      const inserted = `[${label}](https://)`;
      const urlStart = start + label.length + 3;
      return {
        nextText: `${before}${inserted}${after}`,
        nextStart: urlStart,
        nextEnd: urlStart + "https://".length,
      };
    }
  }
}
