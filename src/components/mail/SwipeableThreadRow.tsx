import type { ReactNode } from "react";
import {
  Archive,
  Clock,
  Inbox,
  Mail,
  MailOpen,
  ShieldAlert,
  ShieldCheck,
  Star,
  Trash2,
} from "lucide-react";
import { motion } from "motion/react";
import type { MailboxActionContext } from "../../lib/mailActions";
import type { MailMutation, MailSwipeAction } from "../../lib/tauri";
import { cn } from "../lib/utils";
import { useThreadSwipe } from "./useThreadSwipe";

export interface ResolvedSwipeAction {
  id: MailSwipeAction;
  label: string;
  tone: "brand" | "warning" | "destructive" | "primary";
  removesRow: boolean;
  mutation?: MailMutation;
  isSnooze?: boolean;
  icon: ReactNode;
}

export function resolveSwipeAction(
  action: MailSwipeAction,
  activeMailboxRole: string | null,
  unread: boolean,
  isFlagged: boolean,
  mailboxContext?: MailboxActionContext,
): ResolvedSwipeAction | null {
  const role = mailboxContext
    ? mailboxContext.role?.toLowerCase() ?? null
    : activeMailboxRole?.toLowerCase() ?? null;
  const ambiguous = mailboxContext?.ambiguous === true;
  switch (action) {
    case "none":
      return null;
    case "archive":
      if (ambiguous) return null;
      if (role === "archive" || role === "trash") {
        return {
          id: "archive",
          label: "Inbox",
          tone: "brand",
          removesRow: true,
          mutation: { kind: "restoreToInbox" },
          icon: <Inbox className="size-4 shrink-0" />,
        };
      }
      if (role === "junk" || role === "spam") {
        return {
          id: "archive",
          label: "Not junk",
          tone: "brand",
          removesRow: true,
          mutation: { kind: "junk", junk: false },
          icon: <ShieldCheck className="size-4 shrink-0" />,
        };
      }
      return {
        id: "archive",
        label: "Archive",
        tone: "brand",
        removesRow: true,
        mutation: { kind: "archive" },
        icon: <Archive className="size-4 shrink-0" />,
      };
    case "trash":
      // Fulcrum has no permanent Destroy; omit Trash when already in Trash.
      if (ambiguous || role === "trash") return null;
      return {
        id: "trash",
        label: "Trash",
        tone: "destructive",
        removesRow: true,
        mutation: { kind: "trash" },
        icon: <Trash2 className="size-4 shrink-0" />,
      };
    case "snooze":
      return {
        id: "snooze",
        label: "Snooze",
        tone: "warning",
        removesRow: false,
        isSnooze: true,
        icon: <Clock className="size-4 shrink-0" />,
      };
    case "markRead":
      return {
        id: "markRead",
        label: unread ? "Read" : "Unread",
        tone: "primary",
        removesRow: false,
        mutation: { kind: "markSeen", seen: unread },
        icon: unread ? (
          <MailOpen className="size-4 shrink-0" />
        ) : (
          <Mail className="size-4 shrink-0" />
        ),
      };
    case "star":
      return {
        id: "star",
        label: isFlagged ? "Unstar" : "Star",
        tone: "warning",
        removesRow: false,
        mutation: { kind: "setFlagged", flagged: !isFlagged },
        icon: (
          <Star
            className={cn("size-4 shrink-0", isFlagged && "fill-current")}
          />
        ),
      };
    case "junk": {
      if (ambiguous) return null;
      const inJunk = role === "junk" || role === "spam";
      return {
        id: "junk",
        label: inJunk ? "Not junk" : "Junk",
        tone: "warning",
        removesRow: true,
        mutation: { kind: "junk", junk: !inJunk },
        icon: inJunk ? (
          <ShieldCheck className="size-4 shrink-0" />
        ) : (
          <ShieldAlert className="size-4 shrink-0" />
        ),
      };
    }
  }
}

function toneClasses(tone: ResolvedSwipeAction["tone"]): string {
  switch (tone) {
    case "brand":
      return "bg-brand text-white";
    case "destructive":
      return "bg-destructive text-destructive-foreground";
    case "warning":
      return "bg-warning text-black";
    case "primary":
      return "bg-primary text-primary-foreground";
  }
}

export interface SwipeableThreadRowProps {
  threadId: string;
  enabled: boolean;
  mouseEnabled: boolean;
  swipeRight: MailSwipeAction;
  swipeLeft: MailSwipeAction;
  swipeLeftFull: MailSwipeAction;
  activeMailboxRole: string | null;
  mailboxContext?: MailboxActionContext;
  unread: boolean;
  isFlagged: boolean;
  onExecuteAction: (action: ResolvedSwipeAction) => void;
  children: ReactNode;
}

export default function SwipeableThreadRow({
  threadId,
  enabled,
  mouseEnabled,
  swipeRight,
  swipeLeft,
  swipeLeftFull,
  activeMailboxRole,
  mailboxContext,
  unread,
  isFlagged,
  onExecuteAction,
  children,
}: SwipeableThreadRowProps) {
  const rightAction = resolveSwipeAction(
    swipeRight,
    activeMailboxRole,
    unread,
    isFlagged,
    mailboxContext,
  );
  const leftPrimary = resolveSwipeAction(
    swipeLeft,
    activeMailboxRole,
    unread,
    isFlagged,
    mailboxContext,
  );
  const leftFull = resolveSwipeAction(
    swipeLeftFull,
    activeMailboxRole,
    unread,
    isFlagged,
    mailboxContext,
  );

  // Deduplicate when swipeLeft === swipeLeftFull.
  const leftActions: ResolvedSwipeAction[] = [];
  if (leftPrimary) leftActions.push(leftPrimary);
  if (leftFull && (!leftPrimary || leftFull.id !== leftPrimary.id)) {
    leftActions.push(leftFull);
  }

  // An ambiguous folder context cannot safely choose the configured full-swipe
  // action. Do not substitute the primary action: a full swipe must perform the
  // action the user configured, not a different one. Normal contexts keep the
  // existing fallback (including Trash), while ambiguous contexts use only the
  // explicitly resolved full action.
  const effectiveLeftFull = mailboxContext?.ambiguous
    ? leftFull
    : (leftFull ?? leftPrimary);

  const {
    containerRef,
    x,
    activeSide,
    openSide,
    fullSwipeSide,
    isAnimating,
    collapsing,
    close,
    consumeSuppressedClick,
    pointerHandlers,
  } = useThreadSwipe({
    enabled,
    mouseEnabled,
    rightSwipePillCount: rightAction ? 1 : 0,
    leftSwipePillCount: leftActions.length,
    canFullSwipeRight: Boolean(rightAction),
    canFullSwipeLeft: Boolean(effectiveLeftFull),
    isRowRemovingRight: Boolean(rightAction?.removesRow),
    isRowRemovingLeft: Boolean(effectiveLeftFull?.removesRow),
    onFullSwipeRight: rightAction
      ? () => onExecuteAction(rightAction)
      : undefined,
    onFullSwipeLeft: effectiveLeftFull
      ? () => onExecuteAction(effectiveLeftFull)
      : undefined,
  });

  if (!enabled || (!rightAction && leftActions.length === 0)) {
    return <>{children}</>;
  }

  const rightRevealed =
    activeSide === "right" || openSide === "right" || fullSwipeSide === "right";
  const leftRevealed =
    activeSide === "left" || openSide === "left" || fullSwipeSide === "left";

  return (
    <div
      ref={containerRef}
      data-testid={`mail-swipe-row-${threadId}`}
      style={mouseEnabled ? { touchAction: "pan-y" } : undefined}
      {...pointerHandlers}
      className={cn(
        "relative shrink-0 overflow-hidden rounded-[16px] transition-[max-height,opacity] duration-200",
        collapsing ? "max-h-0 opacity-0" : "max-h-48 opacity-100",
      )}
    >
      {/* Left-side reveal (shown when swiping right) */}
      {rightAction ? (
        <div
          aria-hidden={!rightRevealed}
          className={cn(
            "absolute inset-y-0 left-0 flex items-center pl-1.5 transition-[width] duration-280",
            !rightRevealed && "invisible pointer-events-none",
            fullSwipeSide === "right" ? "inset-x-0 px-1.5" : "w-[84px]",
          )}
        >
          <button
            type="button"
            tabIndex={rightRevealed ? 0 : -1}
            data-testid={`mail-swipe-right-action-${threadId}`}
            aria-label={rightAction.label}
            onClick={(e) => {
              e.stopPropagation();
              close();
              onExecuteAction(rightAction);
            }}
            className={cn(
              "flex h-[calc(100%-8px)] w-full cursor-pointer items-center justify-center gap-1.5 rounded-[14px] px-2 text-ui-xs font-semibold transition-all duration-280",
              fullSwipeSide === "right" ? "flex-row" : "flex-col",
              toneClasses(rightAction.tone),
            )}
          >
            {rightAction.icon}
            <span className="truncate">{rightAction.label}</span>
          </button>
        </div>
      ) : null}

      {/* Right-side reveal (shown when swiping left) */}
      {leftActions.length > 0 ? (
        <div
          aria-hidden={!leftRevealed}
          className={cn(
            "absolute inset-y-0 right-0 flex items-center justify-end gap-1.5 pr-1.5 transition-[width] duration-280",
            !leftRevealed && "invisible pointer-events-none",
            fullSwipeSide === "left"
              ? "inset-x-0 px-1.5"
              : leftActions.length >= 2
                ? "w-[162px]"
                : "w-[84px]",
          )}
        >
          {leftActions.map((act, idx) => {
            const isOuterFullTarget =
              fullSwipeSide === "left" &&
              effectiveLeftFull &&
              act.id === effectiveLeftFull.id;
            const hiddenDuringFull =
              fullSwipeSide === "left" && !isOuterFullTarget;
            if (hiddenDuringFull) return null;
            return (
              <button
                key={act.id}
                type="button"
                tabIndex={leftRevealed ? 0 : -1}
                data-testid={`mail-swipe-left-action-${idx}-${threadId}`}
                aria-label={act.label}
                onClick={(e) => {
                  e.stopPropagation();
                  close();
                  onExecuteAction(act);
                }}
                className={cn(
                  "flex h-[calc(100%-8px)] cursor-pointer items-center justify-center gap-1.5 rounded-[14px] px-2 text-ui-xs font-semibold transition-all duration-280",
                  isOuterFullTarget
                    ? "w-full flex-row"
                    : "flex-1 flex-col",
                  toneClasses(act.tone),
                )}
              >
                {act.icon}
                <span className="truncate">{act.label}</span>
              </button>
            );
          })}
        </div>
      ) : null}

      {/* Foreground row */}
      <motion.div
        onClickCapture={(e) => {
          if (consumeSuppressedClick()) {
            e.preventDefault();
            e.stopPropagation();
          }
        }}
        style={{
          x,
          willChange: isAnimating ? "transform" : "auto",
        }}
        className="relative z-10 bg-menu"
      >
        {children}
      </motion.div>
    </div>
  );
}
