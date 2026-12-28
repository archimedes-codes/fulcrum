import {
  mailboxContextForThread,
  sameMailMutation,
  type MailboxActionContext,
} from "../../lib/mailActions";
import type {
  Mailbox,
  MailMessage,
  MailMutation,
  MailSnoozeEntry,
  MailThreadSummary,
} from "../../lib/tauri";
import { resolveSwipeAction, type ResolvedSwipeAction } from "./SwipeableThreadRow";

export interface MailActionView {
  searching: boolean;
  snoozedViewActive: boolean;
  snoozes: readonly MailSnoozeEntry[];
  smartViewActive?: boolean;
}

export function showingSnoozedThread(
  thread: MailThreadSummary,
  view: MailActionView,
): boolean {
  return (
    view.snoozedViewActive &&
    !view.searching &&
    view.snoozes.some(
      (entry) =>
        entry.threadId === thread.id &&
        entry.thread.accountId === thread.accountId,
    )
  );
}

/** Apply the active folder context to folder and scoped-search views. */
export function mailboxContextForView(
  thread: MailThreadSummary,
  mailboxes: readonly Mailbox[],
  activeMailboxId: string | null,
  activeAccountId: string | null | undefined,
  view: MailActionView,
): MailboxActionContext {
  if (showingSnoozedThread(thread, view)) {
    return { role: null, ambiguous: true };
  }
  if (view.smartViewActive && !view.snoozedViewActive && !view.searching) {
    return { role: "inbox", ambiguous: false };
  }
  return mailboxContextForThread(
    thread.mailboxIds,
    mailboxes,
    activeMailboxId,
    activeAccountId,
  );
}

interface ReadingActionsInput {
  summary: MailThreadSummary;
  messages: readonly MailMessage[];
  mailboxes: readonly Mailbox[];
  activeMailboxId: string | null;
  activeAccountId: string | null;
  searching: boolean;
  snoozes: readonly MailSnoozeEntry[];
  snoozedViewActive: boolean;
  smartViewActive?: boolean;
}

export interface ReadingActions {
  isSnoozed: boolean;
  showingSnoozedThread: boolean;
  mailboxContext: MailboxActionContext;
  archiveAction: ResolvedSwipeAction | null;
  trashAction: ResolvedSwipeAction | null;
  junkMutation: MailMutation & { kind: "junk" };
  showArchiveAction: boolean;
  allMessageIds: string[];
  allSeen: boolean;
  latest: MailMessage | undefined;
  isDraftThread: boolean;
}

/** The reading pane's pure triage decisions, shared by its rendered controls. */
export function readingMailActions({
  summary,
  messages,
  mailboxes,
  activeMailboxId,
  activeAccountId,
  searching,
  snoozes,
  snoozedViewActive,
  smartViewActive,
}: ReadingActionsInput): ReadingActions {
  const allMessageIds = messages.map((message) => message.id);
  const allSeen = messages.every((message) => message.isSeen);
  const latest = messages[messages.length - 1];
  const isDraftThread = Boolean(latest?.isDraft);
  const isSnoozed = snoozes.some((entry) => entry.threadId === summary.id);
  const showingSnoozed = showingSnoozedThread(summary, {
    searching,
    snoozedViewActive,
    snoozes,
  });
  const mailboxContext = mailboxContextForView(
    summary,
    mailboxes,
    activeMailboxId,
    activeAccountId,
    { searching, snoozedViewActive, snoozes, smartViewActive },
  );
  const archiveAction = resolveSwipeAction(
    "archive",
    mailboxContext.role,
    summary.unreadCount > 0,
    summary.isFlagged,
    mailboxContext,
  );
  const trashAction = resolveSwipeAction(
    "trash",
    mailboxContext.role,
    summary.unreadCount > 0,
    summary.isFlagged,
    mailboxContext,
  );
  // ANY-junk preserves the mixed-conversation rescue. Folder junk/spam only
  // forces Not junk when the folder context is unambiguous; ambiguous or
  // snoozed views use message state instead of guessing from one folder.
  const anyJunk = messages.some((message) => message.isJunk);
  const inJunkMailbox =
    !mailboxContext.ambiguous &&
    (mailboxContext.role === "junk" || mailboxContext.role === "spam");
  const junkMutation = { kind: "junk", junk: !(anyJunk || inJunkMailbox) } as const;
  const showArchiveAction =
    archiveAction?.mutation !== undefined &&
    !sameMailMutation(archiveAction.mutation, junkMutation);
  return {
    isSnoozed,
    showingSnoozedThread: showingSnoozed,
    mailboxContext,
    archiveAction,
    trashAction,
    junkMutation,
    showArchiveAction,
    allMessageIds,
    allSeen,
    latest,
    isDraftThread,
  };
}
