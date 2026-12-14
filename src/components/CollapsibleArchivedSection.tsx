import { useState, type ReactNode } from "react";
import {
  ArchiveIcon,
  ChevronDownIcon,
  ChevronRightIcon,
  Trash2Icon,
} from "lucide-react";
import { cn } from "./lib/utils";
import { RowButton } from "./RowButton";
import {
  ROW_HOVER_ACTION,
  SESSION_ROW_ACTION_ROW,
} from "./spaces/sessionRowStyles";
import { Button } from "./ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "./ui/dialog";

export interface CollapsibleArchivedSectionProps {
  count: number;
  holdsActiveRow: boolean;
  emptyText?: string;
  /** Singular item noun used in the "Delete all" tooltip and confirmation dialog. */
  noun?: string;
  /** When set (and `count > 0`), reveals a hover Trash button on the header that
   *  opens a confirmation dialog before deleting every item in this section. */
  onDeleteAll?: () => void | Promise<void>;
  children: ReactNode;
}

/**
 * Shared collapsible "Archived" section shell (used by both Spaces and Chat).
 *
 * Collapsed by default unless `holdsActiveRow` is true; once the user clicks
 * the toggle header, their explicit choice wins for the lifetime of this mount.
 */
export function CollapsibleArchivedSection({
  count,
  holdsActiveRow,
  emptyText = "No archived sessions.",
  noun = "session",
  onDeleteAll,
  children,
}: CollapsibleArchivedSectionProps) {
  const [userChoice, setUserChoice] = useState<boolean | null>(null);
  const [confirmDeleteAll, setConfirmDeleteAll] = useState(false);
  const open = userChoice ?? holdsActiveRow;
  const pluralNoun = count === 1 ? noun : `${noun}s`;

  return (
    <div className="py-1">
      <RowButton
        onClick={() => setUserChoice(!open)}
        className="group flex h-8 cursor-pointer items-center gap-2 rounded-lg px-2 hover:bg-surface-hover"
      >
        <ArchiveIcon className="size-4 shrink-0 text-foreground-subtlest" />
        <span className="flex-1 truncate text-ui-base text-foreground-subtlest group-hover:text-foreground-subtle">
          Archived
        </span>
        {onDeleteAll && count > 0 && (
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            title={`Delete all archived ${noun}s`}
            aria-label={`Delete all archived ${noun}s`}
            onClick={(e) => {
              e.stopPropagation();
              setConfirmDeleteAll(true);
            }}
            className={cn(ROW_HOVER_ACTION, SESSION_ROW_ACTION_ROW)}
          >
            <Trash2Icon className="size-4" />
          </Button>
        )}
        <span className="flex shrink-0 items-center gap-1">
          <span className="text-ui-sm tabular-nums text-foreground-subtlest">
            {count}
          </span>
          {open ? (
            <ChevronDownIcon className="size-4 shrink-0 text-foreground-subtlest" />
          ) : (
            <ChevronRightIcon className="size-4 shrink-0 text-foreground-subtlest" />
          )}
        </span>
      </RowButton>
      {open && (
        <div className="mt-1 flex flex-col gap-0.5">
          {count === 0 ? (
            <p className="px-1 py-1 text-ui-sm text-foreground-subtlest">
              {emptyText}
            </p>
          ) : (
            children
          )}
        </div>
      )}
      {confirmDeleteAll && onDeleteAll && (
        <Dialog
          open
          onOpenChange={(isOpen) => {
            if (!isOpen) setConfirmDeleteAll(false);
          }}
        >
          <DialogContent showCloseButton={false} className="sm:max-w-md">
            <DialogHeader>
              <DialogTitle>
                Delete {count} archived {pluralNoun}?
              </DialogTitle>
            </DialogHeader>
            <DialogDescription>
              This permanently removes{" "}
              {count === 1
                ? `this ${noun}'s transcript`
                : `all ${count} archived ${noun}s' transcripts`}{" "}
              from Fulcrum' storage. This can't be undone.
            </DialogDescription>
            <DialogFooter>
              <Button
                variant="ghost"
                onClick={() => setConfirmDeleteAll(false)}
              >
                Cancel
              </Button>
              <Button
                variant="destructive"
                onClick={() => {
                  setConfirmDeleteAll(false);
                  void onDeleteAll();
                }}
              >
                Delete all
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      )}
    </div>
  );
}
