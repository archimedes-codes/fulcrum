import { memo, useMemo, type ReactNode } from "react";
import MessageBubble from "./MessageBubble";
import ChangesGroupCard from "./ChangesGroupCard";
import WorkingGroupCard from "./WorkingGroupCard";
import AskQuestionCard, { isAskRowRenderable } from "./AskQuestionCard";
import { cn } from "./lib/utils";
import type { RenderUnit } from "../lib/toolGroups";
import type { UserMessage } from "../lib/transcriptRewind";
import { unitKeys } from "../lib/transcript/unitKeys";
import { useInteractive, type InteractiveRequestData } from "../store/interactive";

/**
 * The universal transcript vertical rhythm (12px between every row — the
 * compact subagent transcript rhythm, shared by every transcript surface:
 * main chat, Chat mode, Subagent view, Mail Assistant, and Task Assistant).
 *
 * Defined in one place in both flex-gap (`gap-3`) and per-row top-padding
 * (`pt-3`) forms because `Virtuoso` wraps each item in its own container where
 * a parent flex `gap` cannot act between siblings, while non-virtualized
 * transcript lists lay out rows directly inside a flex column.
 */
export const TRANSCRIPT_ROW_GAP_CLASS = "gap-3";
export const TRANSCRIPT_ROW_TOP_CLASS = "pt-3";

/**
 * Every transcript row wraps its content in a `flex flex-col` box:
 * - Keeps collapsible rows (`Thought`, tool rows, `Changes`) at their exact
 *   height (a block wrapper re-adds the line box's descender space).
 * - Keeps `AgentText`'s fragment (`agent-band` + `copy-response` button) as one
 *   row so container `gap-3` never pries the copy button away from its band.
 * - Constrains horizontal width (`min-w-0 max-w-full`) so long tokens never
 *   blow out the transcript column.
 */
export const TRANSCRIPT_ROW_WRAPPER_CLASS = "flex min-w-0 max-w-full flex-col";

export interface TranscriptUnitRowProps {
  unit: RenderUnit;
  isLast: boolean;
  inTurn: boolean;
  sessionId?: string;
  /**
   * Optional anchored `ask` requests for this session. Passed by `MessageList`;
   * omitted by surfaces that must never render inline gates (such as
   * `SubagentTranscript`).
   */
  askRequests?: InteractiveRequestData[];
  onResendUserMessage?: (message: UserMessage) => void;
  onEditUserMessage?: (message: UserMessage) => void;
  userActionsDisabled?: boolean;
  /** Extra classes for the `message-row` wrapper (e.g. `px-4 pt-3` in Virtuoso). */
  className?: string;
}

/**
 * Renders ONE `RenderUnit` (`changes-group` or single `Message`) inside the
 * standard `message-row` flex-column wrapper.
 *
 * Shared by BOTH `MessageList` (virtualized main chat & Chat mode) and
 * `TranscriptUnitList` (Subagent view, Mail Assistant, Task Assistant) so every
 * transcript surface dispatches and styles rows identically.
 */
export const TranscriptUnitRow = memo(function TranscriptUnitRow({
  unit,
  isLast,
  inTurn,
  sessionId,
  askRequests,
  onResendUserMessage,
  onEditUserMessage,
  userActionsDisabled,
  className,
}: TranscriptUnitRowProps) {
  const wrap = (child: ReactNode) => {
    if (child === null || child === undefined) return null;
    return (
      <div
        data-testid="message-row"
        className={cn(TRANSCRIPT_ROW_WRAPPER_CLASS, className)}
      >
        {child}
      </div>
    );
  };

  if (unit.kind === "changes-group") {
    return wrap(<ChangesGroupCard messages={unit.messages} />);
  }
  if (unit.kind === "tool-group") {
    return wrap(
      <WorkingGroupCard
        messages={unit.messages}
        isStreaming={inTurn && isLast}
      />,
    );
  }

  const message = unit.message;
  if (message.kind === "tool-call" && askRequests && sessionId) {
    const anchored = askRequests.find(
      (r) => r.source === "main" && r.toolCallId === message.id,
    );
    if (anchored) {
      // Issue #86: evaluate the card's own renderability predicate BEFORE
      // emitting the padded `message-row` wrapper, because `AskQuestionCard`'s
      // own `return null` runs during child render where `wrap` cannot see it.
      // Read on demand (not subscribed) so this component stays props-only:
      // `askRequests` comes from the same store slice upstream, so store
      // changes already re-render here.
      const request = (
        useInteractive.getState().requests[sessionId] ?? []
      ).find((r) => r.requestId === anchored.requestId);
      if (!isAskRowRenderable(request)) return null;
      return wrap(
        <AskQuestionCard
          sessionId={sessionId}
          requestId={anchored.requestId}
        />,
      );
    }
  }

  const isStreaming =
    inTurn &&
    isLast &&
    (message.kind === "agent-thought" ||
      (message.kind === "tool-call" && message.title === "codemode"));

  return wrap(
    <MessageBubble
      message={message}
      isStreaming={isStreaming}
      sessionId={sessionId}
      onResendUserMessage={onResendUserMessage}
      onEditUserMessage={onEditUserMessage}
      userActionsDisabled={userActionsDisabled}
    />,
  );
});

export interface TranscriptUnitListProps {
  /** Grouped render units (`groupConsecutiveFileWrites(messages)`). */
  units: RenderUnit[];
  inTurn: boolean;
  sessionId?: string;
  askRequests?: InteractiveRequestData[];
  onResendUserMessage?: (message: UserMessage) => void;
  onEditUserMessage?: (message: UserMessage) => void;
  userActionsDisabled?: boolean;
  className?: string;
  rowClassName?: string;
}

/**
 * Non-virtualized transcript list built on `TranscriptUnitRow` with the shared
 * `TRANSCRIPT_ROW_GAP_CLASS` (`gap-3`) vertical rhythm.
 *
 * Used by `SubagentTranscript`, `MailSessionSidecar`, and
 * `TaskAssistantSidecar`; virtualized surfaces (`MessageList`) render
 * `TranscriptUnitRow` directly inside `Virtuoso` with `TRANSCRIPT_ROW_TOP_CLASS`.
 */
export const TranscriptUnitList = memo(function TranscriptUnitList({
  units,
  inTurn,
  sessionId,
  askRequests,
  onResendUserMessage,
  onEditUserMessage,
  userActionsDisabled,
  className,
  rowClassName,
}: TranscriptUnitListProps) {
  const keys = useMemo(() => unitKeys(units), [units]);

  return (
    <div
      data-testid="transcript-unit-list"
      className={cn(
        "flex min-w-0 max-w-full flex-col",
        TRANSCRIPT_ROW_GAP_CLASS,
        className,
      )}
    >
      {units.map((unit, i) => (
        <TranscriptUnitRow
          key={keys[i]}
          unit={unit}
          isLast={i === units.length - 1}
          inTurn={inTurn}
          sessionId={sessionId}
          askRequests={askRequests}
          onResendUserMessage={onResendUserMessage}
          onEditUserMessage={onEditUserMessage}
          userActionsDisabled={userActionsDisabled}
          className={rowClassName}
        />
      ))}
    </div>
  );
});
