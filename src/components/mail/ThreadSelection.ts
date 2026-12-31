import { useEffect, useState, type MouseEvent as ReactMouseEvent } from "react";
import type { MailThreadSummary } from "../../lib/tauri";

interface SelectionState {
  ids: Set<string>;
  anchorId: string | null;
}

function toggle(ids: ReadonlySet<string>, id: string): Set<string> {
  const next = new Set(ids);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  return next;
}

function last(ids: ReadonlySet<string>): string | null {
  const values = [...ids];
  return values[values.length - 1] ?? null;
}

/** Selection for conversation rows in the left-hand MailThreadList. */
export function useThreadSelection(
  displayedThreads: readonly MailThreadSummary[],
  viewKey: readonly unknown[],
) {
  const [state, setState] = useState<SelectionState>({ ids: new Set(), anchorId: null });

  useEffect(() => {
    setState({ ids: new Set(), anchorId: null });
  }, viewKey);

  useEffect(() => {
    const visible = new Set(displayedThreads.map((thread) => thread.id));
    setState((current) => {
      const ids = new Set([...current.ids].filter((id) => visible.has(id)));
      const anchorId = current.anchorId && visible.has(current.anchorId)
        ? current.anchorId
        : last(ids);
      if (ids.size === current.ids.size && anchorId === current.anchorId) return current;
      return { ids, anchorId };
    });
  }, [displayedThreads]);

  const clearSelection = () => setState({ ids: new Set(), anchorId: null });

  const handleThreadClick = (
    event: ReactMouseEvent,
    thread: MailThreadSummary,
    onOpen: (id: string) => void,
  ) => {
    if (!event.shiftKey && !event.ctrlKey && !event.metaKey) {
      clearSelection();
      onOpen(thread.id);
      return;
    }
    event.preventDefault();
    const threadIds = displayedThreads.map((item) => item.id);
    setState((current) => {
      if (event.shiftKey) {
        const start = current.anchorId ? threadIds.indexOf(current.anchorId) : -1;
        const end = threadIds.indexOf(thread.id);
        if (start < 0 || end < 0) return { ids: new Set([thread.id]), anchorId: thread.id };
        return {
          ids: new Set(threadIds.slice(Math.min(start, end), Math.max(start, end) + 1)),
          anchorId: current.anchorId,
        };
      }
      const ids = toggle(current.ids, thread.id);
      return {
        ids,
        anchorId: ids.has(thread.id)
          ? thread.id
          : current.anchorId === thread.id
            ? last(ids)
            : current.anchorId,
      };
    });
  };

  const toggleSelected = (threadId: string) => {
    setState((current) => {
      const ids = toggle(current.ids, threadId);
      return {
        ids,
        anchorId: ids.has(threadId)
          ? threadId
          : current.anchorId === threadId
            ? last(ids)
            : current.anchorId,
      };
    });
  };

  return { selectedIds: state.ids, handleThreadClick, toggleSelected, clearSelection };
}
