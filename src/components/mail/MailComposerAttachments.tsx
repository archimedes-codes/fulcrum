import { Maximize2, Minimize2, Minus, Paperclip, X } from "lucide-react";
import type { DraftAttachment } from "../../lib/tauri";
import { MutedCaption } from "../MutedCaption";
import { Button } from "../ui/button";
import { M3LoadingIndicator } from "../ui/M3LoadingIndicator";
import { formatAttachmentSize } from "./mailComposerHelpers";

export function MailComposerHeader({
  isReply,
  saveState,
  expanded,
  onMinimize,
  onToggleExpand,
  onClose,
}: {
  isReply: boolean;
  saveState: "idle" | "saving" | "saved";
  expanded: boolean;
  onMinimize: () => void;
  onToggleExpand: () => void;
  onClose: () => void;
}) {
  return (
    <header className="flex shrink-0 items-center justify-between gap-2 border-b border-m3-outline-variant/70 px-5 py-3">
      <span className="min-w-0 truncate m3-title-medium-emph text-foreground">
        {isReply ? "Reply" : "New Message"}
      </span>
      <div className="flex shrink-0 items-center gap-1.5">
        {saveState === "saving" ? (
          <MutedCaption className="rounded-full bg-m3-surface-high px-2.5 py-0.5">
            Saving draft…
          </MutedCaption>
        ) : saveState === "saved" ? (
          <MutedCaption className="rounded-full bg-m3-surface-high px-2.5 py-0.5">
            Draft saved
          </MutedCaption>
        ) : null}
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          aria-label="Minimize composer"
          title="Minimize"
          onClick={onMinimize}
        >
          <Minus className="size-3.5" />
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          aria-label={expanded ? "Restore composer size" : "Expand composer"}
          title={expanded ? "Restore size" : "Expand"}
          onClick={onToggleExpand}
        >
          {expanded ? (
            <Minimize2 className="size-3.5" />
          ) : (
            <Maximize2 className="size-3.5" />
          )}
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          aria-label="Close composer"
          title="Close (keep draft)"
          onClick={onClose}
        >
          <X className="size-3.5" />
        </Button>
      </div>
    </header>
  );
}

export function MailComposerAttachments({
  attachments,
  uploadingCount,
  onRemove,
}: {
  attachments: DraftAttachment[];
  uploadingCount: number;
  onRemove: (blobId: string) => void;
}) {
  if (attachments.length === 0 && uploadingCount === 0) return null;

  return (
    <div
      data-testid="mail-composer-attachments"
      className="flex shrink-0 flex-wrap items-center gap-1.5 border-t border-m3-outline-variant/60 px-5 py-2.5"
    >
      {attachments.map((att) => (
        <span
          key={att.blobId}
          className="inline-flex max-w-64 items-center gap-1.5 rounded-[8px] border border-m3-outline-variant bg-m3-surface-low px-2.5 py-1 text-ui-xs text-foreground"
        >
          <Paperclip className="size-3 shrink-0 text-foreground-subtle" />
          <span className="truncate">{att.name}</span>
          {att.size > 0 ? (
            <span className="shrink-0 text-foreground-subtlest m3-tabular">
              {formatAttachmentSize(att.size)}
            </span>
          ) : null}
          <button
            type="button"
            aria-label={`Remove attachment ${att.name}`}
            onClick={() => onRemove(att.blobId)}
            className="shrink-0 rounded-full p-0.5 text-foreground-subtle hover:bg-hover hover:text-foreground"
          >
            <X className="size-3" />
          </button>
        </span>
      ))}
      {uploadingCount > 0 ? (
        <span className="inline-flex items-center gap-1.5 rounded-[8px] border border-m3-outline-variant/60 bg-m3-surface-low/60 px-2.5 py-1 text-ui-xs text-foreground-subtle">
          <M3LoadingIndicator size="sm" label="Uploading files" />
          <span>
            Uploading {uploadingCount}{" "}
            {uploadingCount === 1 ? "file…" : "files…"}
          </span>
        </span>
      ) : null}
    </div>
  );
}
