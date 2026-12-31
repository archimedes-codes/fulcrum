import type { MailMutation, MailSettings } from "../lib/tauri";

export interface MailActionNotice {
  id: number;
  message: string;
}

let nextNoticeId = 1;

export function createActionNotice(message: string): MailActionNotice {
  return { id: nextNoticeId++, message };
}

export function resetActionNoticeId(): void {
  nextNoticeId = 1;
}

export function describeMutationAction(mutation: MailMutation): string {
  switch (mutation.kind) {
    case "archive":
      return "Archived conversation";
    case "trash":
      return "Moved to Trash";
    case "restoreToInbox":
      return "Moved to Inbox";
    case "moveToMailbox":
      return "Moved conversation";
    case "markSeen":
      return mutation.seen ? "Marked as read" : "Marked as unread";
    case "setFlagged":
      return mutation.flagged ? "Starred" : "Removed star";
    case "junk":
      return mutation.junk ? "Reported as junk" : "Reported as not junk";
  }
}

export function defaultMailSettings(): MailSettings {
  return {
    undoSendSecs: 8,
    defaultIdentityIds: {},
    translationModel: null,
    syncDays: 90,
    maxBootstrapThreads: 500,
    blobCacheMb: 256,
    autoSuggestSpaces: false,
    notifyNewMail: true,
    notificationActions: ["archive", "markRead"],
    markReadOnView: true,
    remoteImageAllowedDomains: [],
    remoteImagesEnabledByDefault: false,
    previewActions: ["archive", "star", "markRead", "junk"],
    swipeRight: "archive",
    swipeLeft: "snooze",
    swipeLeftFull: "trash",
    swipeMouseEnabled: false,
    markReadMode: "immediately",
    writeLikeMe: false,
    answerTokenLimit: 10_000,
    mailAiModel: null,
    lastTranslateLanguage: null,
    voiceAcknowledgedHosts: [],
    learnOnceAiClassifier: false,
    waitingReminderDays: 3,
    signatures: [],
    identitySignatureIds: {},
    threadMessageOrder: "oldestFirst",
  };
}

export function normalizeDomain(raw: string): string | null {
  const trimmed = raw.trim().toLowerCase().replace(/^@+/, "");
  if (!trimmed || !trimmed.includes(".") || /\s/.test(trimmed)) return null;
  return trimmed;
}

export function senderDomainOf(email?: string | null): string | null {
  if (!email) return null;
  const at = email.lastIndexOf("@");
  if (at < 0) return null;
  return normalizeDomain(email.slice(at + 1));
}
