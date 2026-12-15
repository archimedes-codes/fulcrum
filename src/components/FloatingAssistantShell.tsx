import { Bot } from "lucide-react";
import { cn } from "./lib/utils";
import { Button } from "./ui/button";

/** Shared container classes for the expanded floating assistant window
 *  (Task Assistant and Mail Assistant): ~50% viewport width and ~78% viewport
 *  height, anchored to the bottom-right corner.
 *
 *  `bg-popover`, NOT `bg-chat` — and the difference is 30% of the pixels behind
 *  it. `--color-chat` is a `color-mix(… 60%/70%, transparent)` in the default
 *  light and dark themes, which is right for a pane that sits ON the window's
 *  background and wrong for a FLOAT: over a rendered email this let the message
 *  text show through the assistant's own body, so the mail was readable under
 *  the transcript. `--color-popover` is the opaque surface every other floating
 *  thing already uses (`UndoSendToast`, `EmailLinkSafetyBar`), and it is a
 *  different value from the frame in both modes (#ffffff vs #f0f0f0 light,
 *  #262626 vs #0a0a0a dark), so it still reads as a raised plane rather than
 *  vanishing into the chrome. */
export const FLOATING_ASSISTANT_WINDOW_CLASS =
  "fixed bottom-4 right-4 z-30 flex h-[clamp(560px,78vh,calc(100vh-5rem))] w-[clamp(520px,50vw,calc(100vw-2rem))] flex-col overflow-hidden rounded-2xl border border-border bg-popover shadow-2xl";

export interface FloatingAssistantFabProps {
  testId: string;
  label: string;
  title: string;
  disabled?: boolean;
  working?: boolean;
  onClick: () => void;
}

/** Floating bottom-right launcher shown while an assistant is minimized. */
export function FloatingAssistantFab({
  testId,
  label,
  title,
  disabled = false,
  working = false,
  onClick,
}: FloatingAssistantFabProps) {
  return (
    <Button
      type="button"
      variant="default"
      size="icon"
      data-testid={testId}
      aria-label={label}
      title={title}
      disabled={disabled}
      onClick={onClick}
      className={cn(
        "fixed bottom-4 right-4 z-30 size-12 rounded-full border-0 bg-primary text-primary-foreground shadow-lg transition-transform hover:scale-105 active:scale-95",
      )}
    >
      <Bot className="size-5" />
      {working ? (
        <span
          aria-hidden="true"
          data-testid={`${testId}-working`}
          className="absolute right-1.5 top-1.5 size-2.5 rounded-full bg-emerald-400 ring-2 ring-primary animate-pulse"
        />
      ) : null}
    </Button>
  );
}
