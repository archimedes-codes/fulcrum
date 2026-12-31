/**
 * Typed Tauri IPC command wrappers for Mail Mode (Phase 1).
 *
 * Every registered `commands::mail::*` handler in `src-tauri/src/lib.rs` has a
 * matching literal `invoke("mail_...")` here so `scripts/check-commands.sh`
 * stays strictly balanced in both directions.
 */

import { Channel, invoke } from "@tauri-apps/api/core";
import type { SessionInfo } from "../types";
import type {
  ClassificationRule,
  ClassificationRuleInput,
  ComposeAssistEvent,
  ComposeAssistRequest,
  DownloadedAttachment,
  DraftAttachment,
  DraftInput,
  GeneratedSmartView,
  MailAccount,
  MailIdentity,
  MailMutation,
  MailSearchSort,
  MailSessionRecord,
  MailSettings,
  MailSnoozeEntry,
  MailThreadDetail,
  MailThreadSummary,
  Mailbox,
  OutboxEntry,
  PhishingCheckResult,
  QuickDraftResult,
  RuleSuggestion,
  SavedDraft,
  SmartCategory,
  SmartView,
  SmartViewInput,
  SmartViewQueryPreview,
  SmartViewThreadItem,
  SmartViewWithCount,
  TestAiWritingResult,
  ThreadSummaryResult,
  TranslationResult,
} from "../mailTypes";

export async function mailListAccounts(): Promise<MailAccount[]> {
  return invoke<MailAccount[]>("mail_list_accounts");
}

export async function mailListIdentities(
  accountId: string,
): Promise<MailIdentity[]> {
  return invoke<MailIdentity[]>("mail_list_identities", { accountId });
}

export async function mailConnectFastmailOauth(): Promise<MailAccount> {
  return invoke<MailAccount>("mail_connect_fastmail_oauth");
}

export async function mailConnectApiToken(
  token: string,
  sessionUrl?: string | null,
): Promise<MailAccount> {
  return invoke<MailAccount>("mail_connect_api_token", {
    token,
    sessionUrl: sessionUrl ?? null,
  });
}

export async function mailDisconnectAccount(accountId: string): Promise<void> {
  return invoke("mail_disconnect_account", { accountId });
}

export async function mailSyncNow(accountId: string): Promise<void> {
  return invoke("mail_sync_now", { accountId });
}

export async function mailGetSettings(): Promise<MailSettings> {
  return invoke<MailSettings>("mail_get_settings");
}

export async function mailSaveSettings(settings: MailSettings): Promise<void> {
  return invoke("mail_save_settings", { settings });
}

export async function mailListMailboxes(accountId: string): Promise<Mailbox[]> {
  return invoke<Mailbox[]>("mail_list_mailboxes", { accountId });
}

export async function mailListThreads(params: {
  accountId: string;
  mailboxId?: string | null;
  smartCategory?: SmartCategory | null;
  linkedOnly?: boolean;
  limit?: number;
  offset?: number;
}): Promise<MailThreadSummary[]> {
  return invoke<MailThreadSummary[]>("mail_list_threads", {
    accountId: params.accountId,
    mailboxId: params.mailboxId ?? null,
    smartCategory: params.smartCategory ?? null,
    linkedOnly: params.linkedOnly ?? false,
    limit: params.limit ?? 50,
    offset: params.offset ?? 0,
  });
}

export async function mailGetThread(
  accountId: string,
  threadId: string,
): Promise<MailThreadDetail | null> {
  return invoke<MailThreadDetail | null>("mail_get_thread", {
    accountId,
    threadId,
  });
}

export async function mailSearch(params: {
  accountId: string;
  query: string;
  mailboxId?: string | null;
  remote?: boolean;
  includeTrashAndSpam?: boolean;
  sort?: MailSearchSort;
  limit?: number;
}): Promise<MailThreadSummary[]> {
  return invoke<MailThreadSummary[]>("mail_search", {
    accountId: params.accountId,
    query: params.query,
    mailboxId: params.mailboxId ?? null,
    remote: params.remote ?? false,
    includeTrashAndSpam: params.includeTrashAndSpam ?? true,
    sort: params.sort ?? "newest",
    limit: params.limit ?? 50,
  });
}

export async function mailMutateMessages(
  accountId: string,
  emailIds: string[],
  mutation: MailMutation,
): Promise<void> {
  return invoke("mail_mutate_messages", { accountId, emailIds, mutation });
}

export async function mailSaveDraft(draft: DraftInput): Promise<SavedDraft> {
  return invoke<SavedDraft>("mail_save_draft", { draft });
}

/**
 * Load a stored draft's COMPLETE contents, by id — the read behind "Edit draft".
 *
 * This call exists because the alternative was destructive. The outbox's recovery
 * path had only an `OutboxEntry` to seed the composer from, and that row carries no
 * body: the composer opened empty, one keystroke autosaved the empty body against the
 * real `draftId`, and the supersede path destroyed the draft it replaced. A draft has
 * to be read back in full BEFORE the composer is editable.
 *
 * Returns a `DraftInput` — the same payload `mailSaveDraft` accepts — so the load,
 * the edit and the write-back are one type and no server field can be dropped by a
 * mapping. That is the difference between this and a bespoke "draft contents" shape.
 */
export async function mailGetDraft(
  accountId: string,
  draftEmailId: string,
): Promise<DraftInput> {
  return invoke<DraftInput>("mail_get_draft", { accountId, draftEmailId });
}

/**
 * Destroy a draft on the server — the DELETE behind the composer's "Discard".
 *
 * `accountId` is required because a draft id is only unique within one account and
 * the provider is chosen by account; nothing in `mail.db` maps an email id back to
 * an account, so the caller (which knows what it is drafting on) names it.
 */
export async function mailDeleteDraft(
  accountId: string,
  draftEmailId: string,
): Promise<void> {
  return invoke("mail_delete_draft", { accountId, draftEmailId });
}

export async function mailQueueSend(params: {
  accountId: string;
  draftEmailId: string;
  identityId: string;
  subject: string;
  toSummary: string;
}): Promise<OutboxEntry> {
  return invoke<OutboxEntry>("mail_queue_send", {
    accountId: params.accountId,
    draftEmailId: params.draftEmailId,
    identityId: params.identityId,
    subject: params.subject,
    toSummary: params.toSummary,
  });
}

export async function mailCancelSend(outboxId: string): Promise<boolean> {
  return invoke<boolean>("mail_cancel_send", { outboxId });
}

export async function mailListOutbox(
  accountId?: string | null,
): Promise<OutboxEntry[]> {
  return invoke<OutboxEntry[]>("mail_list_outbox", {
    accountId: accountId ?? null,
  });
}

export async function mailDownloadAttachment(
  accountId: string,
  blobId: string,
  name: string,
): Promise<DownloadedAttachment> {
  return invoke<DownloadedAttachment>("mail_download_attachment", {
    accountId,
    blobId,
    name,
  });
}

export async function mailUploadAttachment(
  accountId: string,
  name: string,
  mimeType: string,
  bytes: number[],
): Promise<DraftAttachment> {
  return invoke<DraftAttachment>("mail_upload_attachment", {
    accountId,
    name,
    mimeType,
    bytes,
  });
}

export async function mailStartSession(
  accountId?: string | null,
  threadId?: string | null,
): Promise<SessionInfo> {
  return invoke<SessionInfo>("mail_start_session", {
    accountId: accountId ?? null,
    threadId: threadId ?? null,
  });
}

export async function mailResumeSession(
  sessionId: string,
): Promise<SessionInfo> {
  return invoke<SessionInfo>("mail_resume_session", { sessionId });
}

export async function mailListSessions(
  accountId?: string | null,
  threadId?: string | null,
): Promise<MailSessionRecord[]> {
  return invoke<MailSessionRecord[]>("mail_list_sessions", {
    accountId: accountId ?? null,
    threadId: threadId ?? null,
  });
}

export async function mailSummarizeThread(
  accountId: string,
  threadId: string,
): Promise<ThreadSummaryResult> {
  return invoke<ThreadSummaryResult>("mail_summarize_thread", {
    accountId,
    threadId,
  });
}

export async function mailTranslateMessage(
  accountId: string,
  messageId: string,
  targetLanguage: string,
): Promise<TranslationResult> {
  return invoke<TranslationResult>("mail_translate_message", {
    accountId,
    messageId,
    targetLanguage,
  });
}

export async function mailCheckPhishing(
  accountId: string,
  messageId: string,
): Promise<PhishingCheckResult> {
  return invoke<PhishingCheckResult>("mail_check_phishing", {
    accountId,
    messageId,
  });
}

export async function mailQuickDraftReply(
  accountId: string,
  threadId: string,
  instruction: string,
): Promise<QuickDraftResult> {
  return invoke<QuickDraftResult>("mail_quick_draft_reply", {
    accountId,
    threadId,
    instruction,
  });
}

export async function mailSnoozeThread(
  accountId: string,
  threadId: string,
  untilMs: number,
  noReply?: boolean,
): Promise<MailSnoozeEntry> {
  return invoke<MailSnoozeEntry>("mail_snooze_thread", {
    accountId,
    threadId,
    untilMs,
    noReply: noReply ?? false,
  });
}

export async function mailUnsnoozeThread(
  accountId: string,
  threadId: string,
  restoreToInbox?: boolean,
): Promise<void> {
  return invoke("mail_unsnooze_thread", {
    accountId,
    threadId,
    restoreToInbox: restoreToInbox ?? true,
  });
}

export async function mailListSnoozes(
  accountId: string,
): Promise<MailSnoozeEntry[]> {
  return invoke<MailSnoozeEntry[]>("mail_list_snoozes", { accountId });
}

export async function mailComposeAssist(
  request: ComposeAssistRequest,
  onEvent: (event: ComposeAssistEvent) => void,
): Promise<void> {
  const channel = new Channel<ComposeAssistEvent>();
  channel.onmessage = onEvent;
  return invoke("mail_compose_assist", { request, onEvent: channel });
}

export async function mailCancelComposeAssist(
  requestId: string,
): Promise<void> {
  return invoke("mail_cancel_compose_assist", { requestId });
}

export async function mailTestAiWriting(
  modelOverride?: string | null,
): Promise<TestAiWritingResult> {
  return invoke<TestAiWritingResult>("mail_test_ai_writing", {
    modelOverride: modelOverride ?? null,
  });
}

export async function mailListSmartViews(
  accountId: string,
  includeHidden?: boolean,
): Promise<SmartViewWithCount[]> {
  return invoke<SmartViewWithCount[]>("mail_list_smart_views", {
    accountId,
    ...(includeHidden !== undefined ? { includeHidden } : {}),
  });
}

export async function mailSaveSmartView(
  input: SmartViewInput,
): Promise<SmartView> {
  return invoke<SmartView>("mail_save_smart_view", { input });
}

export async function mailDeleteSmartView(viewId: string): Promise<boolean> {
  return invoke<boolean>("mail_delete_smart_view", { viewId });
}

export async function mailListSmartViewThreads(params: {
  accountId: string;
  viewId: string;
  limit?: number;
  offset?: number;
}): Promise<SmartViewThreadItem[]> {
  return invoke<SmartViewThreadItem[]>("mail_list_smart_view_threads", {
    accountId: params.accountId,
    viewId: params.viewId,
    limit: params.limit ?? 50,
    offset: params.offset ?? 0,
  });
}

export async function mailListClassificationRules(
  accountId?: string | null,
): Promise<ClassificationRule[]> {
  return invoke<ClassificationRule[]>("mail_list_classification_rules", {
    accountId: accountId ?? null,
  });
}

export async function mailSaveClassificationRule(
  input: ClassificationRuleInput,
): Promise<ClassificationRule> {
  return invoke<ClassificationRule>("mail_save_classification_rule", { input });
}

export async function mailDeleteClassificationRule(
  ruleId: string,
): Promise<boolean> {
  return invoke<boolean>("mail_delete_classification_rule", { ruleId });
}

export async function mailReclassifyThread(
  accountId: string,
  threadId: string,
  category: SmartCategory,
): Promise<MailThreadSummary> {
  return invoke<MailThreadSummary>("mail_reclassify_thread", {
    accountId,
    threadId,
    category,
  });
}

export async function mailDismissThreadReminder(
  accountId: string,
  threadId: string,
): Promise<boolean> {
  return invoke<boolean>("mail_dismiss_thread_reminder", {
    accountId,
    threadId,
  });
}

export async function mailPreviewSmartViewQuery(
  accountId: string,
  query: string,
  limit?: number,
): Promise<SmartViewQueryPreview> {
  return invoke<SmartViewQueryPreview>("mail_preview_smart_view_query", {
    accountId,
    query,
    limit: limit ?? 5,
  });
}

export async function mailGenerateSmartView(
  prompt: string,
): Promise<GeneratedSmartView> {
  return invoke<GeneratedSmartView>("mail_generate_smart_view", { prompt });
}

export async function mailSuggestClassificationRules(
  accountId: string,
): Promise<RuleSuggestion[]> {
  return invoke<RuleSuggestion[]>("mail_suggest_classification_rules", {
    accountId,
  });
}

export async function mailReapplyClassificationRules(
  accountId: string,
): Promise<number> {
  return invoke<number>("mail_reapply_classification_rules", { accountId });
}

