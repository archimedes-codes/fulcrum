import { Clock, MailOpen, ShieldAlert, ShieldCheck, Star } from "lucide-react";
import type { MailMutation, MailThreadSummary } from "../../lib/tauri";
import { cn } from "../lib/utils";
import { Button } from "../ui/button";
import MailSnoozeMenu from "./MailSnoozeMenu";
import type { ReadingActions } from "./mailReadingActions";

interface TriageActionsProps {
  summary: MailThreadSummary;
  actions: ReadingActions;
  activeAccountId: string | null;
  mutateSelected: (
    ids: string[],
    mutation: MailMutation,
  ) => Promise<unknown>;
  snoozeThread: (
    accountId: string,
    thread: MailThreadSummary,
    untilMs: number,
    noReply?: boolean,
  ) => Promise<unknown>;
  unsnoozeThread: (
    accountId: string,
    threadId: string,
    restoreToInbox?: boolean,
  ) => Promise<unknown>;
}

export function ReadingTriageActions({
  summary,
  actions,
  activeAccountId,
  mutateSelected,
  snoozeThread,
  unsnoozeThread,
}: TriageActionsProps) {
  const {
    isSnoozed,
    allMessageIds,
    allSeen,
    archiveAction,
    trashAction,
    junkMutation,
    showArchiveAction,
  } = actions;

  return (
    <div className="flex flex-wrap items-center gap-0.5">
      {showArchiveAction && archiveAction?.mutation ? (
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={() => {
            const mutation = archiveAction.mutation;
            if (mutation) void mutateSelected(allMessageIds, mutation);
          }}
          className="text-foreground-subtle hover:text-foreground"
        >
          {archiveAction.icon}
          {archiveAction.label}
        </Button>
      ) : null}
      {isSnoozed ? (
        <Button
          type="button"
          variant="ghost"
          size="sm"
          data-testid="mail-reading-unsnooze"
          onClick={() => {
            if (activeAccountId) {
              void unsnoozeThread(activeAccountId, summary.id, true);
            }
          }}
          className="text-warning hover:text-warning"
        >
          <Clock className="size-3.5" />
          Unsnooze
        </Button>
      ) : (
        <MailSnoozeMenu
          onSelect={(untilMs, noReply) => {
            if (activeAccountId) {
              void snoozeThread(activeAccountId, summary, untilMs, noReply);
            }
          }}
          trigger={
            <Button
              type="button"
              variant="ghost"
              size="sm"
              data-testid="mail-reading-snooze"
              className="text-foreground-subtle hover:text-foreground"
            >
              <Clock className="size-3.5" />
              Snooze
            </Button>
          }
        />
      )}
      <Button
        type="button"
        variant="ghost"
        size="sm"
        onClick={() =>
          void mutateSelected(allMessageIds, {
            kind: "setFlagged",
            flagged: !summary.isFlagged,
          })
        }
        className="text-foreground-subtle hover:text-foreground"
      >
        <Star
          className={cn(
            "size-3.5",
            summary.isFlagged
              ? "fill-current text-warning"
              : "text-foreground-subtle",
          )}
        />
        {summary.isFlagged ? "Unstar" : "Star"}
      </Button>
      <Button
        type="button"
        variant="ghost"
        size="sm"
        onClick={() =>
          void mutateSelected(allMessageIds, {
            kind: "markSeen",
            seen: !allSeen,
          })
        }
        className="text-foreground-subtle hover:text-foreground"
      >
        <MailOpen className="size-3.5" />
        {allSeen ? "Mark unread" : "Mark read"}
      </Button>
      {/* Message-state-based Junk stays available in snoozed view; folder-changing archive/trash actions are suppressed. */}
      <Button
        type="button"
        variant="ghost"
        size="sm"
        onClick={() => void mutateSelected(allMessageIds, junkMutation)}
        className="text-foreground-subtle hover:text-foreground"
      >
        {junkMutation.junk ? (
          <ShieldAlert className="size-3.5" />
        ) : (
          <ShieldCheck className="size-3.5" />
        )}
        {junkMutation.junk ? "Junk" : "Not junk"}
      </Button>
      {trashAction?.mutation ? (
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={() => {
            const mutation = trashAction.mutation;
            if (mutation) void mutateSelected(allMessageIds, mutation);
          }}
          className="text-foreground-subtle hover:text-foreground"
        >
          {trashAction.icon}
          {trashAction.label}
        </Button>
      ) : null}
    </div>
  );
}
