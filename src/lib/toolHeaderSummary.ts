import { summarizeToolCall } from "./toolOutput";

function truncate(s: string, max: number): string {
  return s.length > max ? s.slice(0, max) + "…" : s;
}

function detailsOf(rawOutput: unknown): Record<string, unknown> | undefined {
  if (typeof rawOutput !== "object" || rawOutput === null) return undefined;
  const details = (rawOutput as Record<string, unknown>).details;
  return typeof details === "object" && details !== null
    ? (details as Record<string, unknown>)
    : undefined;
}

function firstTextContent(rawOutput: unknown): string | undefined {
  if (typeof rawOutput === "string") return rawOutput;
  if (typeof rawOutput !== "object" || rawOutput === null) return undefined;
  const content = (rawOutput as Record<string, unknown>).content;
  if (!Array.isArray(content)) return undefined;
  for (const item of content) {
    if (
      typeof item === "object" &&
      item !== null &&
      (item as Record<string, unknown>).type === "text" &&
      typeof (item as Record<string, unknown>).text === "string"
    ) {
      const text = (item as Record<string, unknown>).text as string;
      if (text.trim() !== "") return text;
    }
  }
  return undefined;
}

function summarizeTaskResult(rawOutput: unknown): string | undefined {
  const details = detailsOf(rawOutput);
  const task =
    details && typeof details.task === "object" && details.task !== null
      ? (details.task as Record<string, unknown>)
      : undefined;
  if (task) {
    const num = typeof task.number === "number" ? task.number : undefined;
    const title = typeof task.title === "string" ? task.title.trim() : "";
    if (num !== undefined && title !== "") return truncate(`T${num} ${title}`, 64);
    if (num !== undefined) return `T${num}`;
    if (title !== "") return truncate(title, 60);
  }
  // Fallback: parse `created #3 [/w] id — Title` / `#3 [stage] id — Title`
  const text = firstTextContent(rawOutput);
  if (text) {
    const firstLine = text.split("\n", 1)[0]?.trim() ?? "";
    const match = /^(?:(?:created|edited)\s+)?#(\d+)\s+\[[^\]]*\]\s+\S+\s+[—-]\s+(.+?)(?:\s+\(artifacts:[^)]*\))?$/.exec(
      firstLine,
    );
    if (match) {
      return truncate(`T${match[1]} ${match[2].trim()}`, 64);
    }
  }
  return undefined;
}

function summarizeAskResult(rawOutput: unknown): string | undefined {
  const details = detailsOf(rawOutput);
  if (!details) return undefined;
  const answers: string[] = [];
  if (Array.isArray(details.results)) {
    for (const rawEntry of details.results) {
      if (typeof rawEntry !== "object" || rawEntry === null) continue;
      const entry = rawEntry as Record<string, unknown>;
      const chosen: string[] = [];
      const arr = Array.isArray(entry.selected)
        ? entry.selected
        : Array.isArray(entry.selectedOptions)
          ? entry.selectedOptions
          : [];
      for (const item of arr) {
        if (typeof item === "string" && item.trim() !== "") {
          chosen.push(item.trim());
        }
      }
      if (
        typeof entry.customInput === "string" &&
        entry.customInput.trim() !== "" &&
        !chosen.includes(entry.customInput.trim())
      ) {
        chosen.push(entry.customInput.trim());
      }
      if (chosen.length > 0) {
        answers.push(chosen.join(", "));
      }
    }
  }
  if (
    answers.length === 0 &&
    typeof details.customInput === "string" &&
    details.customInput.trim() !== ""
  ) {
    answers.push(details.customInput.trim());
  }
  if (answers.length === 0) return undefined;
  return truncate(answers.join(" · "), 80);
}

/**
 * Result-aware header summary for a tool call row: uses `rawOutput` when the
 * completed result carries a cleaner human label than `rawInput` alone (task
 * number + title for task tools, destination stage for `move_task`/`mark_done`,
 * and the user's chosen options for `ask`), falling back to `summarizeToolCall`
 * while pending or when the result carries no structured summary.
 *
 * `summaryOverride` is the one input this function cannot derive: a `subagent`
 * card's aggregate is built from a child session's transcript, todo board and
 * clock, none of which are reachable from `(title, rawInput, rawOutput)`, so
 * the CALLER computes it and passes it in — see `summarizeToolCallHeader — the
 * subagent aggregate override` in `src/lib/toolHeaderSummary.test.ts`.
 */
export function summarizeToolCallHeader(
  title: string,
  rawInput: unknown,
  rawOutput: unknown,
  /**
   * A summary the CALLER computed and this function cannot reach — the
   * `subagent` card's aggregate (agent · elapsed · todo count · current tool),
   * built from a child session's transcript, todo board and clock. `undefined`
   * for every other tool, and for `subagent` before the card has a child, so
   * the fallthrough below stays the real fallback. Optional so the two
   * existing production callers and every existing test keep compiling.
   */
  summaryOverride?: string,
): string | undefined {
  switch (title) {
    // RETIRED VERBS, KEPT ON PURPOSE. `create_task` / `edit_task` / `get_task` /
    // `move_task` answered the Task board, which is gone from this app — but a
    // tool-call row is PERSISTED (`messages` in `fulcrum.db`), so a transcript
    // stored while the board existed still replays these names, and a Worker
    // built before the deletion can still emit them. Removing the arms would not
    // delete the board; it would make an old row's header fall through to a raw
    // JSON dump of its input. Same reasoning as `AppMode` in `src/lib/appView.ts`,
    // which keeps a one-member union for the same reason. Delete only when no
    // stored row can carry the name.
    case "create_task":
    case "edit_task":
    case "get_task":
      return summarizeTaskResult(rawOutput) ?? summarizeToolCall(title, rawInput);
    case "move_task": {
      const details = detailsOf(rawOutput);
      const outcome =
        details && typeof details.moveOutcome === "object" && details.moveOutcome !== null
          ? (details.moveOutcome as Record<string, unknown>)
          : undefined;
      if (outcome && typeof outcome.toStage === "string" && outcome.toStage !== "") {
        return `→ ${outcome.toStage}`;
      }
      return summarizeToolCall(title, rawInput);
    }
    case "mark_done": {
      const details = detailsOf(rawOutput);
      const advice =
        details && typeof details.advanceAdvice === "object" && details.advanceAdvice !== null
          ? (details.advanceAdvice as Record<string, unknown>)
          : undefined;
      const dest =
        advice && typeof advice.destination === "object" && advice.destination !== null
          ? (advice.destination as Record<string, unknown>)
          : undefined;
      const destLabel =
        dest && typeof dest.label === "string" && dest.label.trim() !== ""
          ? dest.label.trim()
          : dest && typeof dest.slug === "string" && dest.slug.trim() !== ""
            ? dest.slug.trim()
            : undefined;
      if (destLabel) return `→ ${destLabel}`;
      return summarizeToolCall(title, rawInput);
    }
    case "ask":
      return summarizeAskResult(rawOutput) ?? summarizeToolCall(title, rawInput);
    case "subagent":
      // The card's aggregate wins when it has one; otherwise the task-prose
      // cut stands, so a frame with no resolved child still reads as today.
      return summaryOverride ?? summarizeToolCall(title, rawInput);
    default:
      return summarizeToolCall(title, rawInput);
  }
}
