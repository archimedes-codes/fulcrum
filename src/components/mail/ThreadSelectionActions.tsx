import type { ReactNode } from "react";
import { MailOpen, Star, X } from "lucide-react";
import type { MailMutation, MailThreadSummary } from "../../lib/tauri";
import { sameMailMutation, type MailboxActionContext } from "../../lib/mailActions";
import { resolveSwipeAction, type ResolvedSwipeAction } from "./SwipeableThreadRow";
import { Button } from "../ui/button";
import { cn } from "../lib/utils";

export function ThreadSelectionCheckbox({ threadId, selected, onToggle }: {
  threadId: string;
  selected: boolean;
  onToggle: () => void;
}) {
  return (
    <input
      type="checkbox"
      aria-label={`Select conversation ${threadId}`}
      title="Select conversation"
      checked={selected}
      onClick={(event) => event.stopPropagation()}
      onChange={onToggle}
      className={cn(
        "absolute left-2 top-2 z-20 size-4 shrink-0 cursor-pointer accent-[var(--m3-primary)] opacity-0 transition-opacity focus:opacity-100 group-hover:opacity-100 group-focus-within:opacity-100",
        selected && "opacity-100",
      )}
    />
  );
}

interface ThreadSelectionActionsProps {
  threads: readonly MailThreadSummary[];
  selectedIds: ReadonlySet<string>;
  onMutate: (threads: MailThreadSummary[], mutation: MailMutation) => Promise<unknown>;
  onClear: () => void;
  contexts: ReadonlyMap<string, MailboxActionContext>;
}

function sharedAction(
  action: "archive" | "trash" | "junk",
  selected: readonly MailThreadSummary[],
  contexts: ReadonlyMap<string, MailboxActionContext>,
): ResolvedSwipeAction | null {
  const actions = selected.map((thread) => {
    const context = contexts.get(thread.id);
    return resolveSwipeAction(action, context?.role ?? null, thread.unreadCount > 0, thread.isFlagged, context);
  });
  const first = actions[0];
  if (!first?.mutation || actions.some((candidate) => !candidate?.mutation)) return null;
  return actions.every((candidate) => sameMailMutation(candidate?.mutation, first.mutation)) ? first : null;
}

export function ThreadSelectionActions({
  threads,
  selectedIds,
  onMutate,
  onClear,
  contexts,
}: ThreadSelectionActionsProps) {
  if (selectedIds.size === 0) return null;
  const selected = threads.filter((thread) => selectedIds.has(thread.id));
  const actions = [
    sharedAction("archive", selected, contexts),
    sharedAction("junk", selected, contexts),
    sharedAction("trash", selected, contexts),
  ].filter((action): action is ResolvedSwipeAction => action !== null)
    .filter((action, index, candidates) =>
      candidates.findIndex((candidate) =>
        sameMailMutation(candidate.mutation, action.mutation),
      ) === index,
    );
  const run = (mutation: MailMutation) => {
    onClear();
    void onMutate(selected, mutation);
  };
  const folderAction = (action: ResolvedSwipeAction): ReactNode => {
    const mutation = action.mutation;
    if (!mutation) return null;
    const label = mutation.kind === "restoreToInbox" ? "Inbox" : action.label;
    return (
      <Button key={action.id} type="button" variant="ghost" size="icon-sm" aria-label={`${label} selected`} title={`${label} selected`} onClick={() => run(mutation)}>
        {action.icon}
      </Button>
    );
  };
  return (
    <div data-testid="mail-thread-selection-actions" role="toolbar" aria-label={`${selectedIds.size} conversations selected`} className="flex shrink-0 flex-wrap items-center gap-1 border-b border-m3-outline-variant/70 bg-m3-secondary-container/60 px-3 py-2">
      <span className="mr-1 text-ui-sm font-medium text-m3-on-secondary-container">{selectedIds.size} selected</span>
      {actions.map(folderAction)}
      <Button type="button" variant="ghost" size="icon-sm" aria-label="Star selected" title="Star selected" onClick={() => run({ kind: "setFlagged", flagged: true })}><Star className="size-4" /></Button>
      <Button type="button" variant="ghost" size="icon-sm" aria-label="Mark selected as read" title="Mark selected as read" onClick={() => run({ kind: "markSeen", seen: true })}><MailOpen className="size-4" /></Button>
      <Button type="button" variant="ghost" size="icon-sm" aria-label="Clear conversation selection" title="Clear selection" onClick={onClear} className="ml-auto"><X className="size-4" /></Button>
    </div>
  );
}
