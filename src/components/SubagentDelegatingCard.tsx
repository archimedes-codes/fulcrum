import { Fragment, useEffect, useState } from "react";
import { ChevronRightIcon } from "lucide-react";
import { useSubagents, type SubagentEntry } from "../store/subagents";
import { useModelCatalog } from "../store/modelCatalog";
import { useSubagentSelection } from "../store/subagentSelection";
import { useInteractive } from "../store/interactive";
import { useSessions, type ToolCallUiStatus } from "../store/sessions";
import {
  cleanModelName,
  extractThinkingFromModel,
  formatDuration,
  formatThinkingIndicator,
  formatTokens,
  getModelContextWindow,
} from "../lib/toolOutput";
import {
  currentToolTitle,
  estimateTokensFromMessages,
  extractFinalOutputText,
  extractTargetInfo,
  getActivityDisplay,
  unmatchedAgentTooltip,
} from "../lib/subagentActivity";

type SubagentTargetInfo = ReturnType<typeof extractTargetInfo>;
type SubagentProgress = SubagentTargetInfo["progressList"][number];
type SubagentResult = SubagentTargetInfo["resultsList"][number];
import { StatusIcon } from "./SubagentStatusIcon";
import { AgentMarkdown } from "./AgentMarkdown";
import { MessageActionFooter } from "./MessageActionFooter";
import { MutedCaption } from "./MutedCaption";
import { moneyOf } from "./SessionCostLine";
import { cn } from "./lib/utils";
import { Button } from "./ui/button";
import { ToolCallCardHeader } from "./ToolCallCardHeader";

/**
 * C7: the subagent DIRECTORY row (the one clickable row inside the card's
 * expanded list) is a `<Button variant="ghost" size="default">`.
 */
const DIRECTORY_ROW_WALL =
  "border-0 h-auto justify-start whitespace-normal select-auto transition-none text-[length:inherit]";

/** Segment 1 of the collapsed header's aggregate. The slot is `min-w-0 truncate`,
 *  which cuts the TAIL, so an unbounded agent name would push the informative
 *  segments behind it out of view — the tool name FIRST, then the board and the
 *  clock, and the clock (a `5m34s`, ≤ 7 chars) effectively last of the four —
 *  re-introducing the boilerplate-occupies-the-slot defect this aggregate
 *  exists to fix. Measured: 5 distinct agent names, longest 10 chars
 *  (docs/research/subagent-delegating-header-summary-text.md); 24 is headroom,
 *  not a live constraint. */
const AGENT_NAME_BUDGET = 24;

interface SubagentRowDescriptor {
  key: string;
  sessionId: string | undefined;
  agentName: string;
  task: string;
  status: "running" | "completed" | "failed";
  rawModel: string | undefined;
  model: string | undefined;
  thinkingLevel: string | undefined;
  error: string | undefined;
  reason: SubagentEntry["reason"];
  nameResolution: SubagentEntry["nameResolution"];
  progress: SubagentProgress | undefined;
  result: SubagentResult | undefined;
  storeEntry: SubagentEntry | undefined;
  finalMessage: string | undefined;
}

/** One-line plain preview shown beside the collapsed "Response" toggle. */
function firstLinePreview(markdown: string): string {
  for (const raw of markdown.split("\n")) {
    const cleaned = raw.replace(/^\s*#+\s*/, "").replace(/\s+/g, " ").trim();
    if (cleaned) return cleaned;
  }
  return "";
}

/** The child's elapsed span in ms, for the collapsed header's clock segment AND
 *  the expanded row's metadata chip — ONE derivation, so the two cannot drift.
 *  The same five inputs both sites read: `status`, `storeEntry`, `progress`,
 *  `result` on the descriptor, and `now` from the card's clock. */
function childDurationMs(row: SubagentRowDescriptor, now: number): number | undefined {
  const { storeEntry, progress, result } = row;
  return row.status === "running"
    ? storeEntry?.startedAt
      ? now - storeEntry.startedAt
      : progress?.durationMs
    : (result?.progressSummary?.durationMs ??
      storeEntry?.metrics?.durationMs ??
      (storeEntry?.endedAt && storeEntry?.startedAt
        ? storeEntry.endedAt - storeEntry.startedAt
        : undefined));
}

/**
 * One clickable subagent row inside the expanded `SubagentDelegatingCard`.
 *
 * Subscribes ONLY to its own child `sessionId`'s messages and cost (never to
 * the whole `useSessions((s) => s.messages)` map), so parent-session token
 * streaming does not re-render subagent rows — the same per-key discipline the
 * collapsed header's two reads follow (see `SubagentDelegatingCard`'s
 * `headerSummary`).
 *
 * This row only MOUNTS while the card is open, so the subscription it carries is
 * an EXPANDED-card cost. The collapsed card subscribes to MORE than nothing:
 * the card level reads `useSubagents.entries` and `useModelCatalog.models`
 * (and ticks a clock while any child runs), and the header's aggregate adds two
 * per-key reads of its own — `useInteractive.todos[sessionId]` and
 * `useSessions.messages[sessionId]` — gated on the child being RUNNING AND
 * having a non-empty board. That is the whole truth about "collapsed is free":
 * it is two narrow, gated reads, not zero.
 */
function SubagentRow({
  row,
  now,
  toolCallAt,
  onSelect,
}: {
  row: SubagentRowDescriptor;
  now: number;
  toolCallAt?: number;
  onSelect: (sessionId: string) => void;
}) {
  const [responseOpen, setResponseOpen] = useState(false);
  const catalog = useModelCatalog((s) => s.models);
  const sessionMessages = useSessions((s) =>
    row.sessionId ? s.messages[row.sessionId] : undefined,
  );
  const interactiveCost = useInteractive((s) =>
    row.sessionId
      ? (s.cost[row.sessionId] as
          | {
              inputTokens?: number;
              outputTokens?: number;
              tokens?: number;
              cost?: number | null;
              percent?: number;
              contextPercent?: number;
            }
          | undefined)
      : undefined,
  );

  const { progress, result, storeEntry } = row;

  const explicitTokens =
    progress?.tokens ??
    (interactiveCost &&
    (interactiveCost.inputTokens !== undefined ||
      interactiveCost.outputTokens !== undefined ||
      interactiveCost.tokens !== undefined)
      ? (interactiveCost.tokens ??
        (interactiveCost.inputTokens ?? 0) +
          (interactiveCost.outputTokens ?? 0))
      : undefined) ??
    (result?.usage
      ? (result.usage.input ?? 0) + (result.usage.output ?? 0)
      : undefined) ??
    result?.progressSummary?.tokens ??
    (storeEntry?.metrics &&
    (storeEntry.metrics.inputTokens > 0 || storeEntry.metrics.outputTokens > 0)
      ? storeEntry.metrics.inputTokens + storeEntry.metrics.outputTokens
      : undefined);

  const estimatedTokens =
    sessionMessages && sessionMessages.length > 0
      ? estimateTokensFromMessages(sessionMessages)
      : undefined;

  const tokens =
    (explicitTokens && explicitTokens > 0 ? explicitTokens : undefined) ??
    estimatedTokens;

  const modelContextWindow = getModelContextWindow(row.rawModel, catalog);
  const calculatedPct =
    tokens && modelContextWindow > 0
      ? (tokens / modelContextWindow) * 100
      : undefined;

  const contextPercent =
    progress?.percent ??
    progress?.contextPercent ??
    interactiveCost?.percent ??
    interactiveCost?.contextPercent ??
    calculatedPct;

  // Live `null` is a REPORT, not a gap (issue #107).
  const liveCost =
    interactiveCost !== undefined ? (interactiveCost.cost ?? null) : undefined;
  const cost =
    progress?.cost ??
    liveCost ??
    (liveCost === undefined
      ? (result?.usage?.cost ?? storeEntry?.metrics?.cost)
      : undefined);

  const sessionToolCount = sessionMessages
    ? sessionMessages.filter((m) => m.kind === "tool-call").length
    : undefined;
  const toolCount =
    (sessionToolCount && sessionToolCount > 0 ? sessionToolCount : undefined) ??
    progress?.toolCount ??
    result?.progressSummary?.toolCount;

  // ONE derivation with the collapsed header's clock segment — see
  // `childDurationMs`. Two copies of this branch structure were a drift risk: an
  // edit to one and not the other would make the collapsed clock and the expanded
  // chip disagree about the same frame. Pinned in
  // `SubagentDelegatingCard.headerSummary.test.tsx`.
  const durationMs = childDurationMs(row, now);

  const activity = getActivityDisplay(
    {
      status: row.status,
      error: row.error,
      reason: row.reason,
      progress,
      result,
      finalMessage: row.finalMessage,
    },
    sessionMessages,
    now,
  );

  const metadataParts: Array<{ text: string; className: string }> = [];
  if (row.model) {
    metadataParts.push({
      text: row.model,
      className: "text-foreground-subtle",
    });
  }
  if (row.thinkingLevel) {
    const formatted = formatThinkingIndicator(row.thinkingLevel);
    metadataParts.push({
      text: formatted ?? row.thinkingLevel,
      className: "text-foreground-subtle",
    });
  }
  if (tokens !== undefined && tokens > 0) {
    const pctStr =
      contextPercent !== undefined && !Number.isNaN(contextPercent)
        ? ` (${contextPercent >= 1 ? `${Math.round(contextPercent)}%` : `${contextPercent.toFixed(1)}%`})`
        : "";
    metadataParts.push({
      text: `${formatTokens(tokens)} tok${pctStr}`,
      className: "text-foreground-subtle",
    });
  } else if (contextPercent !== undefined && !Number.isNaN(contextPercent)) {
    metadataParts.push({
      text: `${Math.round(contextPercent)}%`,
      className: "text-foreground-subtle",
    });
  }
  if (toolCount !== undefined && toolCount > 0) {
    metadataParts.push({
      text: `${toolCount} tool${toolCount !== 1 ? "s" : ""}`,
      className: "",
    });
  }
  if (durationMs !== undefined && durationMs > 0) {
    metadataParts.push({
      text: formatDuration(durationMs),
      className: "",
    });
  }
  if (cost !== undefined && cost !== null) {
    const formattedCost = moneyOf(cost);
    if (formattedCost) {
      metadataParts.push({
        text: formattedCost,
        className: "text-foreground-subtle",
      });
    }
  }

  const lastChildAgentTextAt = (() => {
    if (!sessionMessages) return undefined;
    for (let i = sessionMessages.length - 1; i >= 0; i--) {
      const m = sessionMessages[i];
      if (m.kind === "agent-text" && m.text.trim() !== "") {
        return m.at;
      }
    }
    return undefined;
  })();
  const finalMessageAt =
    lastChildAgentTextAt ??
    storeEntry?.endedAt ??
    toolCallAt ??
    storeEntry?.startedAt;

  const responsePreview = activity?.isFinalMessage
    ? firstLinePreview(activity.text)
    : "";

  return (
    <div className="flex w-full flex-col">
      <div
        data-testid="subagent-card-bubble"
        className="rounded-xl bg-composer p-1.5"
      >
        <Button
          type="button"
          variant="ghost"
          size="default"
          onClick={() => row.sessionId && onSelect(row.sessionId)}
          aria-label={`Open ${row.agentName} transcript`}
          className={cn(
            DIRECTORY_ROW_WALL,
            "flex w-full items-start gap-2.5 rounded-lg px-2.5 py-2 text-left hover:bg-surface-hover focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring",
          )}
        >
          <span className="mt-0.5 shrink-0">
            <StatusIcon status={row.status} />
          </span>
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            {/* Line 1: Agent name + task preview */}
            <div className="flex min-w-0 items-center">
              <span className="shrink-0 font-medium text-ui-base text-foreground">
                {row.agentName}
              </span>
              {row.task && (
                <>
                  <span className="mr-1.5 text-ui-base text-foreground-subtle">:</span>
                  <span className="min-w-0 truncate text-ui-base text-foreground-subtle">
                    {row.task}
                  </span>
                </>
              )}
              {row.nameResolution === "unmatched" && (
                <MutedCaption
                  className="ml-1.5 shrink-0 text-warning"
                  title={unmatchedAgentTooltip(row.agentName)}
                >
                  no matching Agent
                </MutedCaption>
              )}
            </div>

            {/* Line 2: Model · Thinking · Context/Tokens · Stats */}
            {metadataParts.length > 0 && (
              <MutedCaption
                as="div"
                className="flex min-w-0 items-center gap-1.5 truncate font-mono"
              >
                {metadataParts.map((part, i) => (
                  <span key={i} className="flex shrink-0 items-center gap-1.5">
                    {i > 0 && <span className="opacity-50">·</span>}
                    <span className={part.className}>{part.text}</span>
                  </span>
                ))}
              </MutedCaption>
            )}

            {/* Line 3: Live / failed / empty-done one-line activity */}
            {activity && !activity.isFinalMessage && (
              <p className={cn("truncate font-mono text-ui-xs", activity.colorClass)}>
                {activity.glyph && <span className="mr-1">{activity.glyph}</span>}
                <span>{activity.text}</span>
                {activity.duration && (
                  <span className="opacity-75">{activity.duration}</span>
                )}
              </p>
            )}
          </div>
        </Button>
        {/* Subagent final markdown response — minimized by default behind a
            compact toggle row, expanding cleanly inside the bubble on click. */}
        {activity?.isFinalMessage && (
          <div className="border-t border-border/40 px-2.5 py-1.5">
            <button
              type="button"
              aria-expanded={responseOpen}
              data-testid="subagent-response-toggle"
              onClick={() => setResponseOpen((prev) => !prev)}
              className="flex w-full min-w-0 items-center gap-1.5 text-left text-ui-xs text-foreground-subtle transition-colors hover:text-foreground"
            >
              <ChevronRightIcon
                aria-hidden
                className={cn(
                  "size-3.5 shrink-0 transition-transform duration-150",
                  responseOpen && "rotate-90",
                )}
              />
              <span className="shrink-0 font-medium">Response</span>
              {!responseOpen && responsePreview && (
                <span className="min-w-0 truncate text-foreground-subtlest">
                  {responsePreview}
                </span>
              )}
            </button>
            {responseOpen && (
              <div
                data-testid="subagent-final-message"
                className="mt-2 px-0.5 pb-1 text-ui-base text-foreground"
              >
                <AgentMarkdown text={activity.text} />
              </div>
            )}
          </div>
        )}
      </div>
      {/* OUTSIDE and BELOW the bg-composer bubble, aligned with the inner text
          padding (`pl-3`) — matching `AgentText`'s bottom-left action bar. */}
      {activity?.isFinalMessage && (
        <MessageActionFooter
          text={activity.text}
          at={finalMessageAt}
          className="mt-1.5 pl-3"
        />
      )}
    </div>
  );
}

/**
 * The `subagent` tool's card (the "Delegating" card): the standard
 * `ToolCallCardHeader` + the subagents delegated by THIS tool call.
 *
 * - Expanded by default (while running, failed, and once completed so the
 *   subagent's final markdown reply is visible inline without an extra click),
 *   and collapsible on click at any time.
 */
export default function SubagentDelegatingCard({
  title,
  status,
  rawInput,
  rawOutput,
  sessionId,
  at,
}: {
  title: string;
  status: ToolCallUiStatus;
  rawInput?: unknown;
  rawOutput?: unknown;
  sessionId: string;
  at?: number;
}) {
  const entries = useSubagents((s) => s.entries);
  const select = useSubagentSelection((s) => s.select);
  const [open, setOpen] = useState(false);
  const [now, setNow] = useState(() => Date.now());

  const { targetTasks, targetSessionIds, inputItems, progressList, resultsList } =
    extractTargetInfo(rawInput, rawOutput);

  const allSessionEntries = Object.values(entries).filter(
    (e) => e.parentSessionId === sessionId,
  );

  const hasSpecificTargets = targetTasks.length > 0 || targetSessionIds.length > 0;

  const matchingStoreEntries = hasSpecificTargets
    ? allSessionEntries.filter(
        (e) =>
          targetSessionIds.includes(e.sessionId) ||
          targetTasks.includes(e.task),
      )
    : allSessionEntries;

  const taskKeys: string[] = [];
  if (inputItems.length > 0) {
    for (const item of inputItems) {
      if (item.task && !taskKeys.includes(item.task)) taskKeys.push(item.task);
    }
  }
  for (const p of progressList) {
    if (p.task && !taskKeys.includes(p.task)) taskKeys.push(p.task);
  }
  for (const r of resultsList) {
    if (r.task && !taskKeys.includes(r.task)) taskKeys.push(r.task);
  }
  for (const e of matchingStoreEntries) {
    if (e.task && !taskKeys.includes(e.task)) taskKeys.push(e.task);
  }

  const rawInputObj =
    typeof rawInput === "object" && rawInput !== null
      ? (rawInput as Record<string, unknown>)
      : undefined;

  const entryForTask = (taskKey: string): SubagentEntry | undefined =>
    matchingStoreEntries.find(
      (e) =>
        e.task === taskKey ||
        (e.sessionId &&
          resultsList.some(
            (r) => r.task === taskKey && r.childSessionId === e.sessionId,
          )),
    );

  const rowSources: Array<{ task: string; entry?: SubagentEntry }> = taskKeys.map(
    (task) => ({
      task,
      entry: entryForTask(task),
    }),
  );
  const claimedSessionIds = new Set(
    rowSources
      .map((source) => source.entry?.sessionId)
      .filter((id): id is string => Boolean(id)),
  );
  for (const e of matchingStoreEntries) {
    if (e.task) continue;
    if (e.sessionId && claimedSessionIds.has(e.sessionId)) continue;
    rowSources.push({ task: "", entry: e });
  }

  const singleRowFinalMessage =
    rowSources.length === 1 ? extractFinalOutputText(rawOutput) : undefined;

  const rows: SubagentRowDescriptor[] = rowSources.map((source, idx) => {
    const taskKey = source.task;
    const storeEntry = source.entry;
    const progress =
      taskKey === "" ? undefined : progressList.find((p) => p.task === taskKey);
    const result = resultsList.find(
      (r) =>
        (taskKey !== "" && r.task === taskKey) ||
        (storeEntry !== undefined && r.childSessionId === storeEntry.sessionId),
    );
    const rawInputItem =
      taskKey === "" ? undefined : inputItems.find((i) => i.task === taskKey);

    const resolvedSessionId = storeEntry?.sessionId ?? result?.childSessionId;
    const agentCandidate =
      (progress?.agent && progress.agent.trim()) ||
      (result?.agent && result.agent.trim()) ||
      (storeEntry?.agentName && storeEntry.agentName.trim()) ||
      (rawInputItem?.agent && rawInputItem.agent.trim()) ||
      (typeof rawInputObj?.agent === "string" && rawInputObj.agent.trim());
    const agentName = agentCandidate || "subagent";

    const subStatus: "running" | "completed" | "failed" =
      result?.exitCode !== undefined
        ? result.exitCode === 0
          ? "completed"
          : "failed"
        : (storeEntry?.status ??
          progress?.status ??
          (status === "completed" ? "completed" : "running"));

    const rawModel =
      progress?.model ??
      result?.model ??
      storeEntry?.model ??
      rawInputItem?.model ??
      (typeof rawInputObj?.model === "string" ? rawInputObj.model : undefined);

    const thinkingLevel =
      storeEntry?.thinkingLevel ??
      rawInputItem?.thinking ??
      (typeof rawInputObj?.thinking === "string"
        ? rawInputObj.thinking
        : undefined) ??
      extractThinkingFromModel(rawModel);

    return {
      key: resolvedSessionId ?? `${taskKey || "entry"}-${idx}`,
      sessionId: resolvedSessionId,
      agentName,
      task: taskKey,
      status: subStatus,
      rawModel,
      model: cleanModelName(rawModel),
      thinkingLevel,
      error: storeEntry?.error ?? result?.error ?? progress?.error,
      reason: storeEntry?.reason,
      nameResolution: storeEntry?.nameResolution,
      progress,
      result,
      storeEntry,
      finalMessage: singleRowFinalMessage,
    };
  });

  const hasRunning =
    status === "pending" || rows.some((r) => r.status === "running");

  useEffect(() => {
    if (!hasRunning) return;
    const interval = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(interval);
  }, [hasRunning]);

  // ── THE COLLAPSED HEADER'S AGGREGATE ───────────────────────────────────────
  // `agentName · 5m34s · Todo: 3/5 · bash`, built HERE (card level) and rendered
  // via `ToolCallCardHeader`'s `headerChips` prop. Each segment is preceded by
  // a `·` dot separator, uniform with `WorkingGroupCard`'s font size and spacing.

  // THE ONE CHILD THIS CARD'S HEADER SUMMARISES, or `undefined` for "no
  // aggregate". `rows.length === 1` is the normal case and the only one the
  // engine can produce (`tasks[]` is not in the schema and unknown params are
  // rejected before dispatch — 0 of the 2,086 persisted frames carry a `tasks`
  // key); any other length means the card will not guess which child to
  // describe, so the header keeps today's text.
  const soleRow = rows.length === 1 ? rows[0] : undefined;

  // `key` is the row's RESOLVED SESSION ID when one resolved (`resolvedSessionId
  // ?? ...` in `SubagentRowDescriptor`), so its absence means the row carries no
  // `sessionId` from either the store entry or a result — which is exactly the
  // state in which all three remaining segments are unreachable: the board is
  // keyed on the Session id, the transcript is keyed on the Session id, and the
  // clock needs a `startedAt` that only the store entry has. Left ungated, the
  // override then collapses to segment 1 alone — the literal `subagent`, which is
  // the tool's own TITLE, so the row reads as nothing at all and every such row
  // in the feed looks identical. This row therefore goes back to
  // `summarizeToolCall`'s own `case "subagent"` and shows the task text instead,
  // i.e. the pre-change behaviour, which is still strictly more informative.
  //
  // GATED ON THE IDENTITY AND NOTHING ELSE. A child that resolved a Session but
  // has said nothing yet — no agent name, no board, no transcript — DOES get the
  // aggregate, because a clock is about to arrive and the header is the one place
  // that reads it. Both directions are pinned in
  // `SubagentDelegatingCard.headerSummary.test.tsx`.
  //
  // Measured on the operator's corpus (2,127 `subagent` frames): `task` is
  // present on 100% and empty on none, so the fallback this hands back to is
  // never a blank; `agent` and `agentName` are both absent on 17 (0.8%), where
  // segment 1 is the literal default.
  const summaryRow = soleRow?.sessionId ? soleRow : undefined;
  // Derived from `summaryRow`, not from `soleRow`, so the three readers below can
  // never see a key the aggregate was not built for — they are the same value
  // today (a `summaryRow` exists only with an id), and this makes it structural.
  const summaryKey = summaryRow?.sessionId;

  // Per-key reads: a conditional keyed on an external variable returning the
  // store's OWN value or `undefined`, the shape `SessionCostLine.tsx` and
  // `useSessionStatus.ts` use. Never a fresh object and never `?? []` inside the
  // selector — zustand re-runs a selector that yields a fresh value and
  // re-renders forever (see `src/lib/sessionLookup.ts`). The bail-out is on the
  // per-key VALUE, not on the map: the selector returns `s.todos[summaryKey]`, so
  // a writer that replaces the MAP but leaves the array at `summaryKey` alone
  // still yields the same array reference and `Object.is(prev, next)` holds. The
  // writers in `src/store/interactive.ts` are two kinds — `applyTodoUpdate` and
  // `applyTodoClear` REPLACE the per-key value (a new array / a deleted key), and
  // `dismissSession` rebuilds the map but deletes only its own Session's key, so
  // every OTHER key's array keeps its identity. Either way a sibling card's
  // selector bails on `Object.is`.
  const board = useInteractive((s) => (summaryKey ? s.todos[summaryKey] : undefined));
  const isRunningChild = summaryRow?.status === "running";
  // GATED: a completed child's tool name is meaningless and its clock has
  // stopped, and a child with no board is not worth a scan over a transcript
  // averaging 179 frames (p90 338, max 1,009 — measured). Both conditions are
  // cheap to evaluate and the gate is what keeps the read off the 25% of
  // children with no board. Cited precedent is `SessionCostLine.tsx`, NOT
  // `SubagentDetailHost.tsx`'s `s.messages[sessionId]?.length ?? 0` — a selector
  // yielding a freshly computed NUMBER is the shape the `sessionLookup.ts`
  // warning is about, made safe only because a number compares by `Object.is`.
  const childMessages = useSessions((s) =>
    summaryKey && isRunningChild && board && board.length > 0
      ? s.messages[summaryKey]
      : undefined,
  );

  const headerChips = (() => {
    if (!summaryRow) return undefined;
    const row = summaryRow;
    // Segment 1 is NEVER omitted (`agentName` already defaults to `"subagent"`),
    // so the aggregate cannot start with a stray separator. It IS bounded, for the
    // reason `AGENT_NAME_BUDGET` records: the slot cuts the tail, so an unbounded
    // name would eat the informative segments behind it, tool name first.
    const parts: string[] = [
      row.agentName.length > AGENT_NAME_BUDGET
        ? row.agentName.slice(0, AGENT_NAME_BUDGET - 1) + "…"
        : row.agentName,
    ];
    // The SAME five inputs `SubagentRow`'s clock reads — `status`, `storeEntry`,
    // `progress`, `result` are fields on every `SubagentRowDescriptor` and `now`
    // is this card's own state. No sixth input, so no new subscription — and the
    // branch structure itself lives in `childDurationMs`, shared with the row, so
    // the two clocks cannot drift apart.
    const durationMs = childDurationMs(row, now);
    // The CLOCK is UNBOUNDED on purpose: `formatDuration` never emits hours, so
    // a 10-hour delegate reads `600m0s`. Accepted because the slot is
    // `min-w-0 truncate` — an over-long aggregate degrades by ellipsis, never
    // layout — and because the tail is the LEAST informative part of the
    // string: a settled duration of `600m0s` still reads, and the name / board
    // / tool that answer "what is the child doing" sit AHEAD of it. Segment 1
    // has its own budget (`AGENT_NAME_BUDGET`) precisely because it sits AHEAD
    // of the clock — a name that ran on would eat the segments behind it, tool
    // first — so the two are governed by opposite rules for the SAME reason.
    // Adding an hours arm to the shared helper would repaint every consumer of
    // it (the expanded activity line, the metadata strip, the sheet) — a wider
    // blast radius than this card owns, and one this card does not carry.
    if (durationMs !== undefined && durationMs > 0) {
      parts.push(formatDuration(durationMs));
    }
    if (board && board.length > 0) {
      const completed = board.filter((i) => i.status === "completed").length;
      // `Todo: 0/5` is INFORMATION, not noise: it is what a stalled delegate
      // looks like from outside.
      parts.push(`Todo: ${completed}/${board.length}`);
    }
    // The name and nothing else — `currentToolTitle` deliberately skips the
    // per-tool clock, which an orphaned tool row strands and the transcript alone
    // cannot distinguish from a genuine mid-batch wait.
    const tool = currentToolTitle(childMessages);
    if (tool) parts.push(tool);
    return (
      <>
        {parts.map((part, idx) => (
          <Fragment key={idx}>
            <span className="shrink-0 text-foreground-subtlest">·</span>
            <span className="shrink-0 whitespace-nowrap text-foreground-subtlest">
              {part}
            </span>
          </Fragment>
        ))}
      </>
    );
  })();

  return (
    <div className="flex w-full flex-col">
      <ToolCallCardHeader
        title={title}
        status={status}
        rawInput={rawInput}
        rawOutput={rawOutput}
        open={open}
        onToggle={() => setOpen((prev) => !prev)}
        files={[]}
        stat={undefined}
        range={undefined}
        isShell={false}
        command={undefined}
        headerChips={headerChips}
      />
      {open && rows.length > 0 && (
        <div className="mt-1.5 flex flex-col gap-2">
          {rows.map((row) => (
            <SubagentRow
              key={row.key}
              row={row}
              now={now}
              toolCallAt={at}
              onSelect={select}
            />
          ))}
        </div>
      )}
      {open && rows.length === 0 && (
        <p className="font-mono text-ui-base text-foreground-subtle">
          No subagents yet.
        </p>
      )}
    </div>
  );
}
