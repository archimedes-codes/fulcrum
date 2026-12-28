import type { Mailbox, MailMutation } from "./tauri";

export function sameMailMutation(
  left: MailMutation | undefined,
  right: MailMutation | undefined,
): boolean {
  if (!left || !right) return left === right;
  if (left.kind !== right.kind) return false;
  switch (left.kind) {
    case "markSeen":
      return right.kind === "markSeen" && left.seen === right.seen;
    case "setFlagged":
      return right.kind === "setFlagged" && left.flagged === right.flagged;
    case "moveToMailbox":
      return right.kind === "moveToMailbox" && left.mailboxId === right.mailboxId;
    case "junk":
      return right.kind === "junk" && left.junk === right.junk;
    case "archive":
    case "trash":
    case "restoreToInbox":
      return true;
  }
}

export interface MailboxActionContext {
  role: string | null;
  ambiguous: boolean;
}

/** Choose the mailbox context for one conversation, including mixed-folder rows. */
export function mailboxContextForThread(
  mailboxIds: readonly string[],
  mailboxes: readonly Mailbox[],
  activeMailboxId: string | null,
  activeAccountId?: string | null,
): MailboxActionContext {
  // Mailbox IDs are provider-local. When account context is available, only
  // same-account metadata may contribute a role or make the active ID match.
  const matchingMailboxes = mailboxes.filter(
    (mailbox) =>
      mailboxIds.includes(mailbox.id) &&
      (activeAccountId == null || mailbox.accountId === activeAccountId),
  );
  const activeMailbox = matchingMailboxes.find(
    (mailbox) => mailbox.id === activeMailboxId,
  );
  const activeRole = activeMailbox?.role?.toLowerCase() ?? null;

  // A known active role is authoritative for a thread membership. An explicitly
  // opened role-less custom label is also a valid view context: retain the
  // resolver's legacy label-view actions without inventing a folder role.
  if (activeMailbox) {
    return activeRole
      ? { role: activeRole, ambiguous: false }
      : { role: null, ambiguous: false };
  }

  const roles = new Set(
    matchingMailboxes.flatMap((mailbox) => {
      const role = mailbox.role?.toLowerCase();
      return role ? [role] : [];
    }),
  );
  if (roles.size > 1) {
    return { role: null, ambiguous: true };
  }
  if (roles.size === 1) {
    return { role: Array.from(roles)[0] ?? null, ambiguous: false };
  }

  // No usable mailbox metadata is the legacy fallback: preserve the resolver's
  // existing defaults rather than treating an unknown thread as mixed-role.
  return { role: null, ambiguous: false };
}
