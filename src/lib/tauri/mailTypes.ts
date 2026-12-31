/**
 * Wire DTOs and event payloads for Mail Mode, mirroring `src-tauri/src/mail/types.rs`
 * and `src-tauri/src/mail/service.rs` (`#[serde(rename_all = "camelCase")]`).
 *
 * Kept in its own domain module beside `types.ts` so `types.ts` stays compact.
 * Re-exported explicitly by name from `src/lib/tauri.ts` (never `export *`).
 */

import type { SessionInfo } from "./types";

export type ProviderKind = "fastmailJmap";

export type AuthKind = "oauth" | "apiToken";

export type AccountSyncStatus =
  | "idle"
  | "syncing"
  | "error"
  | "authRequired"
  | "tempLocked";

export interface MailAccount {
  id: string;
  provider: ProviderKind;
  authKind: AuthKind;
  email: string;
  displayName: string | null;
  jmapAccountId: string | null;
  status: AccountSyncStatus;
  lastError: string | null;
  lastSyncedAt: number | null;
  credentialBackend: string;
}

export interface EmailAddress {
  name: string | null;
  email: string;
}

export interface MailIdentity {
  id: string;
  accountId: string;
  name: string;
  email: string;
  replyTo: EmailAddress[];
  textSignature: string;
  htmlSignature: string;
  mayDelete: boolean;
}

export interface Mailbox {
  id: string;
  accountId: string;
  name: string;
  parentId: string | null;
  role: string | null;
  sortOrder: number;
  totalEmails: number;
  unreadEmails: number;
  totalThreads: number;
  unreadThreads: number;
}

export type SmartCategory =
  | "people"
  | "notifications"
  | "newsletters"
  | "invitations";

export interface AuthHeaderResult {
  spf: string | null;
  dkim: string | null;
  dmarc: string | null;
  raw: string | null;
}

export interface MailAttachment {
  blobId: string;
  partId: string | null;
  name: string | null;
  mimeType: string;
  size: number;
  cid: string | null;
  isInline: boolean;
}

export interface MailMessage {
  id: string;
  accountId: string;
  threadId: string;
  mailboxIds: string[];
  from: EmailAddress[];
  to: EmailAddress[];
  cc: EmailAddress[];
  bcc: EmailAddress[];
  replyTo: EmailAddress[];
  subject: string;
  receivedAt: number;
  sentAt: number | null;
  preview: string;
  textBody: string | null;
  htmlBodySanitized: string | null;
  hasRemoteImages: boolean;
  isSeen: boolean;
  isFlagged: boolean;
  isDraft: boolean;
  isJunk: boolean;
  smartCategory: SmartCategory;
  authResults: AuthHeaderResult | null;
  listUnsubscribe: string | null;
  /**
   * The RFC 5322 `Message-ID` of this message, e.g. `<abc@fastmail.com>`. A
   * reply's `In-Reply-To` must name THIS and not `id` (RFC 5322 §3.6.4, RFC 5256
   * §3) — `id` is the provider's local handle (a JMAP `Email` id like `M1234`),
   * and using it makes the reply show up as a new conversation in the recipient's
   * client. `null` for a row ingested before the column existed, which is why
   * every consumer keeps a `?? id` fallback.
   */
  messageId: string | null;
  inReplyTo: string[];
  references: string[];
  attachments: MailAttachment[];
}

export type MailSpaceLinkState = "suggested" | "confirmed" | "dismissed";

export type MailSpaceLinkSource = "rule" | "heuristic" | "agent" | "manual";

export interface MailSpaceLink {
  id: string;
  accountId: string;
  threadId: string;
  spacePath: string;
  taskId: string | null;
  state: MailSpaceLinkState;
  source: MailSpaceLinkSource;
  reason: string;
  confidence: number;
  updatedAtMs: number;
}

export interface SpaceMailRule {
  id: string;
  spacePath: string;
  patternType: string;
  pattern: string;
  createdAtMs: number;
}

export interface MailThreadSummary {
  id: string;
  accountId: string;
  subject: string;
  snippet: string;
  participants: EmailAddress[];
  lastReceivedAt: number;
  messageCount: number;
  unreadCount: number;
  isFlagged: boolean;
  hasAttachments: boolean;
  smartCategory: SmartCategory;
  mailboxIds: string[];
  spaceLinks: MailSpaceLink[];
}

export interface MailThreadDetail {
  summary: MailThreadSummary;
  messages: MailMessage[];
}

export interface DraftAttachment {
  blobId: string;
  name: string;
  mimeType: string;
  size: number;
}

export interface DraftInput {
  draftId: string | null;
  accountId: string;
  identityId: string | null;
  inReplyTo: string | null;
  references: string[];
  threadId: string | null;
  to: EmailAddress[];
  cc: EmailAddress[];
  bcc: EmailAddress[];
  subject: string;
  textBody: string;
  htmlBody: string | null;
  attachmentBlobIds: string[];
  attachments?: DraftAttachment[];
}

export interface SavedDraft {
  draftEmailId: string;
  threadId: string;
  /**
   * Set when the draft WAS saved and only the post-save cleanup is unresolved — the
   * replacement exists but the superseded draft could not be confirmed as destroyed.
   * A partial success has to be representable as DATA: while this arrived as an error
   * instead, the new id was unreachable by any caller (`SavedDraft` is the success
   * type) and the composer kept using the id of a draft that had just been destroyed,
   * which every later save then refused.
   */
  cleanupWarning: string | null;
}

export type OutboxStatus =
  | "queued"
  | "sending"
  | "sent"
  | "cancelled"
  | "failed";

export interface OutboxEntry {
  id: string;
  accountId: string;
  draftEmailId: string;
  identityId: string;
  subject: string;
  toSummary: string;
  sendAtMs: number;
  status: OutboxStatus;
  attempts: number;
  lastError: string | null;
  createdAtMs: number;
}

export type MailMutation =
  | { kind: "markSeen"; seen: boolean }
  | { kind: "setFlagged"; flagged: boolean }
  | { kind: "archive" }
  | { kind: "moveToMailbox"; mailboxId: string }
  | { kind: "trash" }
  | { kind: "restoreToInbox" }
  | { kind: "junk"; junk: boolean };

export type MailPreviewAction =
  | "archive"
  | "trash"
  | "star"
  | "markRead"
  | "junk";

export type MailNotificationAction =
  | "archive"
  | "markRead"
  | "trash"
  | "star"
  | "junk";

export type MailSwipeAction =
  | "none"
  | "archive"
  | "snooze"
  | "trash"
  | "markRead"
  | "star"
  | "junk";

export type MailMarkReadMode = "immediately" | "after2s" | "manually";

export type MailSearchSort = "newest" | "oldest" | "relevance";

export type MailThreadMessageOrder = "oldestFirst" | "newestFirst";

export interface MailSignature {
  id: string;
  name: string;
  body: string;
}

export interface MailSnoozeEntry {
  accountId: string;
  threadId: string;
  untilMs: number;
  sinceMs: number;
  noReply: boolean;
  createdAt: number;
  thread: MailThreadSummary;
}

export interface MailSettings {
  undoSendSecs: number;
  defaultIdentityIds: Record<string, string>;
  translationModel: string | null;
  syncDays: number;
  maxBootstrapThreads: number;
  blobCacheMb: number;
  autoSuggestSpaces: boolean;
  notifyNewMail: boolean;
  notificationActions: MailNotificationAction[];
  markReadOnView: boolean;
  remoteImageAllowedDomains: string[];
  remoteImagesEnabledByDefault: boolean;
  previewActions: MailPreviewAction[];
  swipeRight: MailSwipeAction;
  swipeLeft: MailSwipeAction;
  swipeLeftFull: MailSwipeAction;
  swipeMouseEnabled: boolean;
  markReadMode: MailMarkReadMode;
  writeLikeMe: boolean;
  answerTokenLimit: number;
  mailAiModel: string | null;
  lastTranslateLanguage: string | null;
  voiceAcknowledgedHosts: string[];
  learnOnceAiClassifier: boolean;
  waitingReminderDays: number;
  signatures: MailSignature[];
  identitySignatureIds: Record<string, string>;
  threadMessageOrder: MailThreadMessageOrder;
}

export interface DownloadedAttachment {
  filePath: string;
  bytes: number[];
}

export interface MailSyncUpdatedPayload {
  accountId: string;
  syncedAt: number;
  upsertedMessages?: number;
  destroyedMessages?: number;
  fullResync?: boolean;
  mutatedIds?: string[];
}

/** `mail:new-mail` — NEW MAIL ARRIVED, counted from `received_at`.
 *
 *  NOT the same question as `MailSyncUpdatedPayload.upsertedMessages`, which is an
 *  UPSERT count and so reports a background re-sync of 40 known messages as 40.
 *  Rust compares `received_at` against a per-account watermark
 *  (`mail_sync_state.new_mail_watermark_ms`) and emits this only on real arrivals,
 *  so `count` is the number to alert on. The seeding call — a fresh install, or a
 *  `mail.db` upgraded before the watermark column existed — emits nothing at all,
 *  which is what keeps the first sync after upgrading from alerting once per
 *  existing message. */
export interface MailNewMailPayload {
  accountId: string;
  count: number;
  syncedAt: number;
}

export interface MailAccountStatusPayload {
  accountId: string;
  status?: AccountSyncStatus;
  lastError?: string | null;
  lastSyncedAt?: number | null;
  account?: MailAccount;
  disconnected?: boolean;
}

export interface MailOutboxUpdatedPayload {
  accountId: string;
  outboxId: string;
  status: OutboxStatus;
  entry: OutboxEntry;
}

export interface MailDraftReadyPayload {
  accountId: string;
  draftEmailId: string;
  threadId: string;
  subject: string;
  to: EmailAddress[];
  cc: EmailAddress[];
  bcc: EmailAddress[];
  textBody: string;
  htmlBody: string | null;
  identityId: string | null;
}

export interface MailSessionRecord {
  sessionId: string;
  accountId: string;
  threadId: string;
  kind: "mail_sidecar" | "space_handoff";
  createdAtMs: number;
}

export interface ThreadSummaryResult {
  summary: string;
  keyPoints: string[];
  actionItems: string[];
}

export interface TranslationResult {
  targetLanguage: string;
  translatedText: string;
  modelUsed: string;
}

export interface PhishingCheckResult {
  riskLevel: "low" | "medium" | "high";
  summary: string;
  signals: string[];
  spf: string | null;
  dkim: string | null;
  dmarc: string | null;
}

export interface QuickDraftResult {
  subject: string;
  textBody: string;
}

export interface OpenSpaceSessionResult {
  session: SessionInfo;
  seedPrompt: string;
}

export type ComposeTone =
  | "friendlier"
  | "moreFormal"
  | "moreDirect"
  | "moreConfident";

export type ComposeAssistAction =
  | { kind: "reply"; instruction?: string | null }
  | { kind: "write"; instruction: string }
  | { kind: "improve" }
  | { kind: "fixGrammar" }
  | { kind: "shorten" }
  | { kind: "expand" }
  | { kind: "changeTone"; tone: ComposeTone }
  | { kind: "translate"; language: string }
  | { kind: "ask"; instruction: string };

export interface ComposeAssistRequest {
  requestId: string;
  accountId: string;
  threadId?: string | null;
  subject?: string | null;
  to: string[];
  draftText: string;
  selectedText?: string | null;
  action: ComposeAssistAction;
  modelOverride?: string | null;
}

export type ComposeAssistEvent =
  | { kind: "voiceUsed"; count: number }
  | { kind: "delta"; text: string }
  | { kind: "done"; text: string; cut: boolean; modelUsed: string }
  | { kind: "error"; message: string };

export interface TestAiWritingResult {
  fixedText: string;
  modelUsed: string;
  cut: boolean;
}

export interface SmartView {
  id: string;
  accountId: string | null;
  name: string;
  icon: string;
  query: string;
  sortOrder: number;
  isBuiltin: boolean;
  isHidden: boolean;
  createdAtMs: number;
}

export interface SmartViewWithCount extends SmartView {
  badgeCount: number;
}

export interface SmartViewInput {
  id?: string | null;
  accountId?: string | null;
  name: string;
  icon: string;
  query: string;
  sortOrder?: number | null;
  isHidden?: boolean | null;
}

export interface ClassificationRule {
  id: string;
  accountId: string | null;
  matchType: string;
  matchValue: string;
  targetCategory: SmartCategory;
  source: string;
  reason: string | null;
  enabled: boolean;
  createdAtMs: number;
  lastMatchedAtMs: number | null;
}

export interface ClassificationRuleInput {
  id?: string | null;
  accountId?: string | null;
  matchType: string;
  matchValue: string;
  targetCategory: SmartCategory;
  source?: string | null;
  reason?: string | null;
  enabled?: boolean | null;
}

export interface ThreadReminderInfo {
  kind: "needs_action" | "waiting_for_reply" | string;
  summary: string | null;
  dueAtMs: number | null;
  lastMessageId: string;
  updatedAtMs: number;
  waitingDays: number | null;
}

export interface SmartViewThreadItem {
  thread: MailThreadSummary;
  reminder: ThreadReminderInfo | null;
}

export interface SmartViewQueryPreview {
  totalCount: number;
  sampleThreads: MailThreadSummary[];
}

export interface GeneratedSmartView {
  name: string;
  icon: string;
  query: string;
  explanation: string;
}

export interface RuleSuggestion {
  matchType: string;
  matchValue: string;
  targetCategory: SmartCategory;
  reason: string;
  sampleSubject: string;
  messageCount: number;
}
