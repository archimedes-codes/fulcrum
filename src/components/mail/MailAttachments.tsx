import { useState } from "react";
import { Check, Download, File } from "lucide-react";
import {
  externalOpen,
  mailDownloadAttachment,
  type MailAttachment,
} from "../../lib/tauri";
import { cn } from "../lib/utils";
import { MutedCaption } from "../MutedCaption";
import { Button } from "../ui/button";
import { formatFileSize } from "./mailReadingHelpers";

interface MailAttachmentsProps {
  accountId: string;
  attachments: MailAttachment[];
}

export default function MailAttachments({
  accountId,
  attachments,
}: MailAttachmentsProps) {
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [downloading, setDownloading] = useState(false);

  const download = async (attachment: MailAttachment) => {
    const downloaded = await mailDownloadAttachment(
      accountId,
      attachment.blobId,
      attachment.name || attachment.blobId,
    );
    await externalOpen(downloaded.filePath);
  };

  const downloadOne = async (attachment: MailAttachment) => {
    setDownloading(true);
    try {
      await download(attachment);
    } finally {
      setDownloading(false);
    }
  };

  const downloadSelected = async () => {
    setDownloading(true);
    try {
      const chosen = attachments.filter((attachment) =>
        selected.has(attachment.blobId),
      );
      for (const attachment of chosen) {
        await download(attachment);
      }
    } finally {
      setDownloading(false);
    }
  };

  if (attachments.length === 0) return null;

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-2">
        <MutedCaption>
          {attachments.length} attachment{attachments.length === 1 ? "" : "s"}
        </MutedCaption>
        <Button
          type="button"
          variant="tonal"
          size="sm"
          disabled={selected.size === 0 || downloading}
          onClick={() => void downloadSelected()}
        >
          <Download className="size-3.5" />
          Download selected
          {selected.size > 0 ? ` (${selected.size})` : ""}
        </Button>
      </div>
      <div className="flex flex-col gap-2">
        {attachments.map((attachment) => {
          const name = attachment.name || attachment.blobId;
          const checked = selected.has(attachment.blobId);
          return (
            <div
              key={attachment.blobId}
              className={cn(
                "flex min-h-14 items-center gap-3 rounded-[12px] border border-m3-outline-variant/75 bg-m3-surface-low/60 px-3 py-1 transition-colors",
                checked && "border-primary/40 bg-m3-secondary-container/60",
              )}
            >
              <label className="inline-flex size-12 shrink-0 cursor-pointer items-center justify-center rounded-full focus-within:ring-2 focus-within:ring-ring/50">
                <input
                  type="checkbox"
                  checked={checked}
                  aria-label={`Select ${name}`}
                  onChange={() =>
                    setSelected((previous) => {
                      const next = new Set(previous);
                      if (next.has(attachment.blobId)) {
                        next.delete(attachment.blobId);
                      } else {
                        next.add(attachment.blobId);
                      }
                      return next;
                    })
                  }
                  className="peer sr-only"
                />
                <span
                  aria-hidden="true"
                  className={cn(
                    "inline-flex size-[18px] items-center justify-center rounded-[2px] border-2 border-foreground-subtle bg-transparent text-transparent transition-colors peer-checked:border-primary peer-checked:bg-primary peer-checked:text-primary-foreground peer-focus-visible:ring-2 peer-focus-visible:ring-ring/50",
                  )}
                >
                  {checked ? <Check className="size-3.5" /> : null}
                </span>
              </label>
              <File
                aria-hidden="true"
                className="size-7 shrink-0 text-foreground-subtle"
              />
              <div className="min-w-0 flex-1">
                <div
                  className="truncate m3-title-small-emph text-foreground"
                  title={name}
                >
                  {name}
                </div>
                <MutedCaption className="m3-tabular">
                  {formatFileSize(attachment.size)}
                </MutedCaption>
              </div>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                aria-label={`Download ${name}`}
                title={`Download ${name}`}
                disabled={downloading}
                onClick={() => void downloadOne(attachment)}
                className="size-12 shrink-0"
              >
                <Download className="size-4" />
              </Button>
            </div>
          );
        })}
      </div>
    </div>
  );
}
