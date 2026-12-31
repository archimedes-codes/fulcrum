import { useEffect, useState, type MouseEvent as ReactMouseEvent } from "react";
import { Bell, Clock, Paperclip, Star, X } from "lucide-react";
import { replyThreadHeaders } from "../../lib/replyThreadHeaders";
import { sameMailMutation, type MailboxActionContext } from "../../lib/mailActions";
import { mailboxContextForView } from "./mailReadingActions";
import { buildQuotedReplyText } from "./mailReadingHelpers";
import type {
  EmailAddress,
  MailPreviewAction,
  MailSearchSort,
  MailSnoozeEntry,
  MailThreadSummary,
  ThreadReminderInfo,
} from "../../lib/tauri";
import {
  useMail,
  draftSeedFromMessage,
  type MailSmartFilter,
} from "../../store/mail";
import { useMailSmartViews } from "../../store/mailSmartViews";
import { formatSnoozeUntil, useMailSnooze } from "../../store/mailSnooze";
import { useMailUndo } from "../../store/mailUndo";

const DEFAULT_PREVIEW_ACTIONS: readonly MailPreviewAction[] = [
  "archive",
  "star",
  "markRead",
  "junk",
];

const SMART_FILTER_LABELS: Record<Exclude<MailSmartFilter, "all">, string> = {
  people: "People",
  notifications: "Notifications",
  newsletters: "Newsletters",
  invitations: "Invitations",
};
import { cn } from "../lib/utils";
import { MenuPanel } from "../MenuPanel";
import { MutedCaption } from "../MutedCaption";
import { Button } from "../ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "../ui/select";

const THREAD_LIST_SEARCH_SORT_OPTIONS: readonly {
  value: MailSearchSort;
  label: string;
}[] = [
  { value: "newest", label: "Newest first" },
  { value: "oldest", label: "Oldest first" },
  { value: "relevance", label: "Relevance" },
];
import MailSnoozeMenu from "./MailSnoozeMenu";
import { openMailSearchModal } from "./MailSearchModal";
import { SenderAvatar } from "./SenderAvatar";
import SwipeableThreadRow, {
  resolveSwipeAction,
  type ResolvedSwipeAction,
} from "./SwipeableThreadRow";
import { useThreadSelection } from "./ThreadSelection";
import { ThreadSelectionActions, ThreadSelectionCheckbox } from "./ThreadSelectionActions";
import { mutateThreads } from "../../store/mailBulk";

function formatRelativeTime(timestampMs: number): string {
  const diffMs = Math.max(0, Date.now() - timestampMs);
  const mins = Math.floor(diffMs / 60_000);
  if (mins < 1) return "now";
  if (mins < 60) return `${mins}m`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h`;
  const days = Math.floor(hours / 24);
  if (days === 1) return "Yesterday";
  if (days < 7) return `${days}d`;
  return new Date(timestampMs).toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
  });
}

function formatParticipants(participants: EmailAddress[]): string {
  if (participants.length === 0) return "Unknown";
  return participants
    .slice(0, 2)
    .map((p) => p.name?.trim() || p.email)
    .join(", ");
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName.toLowerCase();
  if (tag === "input" || tag === "textarea" || tag === "select") return true;
  if (target.isContentEditable) return true;
  if (target.closest("[role='dialog']")) return true;
  if (
    target.closest(
      '[role="combobox"], [role="listbox"], [role="option"], [data-slot="select-trigger"], [data-slot="select-content"]',
    )
  ) {
    return true;
  }
  return false;
}

function buildReplySubject(subject: string): string {
  return /^re:/i.test(subject.trim()) ? subject.trim() : `Re: ${subject}`;
}

export default function MailThreadList() {
  const activeAccountId = useMail((s) => s.activeAccountId);
  const mailboxes = useMail((s) => s.mailboxes);
  const activeMailboxId = useMail((s) => s.activeMailboxId);
  const threads = useMail((s) => s.threads);
  const searchResults = useMail((s) => s.searchResults);
  const searchQuery = useMail((s) => s.searchQuery);
  const searchSort = useMail((s) => s.searchSort);
  const setSearchSort = useMail((s) => s.setSearchSort);
  const activeThreadId = useMail((s) => s.activeThreadId);
  const loading = useMail((s) => s.loading);
  const threadsHasMore = useMail((s) => s.threadsHasMore);
  const loadMoreThreads = useMail((s) => s.loadMoreThreads);
  const accounts = useMail((s) => s.accounts);
  const selectThread = useMail((s) => s.selectThread);
  const mutateThread = useMail((s) => s.mutateThread);
  const runSearch = useMail((s) => s.runSearch);
  const smartFilter = useMail((s) => s.smartFilter);
  const setSmartFilter = useMail((s) => s.setSmartFilter);
  const settings = useMail((s) => s.settings);
  const previewActions = settings?.previewActions ?? DEFAULT_PREVIEW_ACTIONS;
  const swipeRight = settings?.swipeRight ?? "archive";
  const swipeLeft = settings?.swipeLeft ?? "snooze";
  const swipeLeftFull = settings?.swipeLeftFull ?? "trash";
  const swipeMouseEnabled = settings?.swipeMouseEnabled ?? false;

  const snoozes = useMailSnooze((s) => s.snoozes);
  const snoozedViewActive = useMailSnooze((s) => s.snoozedViewActive);
  const snoozeThread = useMailSnooze((s) => s.snoozeThread);
  const unsnoozeThread = useMailSnooze((s) => s.unsnoozeThread);

  const smartViews = useMailSmartViews((s) => s.views);
  const activeSmartViewId = useMailSmartViews((s) => s.activeSmartViewId);
  const smartViewItems = useMailSmartViews((s) => s.threads);
  const smartViewHasMore = useMailSmartViews((s) => s.threadsHasMore);
  const smartViewLoading = useMailSmartViews((s) => s.loading);
  const loadMoreSmartViewThreads = useMailSmartViews(
    (s) => s.loadMoreSmartViewThreads,
  );
  const dismissReminder = useMailSmartViews((s) => s.dismissReminder);

  const [snoozeTargetThread, setSnoozeTargetThread] =
    useState<MailThreadSummary | null>(null);

  const showingSnoozed = snoozedViewActive && searchResults === null;
  const showingSmartView =
    activeSmartViewId !== null && !snoozedViewActive && searchResults === null;
  const activeSmartView = showingSmartView
    ? smartViews.find((v) => v.id === activeSmartViewId) ?? null
    : null;
  const snoozeByThreadId = new Map<string, MailSnoozeEntry>(
    snoozes.map((entry) => [entry.threadId, entry]),
  );
  const reminderByThreadId = new Map<string, ThreadReminderInfo>(
    smartViewItems
      .filter((item) => item.reminder !== null)
      .map((item) => [item.thread.id, item.reminder!]),
  );
  const displayedThreads: MailThreadSummary[] = showingSnoozed
    ? snoozes.map((entry) => entry.thread)
    : showingSmartView
      ? smartViewItems.map((item) => item.thread)
      : (searchResults ?? threads);
  const activeLoading = showingSmartView ? smartViewLoading : loading;

  const threadMailboxContext = (
    thread: MailThreadSummary,
  ): MailboxActionContext => {
    const context = mailboxContextForView(
      thread,
      mailboxes,
      activeMailboxId,
      activeAccountId,
      {
        searching: searchResults !== null,
        snoozedViewActive,
        snoozes,
        smartViewActive: activeSmartViewId !== null,
      },
    );
    return context;
  };

  const bulkMailboxContext = (
    thread: MailThreadSummary,
  ): MailboxActionContext => {
    if (showingSmartView) return { role: null, ambiguous: true };
    return threadMailboxContext(thread);
  };

  const {
    selectedIds,
    handleThreadClick,
    toggleSelected,
    clearSelection,
  } = useThreadSelection(displayedThreads, [
    activeAccountId,
    activeMailboxId,
    activeSmartViewId,
    smartFilter,
    searchQuery,
    snoozedViewActive,
    activeThreadId,
  ]);

  const openThread = (threadId: string) => {
    clearSelection();
    void selectThread(threadId);
  };

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const key = event.key.toLowerCase();
      if ((event.metaKey || event.ctrlKey) && key === "f") {
        event.preventDefault();
        openMailSearchModal();
        return;
      }
      if ((event.metaKey || event.ctrlKey) && !event.altKey && !event.shiftKey && key === "z") {
        if (isEditableTarget(event.target)) return;
        if (useMail.getState().composerDraft !== null) return;
        if (useMailUndo.getState().pending) {
          event.preventDefault();
          void useMailUndo.getState().runUndo();
        }
        return;
      }
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      if (isEditableTarget(event.target)) return;

      const state = useMail.getState();
      if (state.composerDraft !== null) return;

      if (key === "z") {
        if (useMailUndo.getState().pending) {
          event.preventDefault();
          void useMailUndo.getState().runUndo();
        }
        return;
      }

      if (event.key === "/") {
        event.preventDefault();
        openMailSearchModal();
        return;
      }

      const snoozeState = useMailSnooze.getState();
      const svState = useMailSmartViews.getState();
      const list =
        snoozeState.snoozedViewActive && state.searchResults === null
          ? snoozeState.snoozes.map((e) => e.thread)
          : svState.activeSmartViewId !== null &&
              !snoozeState.snoozedViewActive &&
              state.searchResults === null
            ? svState.threads.map((item) => item.thread)
            : (state.searchResults ?? state.threads);
      if (key === "j" || key === "k") {
        if (list.length === 0) return;
        event.preventDefault();
        const currentIdx = list.findIndex((t) => t.id === state.activeThreadId);
        const nextIdx =
          key === "j"
            ? currentIdx < 0
              ? 0
              : Math.min(list.length - 1, currentIdx + 1)
            : currentIdx <= 0
              ? 0
              : currentIdx - 1;
        const target = list[nextIdx];
        if (target) {
          clearSelection();
          void state.selectThread(target.id);
        }
        return;
      }

      if (key === "c") {
        if (state.accounts.length === 0) return;
        event.preventDefault();
        state.openComposer();
        return;
      }

      const active = state.activeThread;
      if (!active) return;
      const emailIds = active.messages.map((m) => m.id);

      if (key === "e") {
        event.preventDefault();
        // In the Snoozed view the sidebar folder is not a reliable context for
        // this row and the row already has a dedicated Unsnooze control, so the
        // context-sensitive archive/restore/Not junk action is intentionally
        // unavailable instead of risking a move in the wrong direction.
        const context = mailboxContextForView(
          active.summary,
          state.mailboxes,
          state.activeMailboxId,
          state.activeAccountId,
          {
            searching: state.searchResults !== null,
            snoozedViewActive: useMailSnooze.getState().snoozedViewActive,
            snoozes: useMailSnooze.getState().snoozes,
            smartViewActive: svState.activeSmartViewId !== null,
          },
        );
        const archiveAction = resolveSwipeAction(
          "archive",
          context.role,
          active.summary.unreadCount > 0,
          active.summary.isFlagged,
          context,
        );
        if (archiveAction?.mutation) {
          void state.mutateSelected(emailIds, archiveAction.mutation);
        }
        return;
      }

      if (key === "h") {
        event.preventDefault();
        setSnoozeTargetThread(active.summary);
        return;
      }

      if (key === "s") {
        event.preventDefault();
        void state.mutateSelected(emailIds, {
          kind: "setFlagged",
          flagged: !active.summary.isFlagged,
        });
        return;
      }

      if (key === "n") {
        event.preventDefault();
        void state.mutateSelected(emailIds, { kind: "junk", junk: true });
        return;
      }

      if (key === "u") {
        event.preventDefault();
        void state.mutateSelected(emailIds, { kind: "junk", junk: false });
        return;
      }

      if (key === "r") {
        const latest = active.messages[active.messages.length - 1];
        if (!latest) return;
        event.preventDefault();
        // Same fork as the reading pane's Reply: a draft is continued, not answered.
        // Without this the keyboard path — the normal way to move through a Drafts
        // mailbox — kept minting a second draft per press.
        if (latest.isDraft) {
          void state.editDraft(draftSeedFromMessage(latest));
          return;
        }
        const to =
          latest.replyTo.length > 0 ? latest.replyTo : latest.from;
        state.openComposer({
          accountId: latest.accountId,
          threadId: latest.threadId,
          ...replyThreadHeaders(latest),
          to,
          subject: buildReplySubject(latest.subject),
          textBody: buildQuotedReplyText(latest),
        });
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const handleRowClick = (
    event: ReactMouseEvent,
    thread: MailThreadSummary,
  ) => handleThreadClick(event, thread, openThread);

  const handleExecuteSwipe = (
    thread: MailThreadSummary,
    action: ResolvedSwipeAction,
  ) => {
    if (action.isSnooze) {
      setSnoozeTargetThread(thread);
      return;
    }
    if (action.mutation) {
      void mutateThread(thread, action.mutation);
    }
  };

  return (
    <MenuPanel width={372}>
      <div
        data-testid="mail-thread-list"
        className="flex min-h-0 flex-1 flex-col overflow-hidden"
      >
        <div className="flex shrink-0 items-center justify-between gap-2 px-4 pb-2 pt-3">
          <div className="flex min-w-0 items-center gap-1.5">
            <MutedCaption className="m3-tabular m3-label-medium">
              {searchResults !== null
                ? `${searchResults.length} result${searchResults.length === 1 ? "" : "s"}`
                : showingSnoozed
                  ? `${displayedThreads.length} snoozed`
                  : showingSmartView
                    ? `${activeSmartView?.name ?? "Smart View"} · ${displayedThreads.length}`
                    : `${displayedThreads.length} thread${displayedThreads.length === 1 ? "" : "s"}`}
            </MutedCaption>
            {searchResults !== null && searchQuery.trim() ? (
              <button
                type="button"
                data-testid="mail-active-search-pill"
                onClick={() => void runSearch("", false)}
                aria-label="Clear search filter"
                className="inline-flex h-6 max-w-[180px] cursor-pointer items-center gap-1 rounded-[8px] bg-m3-secondary-container px-2 text-[11px] font-semibold text-m3-on-secondary-container transition-colors hover:brightness-105"
              >
                <span className="truncate">{searchQuery}</span>
                <X className="size-3 shrink-0" />
              </button>
            ) : null}
            {searchResults === null && !showingSnoozed && smartFilter !== "all" ? (
              <button
                type="button"
                data-testid="mail-active-smart-filter"
                onClick={() => void setSmartFilter("all")}
                aria-label={`Clear ${SMART_FILTER_LABELS[smartFilter]} filter`}
                className="inline-flex h-6 cursor-pointer items-center gap-1 rounded-[8px] bg-m3-secondary-container px-2 text-[11px] font-semibold text-m3-on-secondary-container transition-colors hover:brightness-105"
              >
                <span>{SMART_FILTER_LABELS[smartFilter]}</span>
                <X className="size-3" />
              </button>
            ) : null}
          </div>
          {searchResults !== null ? (
            <Select
              value={searchSort}
              onValueChange={(val) => void setSearchSort(val as MailSearchSort)}
            >
              <SelectTrigger
                aria-label="Sort search results"
                data-testid="mail-thread-list-search-sort"
                className="h-6 w-auto shrink-0 gap-1 rounded-[8px] border-m3-outline-variant/80 px-2 text-[11px]"
              >
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {THREAD_LIST_SEARCH_SORT_OPTIONS.map((opt) => (
                  <SelectItem key={opt.value} value={opt.value}>
                    {opt.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          ) : null}
        </div>

        <ThreadSelectionActions
          threads={displayedThreads}
          selectedIds={selectedIds}
          contexts={new Map(displayedThreads.map((thread) => [thread.id, bulkMailboxContext(thread)]))}
          onMutate={mutateThreads}
          onClear={clearSelection}
        />

        <div className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto overscroll-x-none px-2 pb-3 pt-0.5">
          {accounts.length === 0 ? (
            <div className="flex flex-1 items-center justify-center p-6 text-center">
              <MutedCaption as="p">No mail account connected.</MutedCaption>
            </div>
          ) : activeLoading && displayedThreads.length === 0 ? (
            <div className="flex flex-1 items-center justify-center p-6 text-center">
              <MutedCaption as="p">Loading conversations…</MutedCaption>
            </div>
          ) : displayedThreads.length === 0 ? (
            <div className="flex flex-1 items-center justify-center p-6 text-center">
              <MutedCaption as="p">
                {searchResults !== null
                  ? "No matching messages."
                  : showingSnoozed
                    ? "No snoozed conversations."
                    : "No conversations in this view."}
              </MutedCaption>
            </div>
          ) : (
            displayedThreads.map((thread) => {
              const selected = thread.id === activeThreadId;
              const multiSelected = selectedIds.has(thread.id);
              const unread = thread.unreadCount > 0;
              const primarySender = thread.participants[0];
              const snoozeEntry = snoozeByThreadId.get(thread.id);
              const reminderInfo = showingSmartView
                ? reminderByThreadId.get(thread.id) ?? null
                : null;
              const mailboxContext = threadMailboxContext(thread);
              const resolvedHoverActions = previewActions
                .filter((action) => action !== "star")
                .map((action) =>
                  resolveSwipeAction(
                    action,
                    mailboxContext.role,
                    unread,
                    thread.isFlagged,
                    mailboxContext,
                  ),
                )
                .filter(
                  (
                    action,
                    index,
                    actions,
                  ): action is ResolvedSwipeAction =>
                    action !== null &&
                    action.mutation !== undefined &&
                    actions.findIndex((candidate) =>
                      sameMailMutation(candidate?.mutation, action.mutation),
                    ) === index,
                );
              const rowContent = (
                <div
                  role="button"
                  tabIndex={0}
                  data-testid={`mail-thread-row-${thread.id}`}
                  data-multi-selected={multiSelected}
                  aria-pressed={multiSelected}
                  onClick={(event) => handleRowClick(event, thread)}
                  onKeyDown={(event) => {
                    // Only keys the ROW itself received. The quick-action buttons
                    // below live inside this element, and a key they receive
                    // bubbles here too: `preventDefault()` on a Space keydown is
                    // what cancels a button's activation, so an unconditional
                    // handler here made every quick action unreachable by
                    // keyboard — Space did nothing and Enter opened the row
                    // instead of pressing the button. A focused child is not the
                    // row being activated, so its keys are left alone.
                    if (event.target !== event.currentTarget) return;
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      openThread(thread.id);
                    }
                  }}
                  className={cn(
                    "group relative flex w-full cursor-pointer items-start gap-2.5 rounded-[16px] px-3 py-2.5 text-left transition-[background-color,box-shadow] duration-150",
                    selected || multiSelected
                      ? "bg-m3-secondary-container text-m3-on-secondary-container shadow-xs"
                      : unread
                        ? "bg-m3-surface-high/45 hover:bg-m3-surface-high/80"
                        : "hover:bg-surface-hover",
                  )}
                >
                  <ThreadSelectionCheckbox
                    threadId={thread.id}
                    selected={multiSelected}
                    onToggle={() => toggleSelected(thread.id)}
                  />
                  <SenderAvatar
                    name={primarySender?.name}
                    email={primarySender?.email}
                    unread={unread}
                    className="mt-0.5 ml-4"
                  />
                  <div className="flex min-w-0 flex-1 flex-col gap-0.5">
                    <div className="flex items-center gap-1.5">
                      {unread ? (
                        <span
                          aria-label="Unread"
                          className="sr-only"
                        >
                          Unread
                        </span>
                      ) : null}
                      <span
                        className={cn(
                          "min-w-0 flex-1 truncate text-ui-sm",
                          unread
                            ? "m3-title-small-emph text-foreground"
                            : selected
                              ? "font-medium text-m3-on-secondary-container"
                              : "font-medium text-foreground-subtle",
                        )}
                      >
                        {formatParticipants(thread.participants)}
                      </span>
                      {thread.hasAttachments ? (
                        <Paperclip
                          aria-label="Has attachments"
                          className="size-3 shrink-0 text-foreground-subtlest"
                        />
                      ) : null}
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon-xs"
                        aria-label={thread.isFlagged ? "Unstar" : "Star"}
                        aria-pressed={thread.isFlagged}
                        title={thread.isFlagged ? "Unstar" : "Star"}
                        onClick={(e) => {
                          e.stopPropagation();
                          void mutateThread(thread, {
                            kind: "setFlagged",
                            flagged: !thread.isFlagged,
                          });
                        }}
                        className={cn(
                          "size-5 shrink-0",
                          thread.isFlagged
                            ? "text-warning hover:text-warning"
                            : "text-foreground-subtlest hover:text-warning",
                        )}
                      >
                        <Star
                          className={cn(
                            "size-3.5",
                            thread.isFlagged && "fill-current",
                          )}
                        />
                      </Button>
                      <MutedCaption className="m3-tabular shrink-0 text-[11px]">
                        {formatRelativeTime(thread.lastReceivedAt)}
                      </MutedCaption>
                    </div>

                    <div className="flex items-center gap-1.5">
                      <span
                        className={cn(
                          "min-w-0 flex-1 truncate text-ui-sm",
                          unread
                            ? "font-semibold text-foreground"
                            : selected
                              ? "text-m3-on-secondary-container"
                              : "text-foreground",
                        )}
                      >
                        {thread.subject || "(no subject)"}
                      </span>
                      {thread.messageCount > 1 ? (
                        <span className="m3-tabular shrink-0 rounded-full bg-surface px-1.5 py-0.5 text-[10px] font-bold leading-none text-foreground-subtle">
                          {thread.messageCount}
                        </span>
                      ) : null}
                    </div>

                    <MutedCaption as="p" className="line-clamp-2 text-[12px] leading-4">
                      {thread.snippet}
                    </MutedCaption>

                    {showingSnoozed && snoozeEntry ? (
                      <div className="mt-1 flex items-center justify-between gap-2">
                        <span
                          data-testid={`mail-snooze-pill-${thread.id}`}
                          className="inline-flex items-center gap-1 rounded-full bg-warning/15 px-2 py-0.5 text-[11px] font-medium text-warning"
                        >
                          <Clock className="size-3 shrink-0" />
                          <span>Until {formatSnoozeUntil(snoozeEntry.untilMs)}</span>
                        </span>
                        <Button
                          type="button"
                          variant="ghost"
                          size="xs"
                          data-testid={`mail-unsnooze-row-${thread.id}`}
                          onClick={(e) => {
                            e.stopPropagation();
                            if (activeAccountId) {
                              void unsnoozeThread(activeAccountId, thread.id, true);
                            }
                          }}
                          className="h-6 px-2 text-ui-xs text-foreground-subtle hover:text-foreground"
                        >
                          Unsnooze
                        </Button>
                      </div>
                    ) : null}

                    {showingSmartView && reminderInfo ? (
                      <div className="mt-1 flex flex-col gap-0.5">
                        <div className="flex items-center justify-between gap-2">
                          <span
                            data-testid={`mail-reminder-pill-${thread.id}`}
                            className={cn(
                              "inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-medium",
                              reminderInfo.kind === "waiting_for_reply"
                                ? "bg-warning/15 text-warning"
                                : "bg-m3-primary-container/80 text-m3-on-primary-container",
                            )}
                          >
                            {reminderInfo.kind === "waiting_for_reply" ? (
                              <Clock className="size-3 shrink-0" />
                            ) : (
                              <Bell className="size-3 shrink-0" />
                            )}
                            <span>
                              {reminderInfo.kind === "waiting_for_reply"
                                ? `Waiting ${reminderInfo.waitingDays ?? 3}d`
                                : "Needs reply"}
                            </span>
                          </span>
                          <Button
                            type="button"
                            variant="ghost"
                            size="xs"
                            data-testid={`mail-dismiss-reminder-${thread.id}`}
                            onClick={(e) => {
                              e.stopPropagation();
                              if (activeAccountId) {
                                void dismissReminder(activeAccountId, thread.id);
                              }
                            }}
                            className="h-6 px-2 text-ui-xs text-foreground-subtle hover:text-foreground"
                          >
                            Dismiss
                          </Button>
                        </div>
                        {reminderInfo.summary?.trim() ? (
                          <span
                            data-testid={`mail-reminder-summary-${thread.id}`}
                            className="truncate text-[11px] text-foreground-subtle"
                            title={reminderInfo.summary.trim()}
                          >
                            {reminderInfo.summary.trim()}
                          </span>
                        ) : null}
                      </div>
                    ) : null}
                  </div>

                  {showingSnoozed === false &&
                  resolvedHoverActions.length > 0 ? (
                    // Snoozed rows deliberately have no hover triage actions:
                    // their folder context is not reliable and Unsnooze is the
                    // dedicated recovery action, so moving them could be wrong.
                    <div
                      data-testid={`mail-thread-actions-${thread.id}`}
                      className="pointer-events-none absolute bottom-2 right-2.5 flex items-center gap-1 rounded-full border border-m3-outline-variant bg-popover/95 px-1.5 py-1 opacity-0 shadow-md backdrop-blur-xs transition-opacity duration-150 group-hover:pointer-events-auto group-hover:opacity-100 group-focus-within:pointer-events-auto group-focus-within:opacity-100"
                    >
                      {resolvedHoverActions.map((action) => {
                        const mutation = action.mutation;
                        if (!mutation) return null;
                        const label =
                          action.id === "markRead"
                            ? unread
                              ? "Mark read"
                              : "Mark unread"
                            : action.label;
                        return (
                          <Button
                            key={action.id}
                            type="button"
                            variant="ghost"
                            size="icon"
                            aria-label={label}
                            title={label}
                            onClick={(e) => {
                              e.stopPropagation();
                              void mutateThread(thread, mutation);
                            }}
                            className={cn(
                              "size-7",
                              action.id === "trash"
                                ? "text-destructive/85 hover:bg-destructive/15 hover:text-destructive"
                                : action.tone === "warning"
                                  ? "text-warning hover:bg-warning/15 hover:text-warning"
                                  : action.tone === "primary"
                                    ? "text-primary hover:bg-primary/15 hover:text-primary"
                                    : "text-brand hover:bg-brand/15 hover:text-brand",
                            )}
                          >
                            {action.icon}
                          </Button>
                        );
                      })}
                    </div>
                  ) : null}
                </div>
              );

              if (showingSnoozed) {
                return <div key={thread.id}>{rowContent}</div>;
              }

              return (
                <SwipeableThreadRow
                  key={thread.id}
                  threadId={thread.id}
                  enabled={true}
                  mouseEnabled={swipeMouseEnabled}
                  swipeRight={swipeRight}
                  swipeLeft={swipeLeft}
                  swipeLeftFull={swipeLeftFull}
                  activeMailboxRole={mailboxContext.role}
                  mailboxContext={mailboxContext}
                  unread={unread}
                  isFlagged={thread.isFlagged}
                  onExecuteAction={(action) => handleExecuteSwipe(thread, action)}
                >
                  {rowContent}
                </SwipeableThreadRow>
              );
            })
          )}

          {/*
            Paging affordance. mailListThreads returns one 50-thread page, so
            without this an 800-thread mailbox was unreachable except by guessing
            search terms. Hidden while a page is in flight (loading) so the button
            cannot be double-clicked into two appends, and hidden in search mode
            because a search result set is not a paged mailbox view.
          */}
          {searchResults === null &&
          !showingSnoozed &&
          (showingSmartView
            ? smartViewHasMore && !smartViewLoading
            : threadsHasMore && !loading) ? (
            <Button
              type="button"
              variant="ghost"
              size="sm"
              data-testid="mail-load-more"
              onClick={() =>
                void (showingSmartView
                  ? loadMoreSmartViewThreads()
                  : loadMoreThreads())
              }
              className="m-2 self-center"
            >
              Load more
            </Button>
          ) : null}
        </div>

        {snoozeTargetThread ? (
          <MailSnoozeMenu
            open={true}
            onOpenChange={(open) => {
              if (!open) setSnoozeTargetThread(null);
            }}
            onSelect={(untilMs, noReply) => {
              const target = snoozeTargetThread;
              setSnoozeTargetThread(null);
              if (activeAccountId && target) {
                void snoozeThread(activeAccountId, target, untilMs, noReply);
              }
            }}
            anchor={<span className="pointer-events-none fixed left-1/2 top-1/3 size-1" />}
          />
        ) : null}
      </div>
    </MenuPanel>
  );
}
