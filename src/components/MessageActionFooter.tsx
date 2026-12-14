import { CheckIcon, CopyIcon } from "lucide-react";
import { useCopyButton } from "../hooks/useCopyButton";
import { useRelativeTimeTick } from "../hooks/useRelativeTimeTick";
import {
  absoluteTimeFromInstant,
  relativeTimeFromInstant,
} from "../lib/sessionTime";
import { COPY_GLYPH_WALL } from "./AgentMarkdown";
import { cn } from "./lib/utils";
import { Button } from "./ui/button";

export interface MessageActionFooterProps {
  /** Raw markdown text copied to the clipboard when Copy is clicked. */
  text: string;
  /** Unix ms timestamp when the message was sent (omitted if unavailable). */
  at?: number;
  className?: string;
}

/**
 * Bottom-left action bar shared by agent replies (`MessageBubble` → `AgentText`)
 * and subagent final results (`SubagentDelegatingCard`):
 * 1. Copy button (copies the raw markdown source; confirms for 1.5s).
 * 2. Relative time since the message was sent (`relativeTimeFromInstant`),
 *    with a hover `title` showing the exact date & time (`absoluteTimeFromInstant`).
 */
export function MessageActionFooter({
  text,
  at,
  className,
}: MessageActionFooterProps) {
  const { copied, copy: handleCopy } = useCopyButton(text);
  const hasTimestamp = typeof at === "number" && Number.isFinite(at) && at > 0;

  return (
    <div
      data-testid="message-actions"
      className={cn("flex items-center gap-2 self-start", className)}
    >
      <Button
        type="button"
        variant="ghost"
        size="default"
        onClick={handleCopy}
        aria-label={copied ? "Copied" : "Copy response"}
        title={copied ? "Copied" : "Copy response"}
        data-testid="copy-response"
        className={cn(
          COPY_GLYPH_WALL,
          "shrink-0 text-foreground-subtle hover:text-foreground",
        )}
      >
        {copied ? (
          <CheckIcon className="size-3" />
        ) : (
          <CopyIcon className="size-3" />
        )}
      </Button>
      {hasTimestamp && <RelativeTimestamp at={at} />}
    </div>
  );
}

/**
 * The timestamp label. Its OWN component, so the shared clock is subscribed only
 * when there is a timestamp to age: a footer with no `at` mounts nothing here and
 * holds no subscription. A hook cannot be called conditionally in the footer, so
 * the split is what keeps "no timestamp, no clock" true.
 */
function RelativeTimestamp({ at }: { at: number }) {
  // Re-render once a minute so the label advances. The value is a change-detector;
  // `relativeTimeFromInstant` reads the wall clock itself.
  useRelativeTimeTick();
  return (
    <time
      dateTime={new Date(at).toISOString()}
      title={absoluteTimeFromInstant(at)}
      data-testid="message-timestamp"
      className="text-ui-xs leading-none text-foreground-subtlest"
    >
      {relativeTimeFromInstant(at)}
    </time>
  );
}

