import type { MailIdentity, MailSettings, MailSignature } from "@/lib/tauri";

export const NO_SIGNATURE_VALUE = "__none__";
export const SYNCED_SIGNATURE_PREFIX = "synced:";

export interface ResolvedSignatureOption {
  id: string;
  name: string;
  body: string;
  isSynced: boolean;
  identityId?: string;
}

export function generateSignatureId(): string {
  return `sig_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 7)}`;
}

/**
 * Returns all selectable signatures: user-created named signatures first,
 * followed by any non-empty provider-synced identity signatures.
 */
export function buildAvailableSignatures(
  settings: MailSettings | null | undefined,
  identities: readonly MailIdentity[],
): ResolvedSignatureOption[] {
  const options: ResolvedSignatureOption[] = (settings?.signatures ?? []).map(
    (sig: MailSignature) => ({
      id: sig.id,
      name: sig.name,
      body: sig.body,
      isSynced: false,
    }),
  );

  for (const identity of identities) {
    const trimmed = identity.textSignature.trim();
    if (!trimmed) continue;
    options.push({
      id: `${SYNCED_SIGNATURE_PREFIX}${identity.id}`,
      name: `${identity.name || identity.email} (Synced)`,
      body: trimmed,
      isSynced: true,
      identityId: identity.id,
    });
  }

  return options;
}

/**
 * Resolves the effective default signature for a sender identity.
 *
 * - `identitySignatureIds[id] === ""` explicitly disables signatures for that
 *   identity (overriding any synced provider signature).
 * - A non-empty mapped ID resolves against local + synced signatures.
 * - An absent key falls back to the identity's synced `textSignature` if set.
 */
export function resolveDefaultSignatureForIdentity(
  identityId: string | null | undefined,
  identities: readonly MailIdentity[],
  settings: MailSettings | null | undefined,
): ResolvedSignatureOption | null {
  if (!identityId) return null;
  const available = buildAvailableSignatures(settings, identities);
  const mapped = settings?.identitySignatureIds?.[identityId];

  if (mapped === "") {
    return null;
  }
  if (typeof mapped === "string" && mapped.length > 0) {
    return available.find((opt) => opt.id === mapped) ?? null;
  }

  const syncedId = `${SYNCED_SIGNATURE_PREFIX}${identityId}`;
  return available.find((opt) => opt.id === syncedId) ?? null;
}

/**
 * Normalizes a signature body and prepends the standard `-- ` RFC 3676
 * delimiter unless the signature already starts with one.
 */
export function formatSignatureBlock(rawBody: string): string {
  const normalized = rawBody.replace(/\r\n/g, "\n").trim();
  if (!normalized) return "";
  if (normalized.startsWith("-- \n") || normalized.startsWith("--\n")) {
    return normalized;
  }
  return `-- \n${normalized}`;
}

/**
 * Finds the start index of a quoted reply or forwarded message block inside a
 * plain-text composer body so signatures can be inserted above quoted text.
 */
export function findQuotedBlockIndex(body: string): number {
  const patterns: RegExp[] = [
    /(?:^|\n)On [^\n]+ wrote:\s*(?:\n|$)/,
    /(?:^|\n)-{4,}\s*Forwarded message\s*-{4,}/i,
    /(?:^|\n)>/,
  ];
  let earliest = -1;
  for (const re of patterns) {
    const match = re.exec(body);
    if (!match) continue;
    const idx = match.index;
    if (earliest === -1 || idx < earliest) {
      earliest = idx;
    }
  }
  return earliest;
}

/**
 * Splits a reply draft's plain-text body into the editable portion and the
 * quoted original message so the composer can display Gmail-style collapsible
 * quoted text (`•••`) while still persisting and sending the full body.
 */
export function splitQuotedReplyBody(textBody: string): {
  editable: string;
  quote: string | null;
} {
  const quoteIdx = findQuotedBlockIndex(textBody);
  if (quoteIdx < 0) return { editable: textBody, quote: null };
  const editable = textBody.slice(0, quoteIdx).replace(/\n+$/, "");
  const quote = textBody.slice(quoteIdx).replace(/^\n+/, "");
  return quote.length > 0 ? { editable, quote } : { editable: textBody, quote: null };
}

/**
 * Joins the editable compose body with any collapsed quoted reply text for
 * saving, sending, or expanding inline.
 */
export function joinQuotedReplyBody(
  editableBody: string,
  collapsedQuote: string | null,
): string {
  if (!collapsedQuote) return editableBody;
  if (editableBody.length === 0) return `\n\n${collapsedQuote}`;
  return `${editableBody.replace(/\n+$/, "")}\n\n${collapsedQuote}`;
}

export interface SignatureApplyResult {
  body: string;
  appliedBlock: string | null;
}

export function insertSignatureIntoBody(
  body: string,
  sigBody: string,
): SignatureApplyResult {
  const block = formatSignatureBlock(sigBody);
  if (!block) return { body, appliedBlock: null };

  const quoteIdx = findQuotedBlockIndex(body);
  if (quoteIdx >= 0) {
    const before = body.slice(0, quoteIdx).replace(/\s+$/, "");
    const after = body.slice(quoteIdx).replace(/^\n+/, "");
    const prefix = before ? `${before}\n\n` : "\n\n";
    return {
      body: `${prefix}${block}\n\n${after}`,
      appliedBlock: block,
    };
  }

  if (body.trim().length === 0) {
    return {
      body: `\n\n${block}`,
      appliedBlock: block,
    };
  }

  const trimmedEnd = body.replace(/\s+$/, "");
  return {
    body: `${trimmedEnd}\n\n${block}`,
    appliedBlock: block,
  };
}

function findSignatureInEditableRegion(
  body: string,
  signatureBlock: string,
): number {
  const quoteIdx = findQuotedBlockIndex(body);
  const editable = quoteIdx >= 0 ? body.slice(0, quoteIdx) : body;
  return editable.indexOf(signatureBlock);
}

/**
 * Detects whether the editable portion of a composer body (above any quoted or
 * forwarded block) already contains one of the known signatures, so reopened
 * drafts and AI body replacements keep signature picker tracking in sync.
 */
export function detectSignatureInBody(
  body: string,
  options: readonly ResolvedSignatureOption[],
): { id: string; appliedBlock: string } | null {
  const quoteIdx = findQuotedBlockIndex(body);
  const editable = quoteIdx >= 0 ? body.slice(0, quoteIdx) : body;
  let best: { id: string; appliedBlock: string; idx: number } | null = null;

  for (const option of options) {
    const block = formatSignatureBlock(option.body);
    if (!block) continue;
    let searchFrom = 0;
    while (searchFrom <= editable.length) {
      const idx = editable.indexOf(block, searchFrom);
      if (idx === -1) break;
      const beforeOk = idx === 0 || editable[idx - 1] === "\n";
      const afterIdx = idx + block.length;
      const afterOk = afterIdx === editable.length || editable[afterIdx] === "\n";
      if (beforeOk && afterOk) {
        if (
          !best ||
          idx > best.idx ||
          (idx === best.idx && block.length > best.appliedBlock.length)
        ) {
          best = { id: option.id, appliedBlock: block, idx };
        }
      }
      searchFrom = idx + 1;
    }
  }

  return best ? { id: best.id, appliedBlock: best.appliedBlock } : null;
}

export function removeSignatureFromBody(
  body: string,
  previousAppliedBlock: string | null,
): string {
  if (!previousAppliedBlock) return body;
  const idx = findSignatureInEditableRegion(body, previousAppliedBlock);
  if (idx === -1) return body;

  const before = body.slice(0, idx).replace(/\n+$/, "");
  const after = body
    .slice(idx + previousAppliedBlock.length)
    .replace(/^\n+/, "");

  if (!before && !after) return "";
  if (!before) return `\n\n${after}`;
  if (!after) return before;
  return `${before}\n\n${after}`;
}

export function replaceSignatureInBody(
  body: string,
  previousAppliedBlock: string | null,
  nextSigBody: string | null,
): SignatureApplyResult {
  if (!nextSigBody || !nextSigBody.trim()) {
    return {
      body: removeSignatureFromBody(body, previousAppliedBlock),
      appliedBlock: null,
    };
  }

  const nextBlock = formatSignatureBlock(nextSigBody);
  if (!nextBlock) {
    return {
      body: removeSignatureFromBody(body, previousAppliedBlock),
      appliedBlock: null,
    };
  }

  if (previousAppliedBlock) {
    const idx = findSignatureInEditableRegion(body, previousAppliedBlock);
    if (idx !== -1) {
      return {
        body:
          body.slice(0, idx) +
          nextBlock +
          body.slice(idx + previousAppliedBlock.length),
        appliedBlock: nextBlock,
      };
    }
  }

  return insertSignatureIntoBody(body, nextSigBody);
}
