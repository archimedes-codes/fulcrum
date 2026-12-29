import type { DraftInput, MailIdentity, MailSettings } from "@/lib/tauri";

/**
 * Resolve the sender for a composer. A saved default is considered only for a
 * new message in the active account. The store's identities are an active-account
 * snapshot, so other callers retain the existing fallback rather than receiving
 * a saved identity belonging to a different account.
 */
export function resolveComposerIdentity(
  draft: Partial<DraftInput> | undefined,
  accountId: string,
  identities: MailIdentity[],
  settings: MailSettings | null,
  activeAccountId: string | null,
): string | null {
  if (draft?.identityId !== undefined) return draft.identityId;

  const accountIdentities = identities.filter(
    (identity) => identity.accountId === accountId,
  );
  const isNewMessage = draft?.draftId == null && !draft?.inReplyTo;
  if (!isNewMessage || accountId !== activeAccountId) {
    return identities[0]?.id ?? null;
  }

  const savedDefaultId = settings?.defaultIdentityIds?.[accountId];
  const savedDefault = accountIdentities.find(
    (identity) => identity.id === savedDefaultId,
  );
  return savedDefault?.id ?? accountIdentities[0]?.id ?? null;
}
