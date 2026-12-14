import { useMemo, useState } from "react";
import type { ReactElement } from "react";
import { Trash2Icon } from "lucide-react";

import { Button } from "@/components/ui/button";
import type { SessionInfo } from "@/lib/tauri";
import { basenameOfPath } from "@/lib/paths";
import { titleFor } from "@/lib/sessionTitle";
import { sessionFieldOf } from "@/lib/sessionLookup";
import { relativeTimeFor } from "@/lib/sessionTime";
import { detachedSessions, useSessions } from "@/store/sessions";
import DeleteSessionDialog from "../DeleteSessionDialog";
import ClearDetachedSessionsDialog from "./ClearDetachedSessionsDialog";
import { SettingsBadge, SettingsDataRow, SettingsGroupCard } from "./primitives";

/**
 * One **Detached** row: the title (the one rule, `titleFor`), the FULL `cwd`,
 * an `archived` badge on the rows that carry the flag, the relative time (or an
 * empty slot), and the one action — Delete (the existing per-row confirm).
 *
 * The markup follows `McpSection`'s `McpRow` (a `SettingsDataRow` shell — the
 * `border-t` divider row — with a `min-w-0 flex-1` text column and ghost icon
 * buttons), NOT `SettingsRow`:
 * `SettingsRow` is a label/control grid for a preference, and this is a list of
 * data. The full path is on the row because this section is cross-Space — the
 * path is the one thing that says which folder a row came from (the confirm
 * dialog, which only asks how wide the sweep is, gets those same full paths).
 */
function DetachedSessionRow({
  row,
  onDelete,
  recencyMap,
}: {
  row: SessionInfo;
  onDelete: () => void;
  /** The boot recency map, selected ONCE at the section level and passed down.
   *  Required: for a row whose transcript was never opened this boot it is the
   *  only evidence there is, and the section's own rule (`recencyOf`, reached
   *  through `relativeTimeFor`) is what reads it. */
  recencyMap: Record<string, number>;
}): ReactElement {
  const messages = useSessions((s) => s.messages[row.sessionId]);
  const title = titleFor(messages, basenameOfPath(row.cwd), row.title);
  const time = relativeTimeFor(row.sessionId, messages, recencyMap);
  return (
    <SettingsDataRow>
      <div className="flex flex-wrap items-center gap-x-2 gap-y-2">
        <div className="min-w-0 flex-1">
          <div className="truncate text-ui-base font-medium text-foreground">
            {title}
          </div>
          <div className="truncate text-ui-sm text-foreground-subtle">
            {row.cwd}
          </div>
        </div>
        {row.archived ? <SettingsBadge>archived</SettingsBadge> : null}
        {time !== null ? (
          <span className="text-ui-sm text-foreground-subtle">{time}</span>
        ) : (
          // Empty slot — keeps the buttons aligned when NEITHER side can prove
          // recency: no transcript loaded this boot AND no boot-map stamp (the
          // shape a Session that closed this boot is left in).
          <span className="size-4" />
        )}
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          aria-label={`Delete ${title}`}
          title="Delete this session"
          onClick={onDelete}
        >
          <Trash2Icon className="size-3.5" />
        </Button>
      </div>
    </SettingsDataRow>
  );
}

/**
 * Settings → **Detached sessions**: every stored Session whose **Space** tab is
 * closed (ADR 0016's 2026-10-21 amendment — the second door ADR 0016 requires
 * once the sidebar's Archived section is scoped to the active Space). Archived
 * and unarchived rows both qualify: an unarchived Session of a closed Space has
 * always been equally invisible.
 *
 * TWO actions and nothing else — **Delete** (per row, behind
 * `DeleteSessionDialog`) and **Clear all** (the widest blast radius in the app,
 * behind the counted confirm). The third, **Reopen Space**, went with the Space
 * tabs: it called `addSpace(row.cwd)` to put a tab back, and there is no tab
 * strip to put one into.
 *
 * It reads the sessions store DIRECTLY — no new Rust command, no new fetch,
 * nothing to invalidate: `App.tsx` loads `listSessions(true)` at boot and
 * `deleteSession` removes the id from all three lists.
 */
export default function SessionsSection(): ReactElement {
  // Individual selectors (the `SpacesList` pattern) — one subscription per
  // slice, so an unrelated store write does not re-render this list.
  const sessions = useSessions((s) => s.sessions);
  const historySessions = useSessions((s) => s.historySessions);
  const archivedSessions = useSessions((s) => s.archivedSessions);
  const messages = useSessions((s) => s.messages);
  // The boot recency map — ONE subscription at the section level, passed down as
  // a prop, so no row adds a subscription of its own. Safe under the streamed-
  // slice rule: `sessionRecency` is a boot snapshot replaced whole by
  // `setSessionRecency`, never a per-token slice (that hazard is `messages`, and
  // a ROW still reads only its own transcript). Its identity changes only when
  // `setSessionRecency` replaces the map whole, so an unrelated store write does
  // not re-render this list off it.
  const sessionRecency = useSessions((s) => s.sessionRecency);
  const deleteSession = useSessions((s) => s.deleteSession);

  /**
   * The fourth argument is the LIVE list (`sessions`, not `historySessions`):
   * `detachedSessions` subtracts live ids because the Close-anyway path can
   * leave a live Session with no Space row, and passing the stored list there
   * would exclude nothing and let live rows leak into this section.
   */
  // THE FIRST ARGUMENT IS AN EMPTY LIST, and that is the whole of the Spaces
  // cut reaching this section. `detachedSessions`'s predicate is "this row's
  // `cwd` matches no Space row", and there is no `spaces` slice to match against
  // any more — so every stored or archived Session is detached, which is the
  // honest answer: the Space sidebar that used to file rows away is gone, and
  // this is the app's only list of stored Sessions. See `detachedSessions`'s own
  // docblock for why the parameter survives rather than being removed.
  const detached = useMemo(
    () => detachedSessions([], historySessions, archivedSessions, sessions),
    [historySessions, archivedSessions, sessions],
  );

  /**
   * The DISTINCT folder PATHS of the detached rows, for the confirm dialog.
   * Full paths and NOT base names on purpose: two different folders can share
   * a base name (`/home/alice/proj` and `/mnt/backup/proj`), and deduping by
   * base name would collapse them into one entry — undercounting the very
   * number this dialog exists to state. The rows keep showing `basenameOfPath`
   * for their title/space-name; only the dialog's list carries the path.
   */
  const folders = useMemo(
    () => [...new Set(detached.map((row) => row.cwd))],
    [detached],
  );

  const [clearOpen, setClearOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<SessionInfo | null>(null);

  // The delete confirm's title, from the LIVE row — a title minted by the naming
  // pass while the dialog is open must relabel it, so the frozen `deleteTarget`
  // snapshot cannot be the source. A hook call, so it lives HERE (unconditional)
  // and not inside the JSX; `sessionFieldOf` returns a primitive through the one
  // three-list walk, so this stays the stable-value selector zustand v5 requires
  // (`lib/sessionLookup.ts`).
  const deleteTargetLiveTitle = useSessions((s) =>
    sessionFieldOf(s, deleteTarget?.sessionId, "title"),
  );

  /**
   * Clear all: best-effort, one delete per listed row. The ids are captured
   * BEFORE the first `await` — the store mutates as each delete lands, so a
   * list read afterwards would be missing the rows already gone. Each failure
   * is logged and the dialog closes unconditionally, partial failure included
   * (`closeSpace`'s `Promise.allSettled` + per-rejection `console.error` loop
   * is the precedent): a dialog stuck open after a swallowed failure is worse,
   * and the surviving rows stay listed here so they can be retried.
   */
  const clearAll = async (): Promise<void> => {
    const ids = detached.map((row) => row.sessionId);
    const settled = await Promise.allSettled(ids.map((id) => deleteSession(id)));
    for (const result of settled) {
      if (result.status === "rejected") {
        console.error("failed to delete a detached session:", result.reason);
      }
    }
    setClearOpen(false);
  };

  return (
    <div className="space-y-3">
      <SettingsGroupCard>
        {detached.length === 0 ? (
          <div className="px-4 py-3 text-ui-base text-foreground-subtle">
            No detached sessions. Every stored session belongs to an open Space.
          </div>
        ) : (
          detached.map((row) => (
            <DetachedSessionRow
              key={row.sessionId}
              row={row}
              recencyMap={sessionRecency}
              onDelete={() => setDeleteTarget(row)}
            />
          ))
        )}
      </SettingsGroupCard>
      <Button
        type="button"
        disabled={detached.length === 0}
        onClick={() => setClearOpen(true)}
      >
        Clear all
      </Button>
      {clearOpen && (
        <ClearDetachedSessionsDialog
          count={detached.length}
          folders={folders}
          onConfirm={() => void clearAll()}
          onClose={() => setClearOpen(false)}
        />
      )}
      {deleteTarget && (
        <DeleteSessionDialog
          // The SAME title rule the row used, so the confirm names exactly the
          // row it deletes — with the LIVE title winning over the click-time
          // snapshot (`deleteTargetLiveTitle`).
          title={titleFor(
            messages[deleteTarget.sessionId],
            basenameOfPath(deleteTarget.cwd),
            deleteTargetLiveTitle ?? deleteTarget.title,
          )}
          onConfirm={() => {
            // Closes on success AND on failure (a stuck-open dialog is worse);
            // the failure is logged, the row remains listed.
            deleteSession(deleteTarget.sessionId)
              .then(() => setDeleteTarget(null))
              .catch((err) => {
                console.error("Failed to delete session:", err);
                setDeleteTarget(null);
              });
          }}
          onClose={() => setDeleteTarget(null)}
        />
      )}
    </div>
  );
}
