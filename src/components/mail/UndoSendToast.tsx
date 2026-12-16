import { useEffect, useState } from "react";
import { Pencil, RotateCcw, RotateCw, X } from "lucide-react";
import { useMail, draftSeedFromOutboxEntry } from "../../store/mail";
import { MutedCaption } from "../MutedCaption";
import { Button } from "../ui/button";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";

/**
 * The outbox's whole surface — every status the store keeps, not just the ones with
 * a countdown.
 *
 * THE BUG THIS IS THE FIX FOR. This component filtered to `status === "queued"` and
 * was the ONLY outbox consumer in the frontend, so the two statuses the backend
 * actually produces after a send were invisible. A `failed` row (written by
 * `mark_outbox_failed`, and by `recover_stuck_sending_outbox` after a crash) is kept
 * by the store — `applyOutboxEvent` removes only sent/cancelled and
 * `list_active_outbox` selects `status IN ('queued','sending','failed')` — but it
 * matched no filter here and rendered nothing. The toast disappearing is ALSO the
 * visual for a delivered message, so a failed send and a successful one were
 * indistinguishable on screen, and `lastError` — carried from Rust all the way into
 * `OutboxEntry` — was displayed nowhere in the app.
 *
 * Three states now render, each with the affordance its status can actually honour:
 *
 *  - `queued`   — the undo window, with the countdown.
 *  - `sending`  — "Sending…", NO Undo. `cancel_outbox` fires
 *                 `WHERE id = ?1 AND status = 'queued'`, so a cancel asked for
 *                 mid-submission returns false having done nothing; an Undo button
 *                 here would be a control wired to a no-op.
 *  - `failed`   — the subject, the recipients and `lastError`, plus Retry and
 *                 Edit draft.
 *
 * Retry re-queues the entry's OWN draft id, identity, subject and recipients — the
 * same `draftEmailId` the send was queued with, so this re-sends that message rather
 * than a freshly composed one, and the re-armed row opens a fresh undo window. Edit
 * draft opens that same draft through `editDraft`, which is the recovery path when a
 * retry alone cannot help (a wrong recipient, a from-address the provider rejects):
 * the body was never lost, it is sitting in the draft the entry names.
 *
 * Dismiss RETIRES the row. It used not to exist, and that was not a cosmetic gap:
 * `cancel_outbox` was `WHERE status = 'queued'`, so a `failed` row had no retirement
 * path whatsoever while `list_active_outbox` kept selecting it — an undismissable
 * warning with a live send button on it, back every launch. `cancelSend` now accepts
 * a `failed` row too and emits `cancelled`, which `applyOutboxEvent` treats as
 * REMOVE, so the toast actually goes away.
 *
 * Retry is safe against double-sending because the backend re-arms the failed row in
 * place rather than queueing a second one: one live row per draft is a property of
 * the database, not of this component.
 */
export default function UndoSendToast() {
  const outbox = useMail((s) => s.outbox);
  const cancelSend = useMail((s) => s.cancelSend);
  const queueSend = useMail((s) => s.queueSend);
  const editDraft = useMail((s) => s.editDraft);

  const queued = outbox.filter((entry) => entry.status === "queued");
  const sending = outbox.filter((entry) => entry.status === "sending");
  const failed = outbox.filter((entry) => entry.status === "failed");
  const [nowMs, setNowMs] = useState(() => Date.now());

  // The countdown only needs to tick while an undo window is actually open. A
  // failure has no deadline to count down to, so it must not hold a 500ms interval.
  useEffect(() => {
    if (queued.length === 0) return;
    setNowMs(Date.now());
    const interval = window.setInterval(() => {
      setNowMs(Date.now());
    }, 500);
    return () => window.clearInterval(interval);
  }, [queued.length]);

  if (queued.length === 0 && sending.length === 0 && failed.length === 0) {
    return null;
  }

  return (
    <div
      data-testid="undo-send-toast"
      role="status"
      aria-live="polite"
      className="fixed right-4 bottom-4 z-50 flex flex-col gap-2"
    >
      {failed.map((entry) => (
        <div
          key={entry.id}
          data-testid={`outbox-failed-${entry.id}`}
          className="flex items-center gap-3 rounded-2xl border border-destructive/50 bg-popover px-4 py-3 text-popover-foreground shadow-xl"
        >
          <div className="flex min-w-0 flex-col">
            <span className="truncate m3-label-large-emph text-destructive">
              Not sent
            </span>
            <span className="truncate text-ui-sm font-medium text-foreground">
              {entry.subject || "(no subject)"}
            </span>
            <MutedCaption className="truncate">
              {entry.toSummary || "No recipients"}
            </MutedCaption>
            <MutedCaption className="truncate">
              {entry.lastError ?? "Send failed"}
            </MutedCaption>
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            <Button
              type="button"
              variant="tonal"
              size="xs"
              onClick={() =>
                void queueSend({
                  accountId: entry.accountId,
                  draftEmailId: entry.draftEmailId,
                  identityId: entry.identityId,
                  subject: entry.subject,
                  toSummary: entry.toSummary,
                  // This send did not come from the composer, so it must not close
                  // it: an unrelated unsaved draft would be discarded.
                  keepComposerOpen: true,
                })
              }
            >
              <RotateCw className="size-3" />
              Retry
            </Button>
            <Button
              type="button"
              variant="outline"
              size="xs"
              onClick={() => void editDraft(draftSeedFromOutboxEntry(entry))}
            >
              <Pencil className="size-3" />
              Edit draft
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="xs"
              aria-label={`Dismiss the failed send of ${entry.subject || "this message"}`}
              onClick={() => void cancelSend(entry.id)}
            >
              <X className="size-3" />
              Dismiss
            </Button>
          </div>
        </div>
      ))}

      {sending.map((entry) => (
        <div
          key={entry.id}
          data-testid={`outbox-sending-${entry.id}`}
          className="flex items-center gap-3 rounded-2xl bg-m3-inverse-surface px-4 py-2.5 text-m3-inverse-on-surface shadow-xl"
        >
          <M3LoadingIndicator size="sm" label="Sending" />
          <div className="flex min-w-0 flex-col">
            <span className="truncate text-ui-sm font-medium">
              Sending…
            </span>
            <span className="truncate text-ui-xs opacity-80">
              {entry.subject || "(no subject)"} · {entry.toSummary}
            </span>
          </div>
        </div>
      ))}

      {queued.map((entry) => {
        const secsLeft = Math.max(
          0,
          Math.ceil((entry.sendAtMs - nowMs) / 1000),
        );
        return (
          <div
            key={entry.id}
            className="flex items-center gap-3 rounded-2xl bg-m3-inverse-surface px-4 py-2.5 text-m3-inverse-on-surface shadow-xl"
          >
            <div className="flex min-w-0 flex-col">
              <span className="truncate text-ui-sm font-medium">
                Sending to {entry.toSummary}
              </span>
              <span className="truncate text-ui-xs opacity-80 m3-tabular">
                {entry.subject || "(no subject)"} · {secsLeft}s
              </span>
            </div>
            <Button
              type="button"
              variant="ghost"
              size="xs"
              onClick={() => void cancelSend(entry.id)}
              className="font-semibold text-m3-inverse-primary hover:bg-m3-inverse-on-surface/10"
            >
              <RotateCcw className="size-3" />
              Undo
            </Button>
          </div>
        );
      })}
    </div>
  );
}
