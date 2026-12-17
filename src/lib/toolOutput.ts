import { basenameOfPath } from "./paths";
import type { CompactionReason } from "./tauri";
import type { ToolCallUiStatus } from "./sessionTypes";
import type { LucideIcon } from "lucide-react";
import {
  SquareTerminalIcon,
  FileTextIcon,
  FilePenIcon,
  PencilIcon,
  SearchIcon,
  ListIcon,
  GlobeIcon,
  DownloadIcon,
  MessageCircleQuestionIcon,
  ListTodoIcon,
  SparklesIcon,
  WandSparklesIcon,
  BotIcon,
  PlugIcon,
  WrenchIcon,
  ArchiveIcon,
  Minimize2Icon,
  SquarePlusIcon,
  ClipboardPenIcon,
  ClipboardListIcon,
  ArrowRightLeftIcon,
  CircleCheckIcon,
  LayoutGridIcon,
  CodeXmlIcon,
} from "lucide-react";

/** Truncate to `max` chars, appending an ellipsis when cut. */
function truncate(s: string, max: number): string {
  return s.length > max ? s.slice(0, max) + "…" : s;
}

/** The character budget for a summary arm that returns a raw value the model
 *  supplied (a command, a path, a pattern, a query, a url). This is a
 *  BACKSTOP against a pathological string, not a percentile choice — the row
 *  clips VISUALLY anyway (its slot is `min-w-0 truncate`, which cuts at the
 *  container width, not at a character count), so nothing here is tuned to
 *  cover typical input.
 *
 *  WHAT IS MEASURED, and what is NOT, so a reader does not inherit a false
 *  claim: `docs/research/subagent-delegating-header-summary-text.md` § 2 measured
 *  the `bash` arm's raw commands across 67,887 real frames at **median 257, p90
 *  712, max 27,478 chars**. So 120 is BELOW the median, not above the 99th
 *  percentile of it — the earlier version of this comment said the opposite and
 *  the cited report never contained that sentence (it has no occurrence of
 *  "percentile" or "99th"). 120 was chosen as a bound that keeps a pathological
 *  command off the layout while leaving a readable command intact; it is not a
 *  claim about how often it bites. The same § 1 measured the `subagent` task
 *  prompts it replaced (median 4,371 chars) and found that NO cut length fixes
 *  their prose — which is why that arm is gone rather than re-budgeted. */
const SUMMARY_BUDGET = 120;

/**
 * A one-line summary of a tool call's input (the header line): the
 * command / file path / pattern, per the approved design table.
 * Unknown tools fall back to a compact JSON dump of the input;
 * `undefined` when there is nothing worth showing.
 */
export function summarizeToolCall(title: string, rawInput: unknown): string | undefined {
  if (typeof rawInput !== "object" || rawInput === null) return undefined;
  const input = rawInput as Record<string, unknown>;
  const str = (k: string): string | undefined =>
    typeof input[k] === "string" ? (input[k] as string) : undefined;
  switch (title) {
    case "bash":
    case "sudo_exec":
    case "powershell":
      return str("command") === undefined
        ? undefined
        : truncate(str("command") as string, SUMMARY_BUDGET);
    case "read": {
      const path = str("path");
      if (!path) return undefined;
      const offset = typeof input.offset === "number" ? input.offset : undefined;
      const limit = typeof input.limit === "number" ? input.limit : undefined;
      // pi's `read` offset is 1-based; the end line is inclusive.
      if (offset !== undefined && limit !== undefined)
        return truncate(`${path} (L${offset}–${offset + limit - 1})`, SUMMARY_BUDGET);
      return truncate(path, SUMMARY_BUDGET);
    }
    case "write":
      return str("path") === undefined
        ? undefined
        : truncate(str("path") as string, SUMMARY_BUDGET);
    case "edit": {
      const path = str("path");
      if (!path) return undefined;
      const n = Array.isArray(input.edits) ? (input.edits as unknown[]).length : 0;
      return truncate(n > 1 ? `${path} (${n} edits)` : path, SUMMARY_BUDGET);
    }
    case "grep":
    case "find": {
      const pattern = str("pattern");
      if (!pattern) return undefined;
      const path = str("path");
      return truncate(path ? `${pattern} in ${path}` : pattern, SUMMARY_BUDGET);
    }
    case "ls": {
      const path = str("path");
      return path === undefined ? "." : truncate(path, SUMMARY_BUDGET);
    }
    case "web_search":
      return str("query") === undefined
        ? undefined
        : truncate(str("query") as string, SUMMARY_BUDGET);
    // The desktop-owned Search verb (ADR 0121) reads the SAME argument its crate
    // sibling does, so it shares the arm's shape. It needs its own arm rather than
    // the default one because it is the only host verb with a provider badge: the
    // default arm's `JSON.stringify(rawInput)` put the raw argument blob in the
    // summary slot next to a `specstream` badge, and the engine name appeared twice.
    case "specstream_search":
      return str("query") === undefined
        ? undefined
        : truncate(str("query") as string, SUMMARY_BUDGET);
    case "fetch_content":
      return str("url") === undefined ? undefined : truncate(str("url") as string, SUMMARY_BUDGET);
    case "get_search_content": {
      const id = str("response_id") ?? str("responseId");
      if (!id) return undefined;
      const handle = truncate(id, 40);
      const findText = str("find_text") ?? str("findText");
      // The COMPOSITION is what is bounded, not `find_text` alone — the rule the
      // `mcp` arm's comment records. `find_text` is a raw model-supplied string
      // (a cached response can be fetched with a whole document section as the
      // needle), and cutting only the suffix would leave the id amputated
      // mid-token: strictly worse than the unbounded string it replaced.
      if (findText) return truncate(`${handle} (${findText})`, SUMMARY_BUDGET);
      const offset = typeof input.offset === "number" ? input.offset : undefined;
      const limit = typeof input.limit === "number" ? input.limit : undefined;
      if (offset !== undefined && limit !== undefined)
        return `${handle} (${offset}–${offset + limit})`;
      return handle;
    }
    case "ask": {
      const questions = input.questions;
      const first =
        Array.isArray(questions) && questions.length > 0 ? questions[0] : undefined;
      const q =
        first && typeof first === "object"
          ? (first as Record<string, unknown>).question
          : undefined;
      return typeof q === "string" ? truncate(q, 60) : undefined;
    }
    case "list_skills":
    case "list_agents":
    // `list_board` is a RETIRED verb (the Task board is gone), kept because a
    // persisted `messages` row still carries the name and a bare catalog call
    // must never fall through to a raw JSON dump of its input. See the same
    // reasoning on `AppMode` in `src/lib/appView.ts`.
    case "list_board":
    case "codemode":
      // Bare catalog calls and codemode (whose header renders nested-call chips)
      // should never fall through to a raw JSON dump of their input.
      return undefined;
    // The four `create_task` … `write_artifact` arms below are RETIRED verbs, kept
    // for the same reason as `list_board` above: old transcript rows replay them.
    case "create_task":
    case "edit_task": {
      const taskTitle = str("title");
      return taskTitle ? truncate(taskTitle, 60) : undefined;
    }
    case "get_task":
      return undefined;
    case "move_task": {
      const toStage = str("to_stage");
      return toStage ? truncate(`→ ${toStage}`, SUMMARY_BUDGET) : undefined;
    }
    case "get_artifact":
    case "write_artifact":
      return str("key") === undefined ? undefined : truncate(str("key") as string, SUMMARY_BUDGET);
    case "mark_done":
      return str("outcome") === undefined
        ? undefined
        : truncate(str("outcome") as string, SUMMARY_BUDGET);
    case "read_skill": {
      const name = str("name");
      if (!name) return undefined;
      const bundled = str("path");
      // The skill name is the handle; a bundled file rides along by its
      // basename (the `./` prefix adds no information).
      return truncate(bundled ? `${name} → ${basenameOfPath(bundled)}` : name, SUMMARY_BUDGET);
    }
    case "manage_todo_list":
      return str("operation") === undefined
        ? undefined
        : truncate(str("operation") as string, SUMMARY_BUDGET);
    // The harness's compaction card (issue #90): the trigger is the only thing
    // worth the header, and the raw reason string is not prose. Exhaustive —
    // a fourth reason fails `pnpm build` (TS2322 on the never arm), so the
    // card cannot silently lose its subtitle again.
    case "compaction": {
      const reason = str("reason") as CompactionReason | undefined;
      if (reason === undefined) return undefined;
      switch (reason) {
        case "manual":
          return "requested with /compact";
        case "threshold":
          return "context over threshold";
        case "overflow":
          return "provider context overflow";
        default: {
          const exhaustive: never = reason; // a 4th member errors HERE (TS2322)
          void exhaustive;                 // REQUIRED — noUnusedLocals
          return undefined;                // the "weird"/absent pin — runtime fallback
        }
      }
    }
    case "subagent": {
      const task = str("task");
      if (task) return truncate(task, 60);
      const tasks = input.tasks;
      return Array.isArray(tasks) ? `${tasks.length} tasks` : undefined;
    }
    case "mcp": {
      const tool = str("tool");
      const server = str("server");
      const search = str("search");
      const describe = str("describe");
      const connect = str("connect");
      const action = str("action");
      // The tool being called (most specific), optionally with the server
      // it is called on. The COMPOSITION is what is bounded, not its inputs:
      // cutting `tool` alone would amputate the server name mid-word
      // (`"xxx…(po"`), which is strictly worse than an unbounded string.
      if (tool)
        return server
          ? truncate(`${tool} (${server})`, SUMMARY_BUDGET)
          : truncate(tool, SUMMARY_BUDGET);
      // A server-scoped action (list / auth / connect) → the server name.
      if (server) return truncate(server, SUMMARY_BUDGET);
      // A cross-server action (search / describe / connect).
      if (search) return truncate(`search: ${search}`, SUMMARY_BUDGET);
      if (describe) return truncate(`describe: ${describe}`, SUMMARY_BUDGET);
      if (connect) return truncate(`connect ${connect}`, SUMMARY_BUDGET);
      if (action) return truncate(action, SUMMARY_BUDGET);
      return undefined; // the bare status call (mcp({})).
    }
    default: {
      // Its OWN 80 rather than `SUMMARY_BUDGET`'s 120: this arm dumps the whole
      // `rawInput` as JSON, and a JSON dump is DENSER than any of the arms above —
      // quotes, braces and key names eat a third of it — so the same character
      // count carries less signal and reads worse in a one-line slot. Tighter is
      // the right direction here, not looser.
      const text = JSON.stringify(rawInput);
      return text === "{}" || text === "null" ? undefined : truncate(text, 80);
    }
  }
}

/**
 * A human duration for a millisecond span (`<60s` → `Ns`, `<60m` → `Nm`,
 * else `Nh`) — the live tool duration in the subagent activity line.
 */
export function formatDuration(ms: number): string {
  if (ms < 100) return "<0.1s";
  if (ms < 1000) return `${(ms / 1000).toFixed(1)}s`;
  const s = Math.floor(ms / 1000);
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}m${rem > 0 ? `${rem}s` : ""}`;
}

export function formatTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1).replace(/\.0$/, "")}k`;
  return String(n);
}

/**
 * A money figure for the surfaces that route through this helper (the subagent
 * card's cost chip, the subagent transcript's metrics line).
 *
 * The zero rule is deliberate and load-bearing: `0` (and anything non-positive)
 * renders the EMPTY string, which is how "no figure to show" becomes "prints
 * nothing" at both consumers (the card also gates on `row.cost > 0`). Do not
 * "help" by returning `$0.00` — that is a different surface's rule
 * (`SessionCostLine` prints `$0.00` for a real zero, because it distinguishes a
 * real zero from an unknown figure and this helper never did).
 *
 * The sub-cliff band is the fix below, and it exists because `toFixed(4)` is a
 * LIE below `$0.00005`: every non-zero figure under that ceiling rounds to the
 * literal `"$0.0000"`, and both consumers happily print a truthy string — so a
 * child whose four calls cost `≈$0.0000341` in total displayed `$0.0000`, i.e.
 * "free", for money that was genuinely spent. That is issue #87's own defect
 * class (reporting an outcome that was not observed) arriving through the
 * formatter, and the band is not hypothetical: the measured per-call figures on
 * the live proxy are `0.000011662`, `0.0000047597`, `0.00001243` and `0.00002122`
 * — ALL of them inside it.
 *
 * So below the ceiling: two significant digits (`$0.000012`). AT or ABOVE it the
 * output is byte-identical to what this helper has always produced — the ceiling
 * is exactly the point where `toFixed(4)` stops rounding to zero (`0.000049999`
 * used to print `$0.0000`; `0.00005` printed `$0.0001` and still does), so the
 * patch cannot change any figure that was being rendered truthfully. Measured:
 * every change falls strictly below the ceiling, and every value the existing
 * tests seed (`0`, `0.0042`, `0.035`, `0.15`, `0.02`) is unchanged.
 *
 * Known residue of this shape: below `1e-6` `toPrecision` switches to
 * exponential, so a figure that small prints e.g. `$9.9e-7` — ugly, but never a
 * false zero. No observed provider figure lands there, and a `<$0.000001` form
 * was deliberately NOT added here: this helper's consumers are chips, and
 * inventing a second rule for a band nothing produces is how the next rounding
 * lie gets written. (`SessionCostLine` owns that form for the session line,
 * where the accumulation matters.)
 */
export function formatCost(cost: number): string {
  if (!cost || cost <= 0) return "";
  // Below the point where `toFixed(4)` would round a real figure to `$0.0000`.
  if (cost < 0.00005) return "$" + Number(cost).toPrecision(2);
  if (cost < 0.01) return "$" + cost.toFixed(4);
  return "$" + cost.toFixed(2);
}

export const THINKING_GLYPHS: Record<string, string> = {
  off: "○",
  minimal: "○",
  none: "○", // LiteLLM verbatim vocabulary — a thinking-OFF level
  low: "◔",
  medium: "◑",
  high: "◕",
  xhigh: "●",
  max: "●",
};

export function formatThinkingIndicator(level?: string): string | undefined {
  if (!level) return undefined;
  const glyph = THINKING_GLYPHS[level.toLowerCase()] ?? "◑";
  return `${glyph} ${level}`;
}

export function cleanModelName(model?: string): string | undefined {
  if (!model) return undefined;
  // The level is the trailing segment after the LAST `:` (a model id
  // may contain `:` — mirrors Rust's `ModelRef::parse` / `rsplit_once`).
  const i = model.lastIndexOf(":");
  return i >= 0 ? model.slice(0, i) : model;
}

export function extractThinkingFromModel(model?: string): string | undefined {
  if (!model) return undefined;
  const i = model.lastIndexOf(":");
  return i >= 0 ? model.slice(i + 1) : undefined;
}

/** The minimum a catalog entry has to carry to answer a window lookup — the
 * `ModelDto` fields that matter, structurally, so a caller can pass the real
 * catalog (or a test's two-field stub) without importing `ModelDto`. */
export type ContextWindowCatalogEntry = {
  id: string;
  provider: string;
  contextWindow: number;
};

/**
 * The model's context window, preferring the LIVE catalog over any guess.
 *
 * The hardcoded table below is a LAST RESORT and it is knowably wrong in the
 * direction that matters: it answers from the model NAME, so every deepseek
 * model read 64k — a 1M-window model was scored at 6% of its real window, and
 * the subagent card's context percentage (its only consumer) was off by the
 * same factor (#85). The catalog is the authority the providers themselves
 * declare, so it wins whenever it knows the model.
 *
 * The composed key is matched the way `ModelKey::parse` splits it — the provider
 * id never contains `/`, the MODEL id may, so the FIRST `/` is the boundary. A
 * substring match would let another provider's model answer for this one, which
 * is why the match is on the exact `provider` / `id` pair and not on `includes`.
 *
 * An entry the catalog does not carry (a model that was never discovered, or a
 * bare id with no provider prefix) falls through to the table, unchanged.
 */
export function getModelContextWindow(
  model?: string,
  catalog?: readonly ContextWindowCatalogEntry[],
): number {
  if (model && catalog && catalog.length > 0) {
    const slash = model.indexOf("/");
    const provider = slash > 0 ? model.slice(0, slash) : "";
    const id = slash > 0 ? model.slice(slash + 1) : model;
    const hit = catalog.find((m) => m.provider === provider && m.id === id);
    if (hit) return hit.contextWindow;
  }
  if (!model) return 200_000;
  const lower = model.toLowerCase();
  if (lower.includes("gemini")) return 1_000_000;
  if (lower.includes("claude")) return 200_000;
  if (lower.includes("o1") || lower.includes("o3")) return 200_000;
  if (lower.includes("gpt-4")) return 128_000;
  if (lower.includes("deepseek")) return 64_000;
  if (lower.includes("qwen")) return 128_000;
  if (lower.includes("llama")) return 128_000;
  return 128_000;
}

/**
 * One subagent's ACTIVITY line (the pi-fulcrum `buildActivityLine`
 * treatment, condensed): the failure reason, or `Done` / `Failed`, or
 * the current tool + args + live duration, or the LAST line of the
 * subagent's streamed output (the "what is it working on" line), or
 * `Starting...`. `undefined` when there is nothing to show.
 */
export function subagentActivityLine(
  e: Record<string, unknown>,
  now = Date.now(),
): string | undefined {
  if (typeof e.error === "string" && e.error !== "") return truncate(e.error, 80);
  const status = typeof e.status === "string" ? e.status : undefined;
  if (status === "completed") return "Done";
  if (status === "failed") return "Failed";
  if (status === "running") {
    const tool = typeof e.currentTool === "string" ? e.currentTool : undefined;
    if (tool) {
      const args = typeof e.currentToolArgs === "string" ? e.currentToolArgs : "";
      const startedAt =
        typeof e.currentToolStartedAt === "number" ? e.currentToolStartedAt : undefined;
      const duration =
        startedAt !== undefined ? ` · ${formatDuration(now - startedAt)}` : "";
      return (args !== "" ? `${tool}: ${truncate(args, 60)}` : tool) + duration;
    }
    if (Array.isArray(e.toolCalls) && e.toolCalls.length > 0) {
      const lastCall = e.toolCalls[e.toolCalls.length - 1] as
        | { name?: string; argsPreview?: string; error?: boolean }
        | string;
      if (typeof lastCall === "string") {
        return truncate(lastCall, 60);
      }
      if (lastCall && typeof lastCall.name === "string") {
        const glyph = lastCall.error ? "✗" : "✓";
        const suffix = lastCall.argsPreview ? `: ${truncate(lastCall.argsPreview, 60)}` : "";
        return `${glyph} ${lastCall.name}${suffix}`;
      }
    }
    // The last non-empty line of the subagent's streamed output (the
    // "what is it working on" line the user asked for).
    const recent = Array.isArray(e.recentOutput)
      ? (e.recentOutput as unknown[]).filter(
          (l): l is string => typeof l === "string" && l.trim() !== "",
        )
      : [];
    if (recent.length > 0) return truncate(recent[recent.length - 1] as string, 80);
    if (typeof e.output === "string" && e.output.trim() !== "") {
      const lines = (e.output as string)
        .split("\n")
        .filter((l) => l.trim() !== "");
      if (lines.length > 0) return truncate(lines[lines.length - 1], 80);
    }
    return "Starting...";
  }
  // The final `results` shape (with `exitCode` + `finalOutput`, no `status`):
  // the last line of the subagent's final output (the "what it worked on"
  // line the user asked for), or `Done` / `Failed` when there is none.
  const exitCode = typeof e.exitCode === "number" ? e.exitCode : undefined;
  if (exitCode !== undefined) {
    if (exitCode !== 0 && typeof e.error === "string" && e.error !== "") {
      return truncate(e.error, 80);
    }
    const final = typeof e.finalOutput === "string" ? e.finalOutput : "";
    const lines = final.split("\n").filter((l) => l.trim() !== "");
    if (lines.length > 0) return truncate(lines[lines.length - 1], 80);
    return exitCode === 0 ? "Done" : "Failed";
  }
  return undefined;
}

/**
 * The subagent tool's `details` (the progress envelope — NOT display text)
 * as a human-readable summary: one block per subagent — `<agent>: <task>`
 * + the activity line. Prefers the live `progress` (while any subagent is
 * still running) and falls back to the final `results`. `undefined` when
 * there is nothing to show.
 */
function summarizeSubagentDetails(details: unknown): string | undefined {
  if (typeof details !== "object" || details === null) return undefined;
  const d = details as Record<string, unknown>;
  const asEntries = (
    key: "progress" | "results",
  ): Array<Record<string, unknown>> => {
    const arr = d[key];
    if (!Array.isArray(arr)) return [];
    return (arr as unknown[]).filter(
      (x): x is Record<string, unknown> =>
        typeof x === "object" && x !== null,
    );
  };
  // Prefer the live progress while any subagent is still running; once
  // all are terminal, the final `results` carry the authoritative state
  // (the `progress` may be stale / misaligned after settle).
  const progress = asEntries("progress");
  const anyRunning = progress.some(
    (p) => p.status === "running",
  );
  const entries = anyRunning ? progress : (asEntries("results").length > 0 ? asEntries("results") : progress);
  if (entries.length === 0) return undefined;
  const blocks = entries.map((e) => {
    const agent = typeof e.agent === "string" ? e.agent : "subagent";
    const task = typeof e.task === "string" ? e.task : "";
    const header = task !== "" ? `${agent}: ${task}` : agent;
    const line = subagentActivityLine(e);
    return line !== undefined ? `${header}\n  ${line}` : header;
  });
  return blocks.join("\n\n");
}

/**
 * The subagent tool's `details` summary for ONE subagent (the `Subagents`
 * panel's transcript fallback): filters the `progress` / `results` entries
 * to the one matching `sessionId` (via `childSessionId` on `results`, or
 * the `task` on `progress` — the live entries carry no session id) and
 * renders it (the `summarizeSubagentDetails` treatment). `undefined` when
 * no entry matches (the caller falls back to the subagent's own stream).
 */
export function summarizeSubagentFor(
  details: unknown,
  sessionId: string,
  task: string,
): string | undefined {
  if (typeof details !== "object" || details === null) return undefined;
  const d = details as Record<string, unknown>;
  const pick = (
    key: "progress" | "results",
  ): Array<Record<string, unknown>> => {
    const arr = d[key];
    if (!Array.isArray(arr)) return [];
    return (arr as unknown[])
      .filter((x): x is Record<string, unknown> => typeof x === "object" && x !== null)
      .filter((x) => {
        // `results` carry the subagent's pi id; `progress` (live) do not —
        // match those on the `task` (the dispatch's task, unique per
        // subagent in practice).
        const childId = x.childSessionId;
        if (typeof childId === "string") return childId === sessionId;
        return typeof x.task === "string" && x.task === task;
      });
  };
  const filtered = { ...d, progress: pick("progress"), results: pick("results") };
  return summarizeSubagentDetails(filtered);
}

/**
 * Normalize a tool result to display text. Accepts pi's `AgentToolResult`
 * shape (`{ content: (TextContent | ImageContent)[], details? }` — text
 * items joined, images counted, `details` as a fallback), a bare string
 * (as-is), or any other object (compact JSON). `undefined` when there is
 * nothing to show.
 *
 * `failed` marks a failed tool call: its failure reason lives in
 * `details`, so an empty text item does NOT mean "no output" for failed
 * calls — the `details` fallback still applies.
 *
 * `title` (the tool name) selects tool-specific `details` rendering: the
 * `subagent` `details` is a progress envelope (not display text) and is
 * rendered as a human-readable summary (agent + task + activity line)
 * instead of a raw JSON dump.
 */
export function normalizeToolOutput(
  rawOutput: unknown,
  failed = false,
  title?: string,
): string | undefined {
  if (typeof rawOutput === "string") return rawOutput === "" ? undefined : rawOutput;
  if (typeof rawOutput !== "object" || rawOutput === null) return undefined;
  const result = rawOutput as Record<string, unknown>;
  if (Array.isArray(result.content)) {
    const parts: string[] = [];
    let hasText = false;
    let images = 0;
    for (const item of result.content as Array<Record<string, unknown>>) {
      if (item && item.type === "text" && typeof item.text === "string") {
        hasText = true;
        if (item.text !== "") parts.push(item.text);
      } else if (item && item.type === "image") images += 1;
    }
    let text = parts.join("\n");
    if (images > 0)
      text = (text ? text + "\n" : "") + `(+${images} image${images > 1 ? "s" : ""})`;
    if (text !== "") return text;
    // A text item that is present but empty (e.g. a successful command with
    // no stdout) means the tool produced no output — show "(no output)"
    // instead of metadata. Exception: a FAILED call puts its failure
    // reason in `details`, so fall back to it. Same for results with no
    // text items at all.
    if (hasText && !failed) return undefined;
  }
  if (result.details !== undefined) {
    // The `subagent` `details` is a progress envelope (not display text) —
    // render the human-readable summary; a `null` / empty summary falls
    // through to the JSON dump below (nothing to show yet).
    if (title === "subagent") {
      const summary = summarizeSubagentDetails(result.details);
      if (summary !== undefined) return summary;
    }
    const d = JSON.stringify(result.details);
    return d === "null" || d === "{}" ? undefined : d;
  }
  const whole = JSON.stringify(rawOutput);
  return whole === "{}" || whole === "null" ? undefined : whole;
}

const VERBS: Record<string, { completed: string; running: string }> = {
  bash: { completed: "Ran", running: "Running" },
  powershell: { completed: "Ran", running: "Running" },
  sudo_exec: { completed: "Ran", running: "Running" },
  read: { completed: "Read", running: "Reading" },
  write: { completed: "Wrote", running: "Writing" },
  edit: { completed: "Edited", running: "Editing" },
  grep: { completed: "Searched", running: "Searching" },
  find: { completed: "Searched", running: "Searching" },
  web_search: { completed: "Searched", running: "Searching" },
  // The desktop-owned Search verb (ADR 0121). The other eight host verbs are
  // deliberately unhoused (the raw title is honest for a verb the transcript has
  // never had to explain), but this one carries a provider badge, and an unhoused
  // verb read `specstream_search · <JSON> · specstream` — the engine name twice
  // with the verb slot empty. Same pair as `web_search`: same question, same path.
  specstream_search: { completed: "Searched", running: "Searching" },
  ls: { completed: "Listed", running: "Listing" },
  fetch_content: { completed: "Fetched", running: "Fetching" },
  get_search_content: { completed: "Read", running: "Reading" },
  ask: { completed: "Asked", running: "Asking" },
  manage_todo_list: { completed: "Todos", running: "Updating todos" },
  list_skills: { completed: "Skills", running: "Listing skills" },
  list_agents: { completed: "Listed Agents", running: "Listing Agents" },
  read_skill: { completed: "Skill", running: "Loading skill" },
  // The seven `*task*` / `*board*` / `*artifact*` entries below are RETIRED verbs —
  // the Task board is gone from this app. They stay because a tool-call row is
  // PERSISTED in `messages`, so a transcript stored while the board existed still
  // replays these names, and dropping an entry would leave its header with no verb
  // at all. Same reasoning as `AppMode` in `src/lib/appView.ts`.
  create_task: { completed: "Created Task", running: "Creating Task" },
  edit_task: { completed: "Updated Task", running: "Updating Task" },
  get_task: { completed: "Read Task", running: "Reading Task" },
  move_task: { completed: "Moved Task", running: "Moving Task" },
  mark_done: { completed: "Marked Done", running: "Marking Done" },
  list_board: { completed: "Listed Board", running: "Listing Board" },
  get_artifact: { completed: "Read Artifact", running: "Reading Artifact" },
  write_artifact: { completed: "Wrote Artifact", running: "Writing Artifact" },
  codemode: { completed: "Coded", running: "Coding" },
  subagent: { completed: "Delegated", running: "Delegating" },
  mcp: { completed: "MCP", running: "MCP" },
  // Not a dispatched tool — the harness names this card when it compacts the
  // context (issue #90). The verb pair matches the transcript's voice; the
  // trigger reason rides in the summary slot (see `summarizeToolCall`).
  compaction: { completed: "Compacted", running: "Compacting" },
};

/**
 * The header verb for a tool call. Past tense when finished (the verb
 * itself is the "done" signal — no check icon), present tense while
 * `pending` (the caller adds the `animated-gradient-text` shimmer).
 * A `failed` call takes the past tense too — the red `Failed` word is
 * the failure signal, so do not "fix" this. `undefined` for unknown
 * tools (the caller falls back to the raw title).
 */
export function toolVerb(title: string, status: ToolCallUiStatus): string | undefined {
  const v = VERBS[title];
  if (!v) return undefined;
  return status === "pending" ? v.running : v.completed;
}

const TOOL_ICONS: Record<string, LucideIcon> = {
  bash: SquareTerminalIcon,
  powershell: SquareTerminalIcon,
  sudo_exec: SquareTerminalIcon,
  read: FileTextIcon,
  write: FilePenIcon,
  edit: PencilIcon,
  grep: SearchIcon,
  find: SearchIcon,
  web_search: GlobeIcon,
  // The desktop-owned Search verb wears its crate sibling's glyph — see the `VERBS`
  // entry above for why this verb (and only this one) is housed.
  specstream_search: GlobeIcon,
  ls: ListIcon,
  fetch_content: DownloadIcon,
  get_search_content: ArchiveIcon,
  ask: MessageCircleQuestionIcon,
  manage_todo_list: ListTodoIcon,
  list_skills: SparklesIcon,
  list_agents: BotIcon,
  read_skill: WandSparklesIcon,
  create_task: SquarePlusIcon,
  edit_task: ClipboardPenIcon,
  get_task: ClipboardListIcon,
  move_task: ArrowRightLeftIcon,
  mark_done: CircleCheckIcon,
  list_board: LayoutGridIcon,
  get_artifact: FileTextIcon,
  write_artifact: FilePenIcon,
  codemode: CodeXmlIcon,
  subagent: BotIcon,
  mcp: PlugIcon,
  // The context is folded smaller and kept as a summary — the shrink glyph.
  compaction: Minimize2Icon,
};

/** The header icon for a tool call (always static — no spinner). */
export function toolIcon(title: string): LucideIcon {
  return TOOL_ICONS[title] ?? WrenchIcon;
}

export interface ToolFileSummary {
  path: string;
  fileName: string;
}

/**
 * The file a tool call touches (the header chip). `read` / `write` /
 * `edit` carry `path`; every other tool → `[]`. `fileName` is the
 * basename (the full path is the chip's `title` tooltip).
 */
export function fileSummaries(title: string, rawInput: unknown): ToolFileSummary[] {
  if (title !== "read" && title !== "write" && title !== "edit") return [];
  if (typeof rawInput !== "object" || rawInput === null) return [];
  const path = (rawInput as Record<string, unknown>).path;
  if (typeof path !== "string" || path === "") return [];
  const fileName = basenameOfPath(path);
  return [{ path, fileName: fileName !== "" ? fileName : path }];
}

/**
 * Line-count change stat — `edit` ONLY (ZCode's `getChangeStat`
 * semantics): sum over `edits[]` of `lineCount(newText)` /
 * `lineCount(oldText)`. `undefined` for other tools, missing/empty
 * `edits`, or when both totals are 0.
 */
export function editChangeStat(
  title: string,
  rawInput: unknown,
): { added: number; removed: number } | undefined {
  if (title !== "edit") return undefined;
  if (typeof rawInput !== "object" || rawInput === null) return undefined;
  const edits = (rawInput as Record<string, unknown>).edits;
  if (!Array.isArray(edits)) return undefined;
  const countLines = (s: string): number => (s === "" ? 0 : s.split("\n").length);
  let added = 0;
  let removed = 0;
  for (const e of edits as Array<Record<string, unknown>>) {
    if (typeof e.newText === "string") added += countLines(e.newText);
    if (typeof e.oldText === "string") removed += countLines(e.oldText);
  }
  if (added === 0 && removed === 0) return undefined;
  return { added, removed };
}

/**
 * The line range of a `read` with `offset` + `limit` (1-based, inclusive
 * end — same arithmetic as `summarizeToolCall`'s read case):
 * `L{offset}–{offset + limit - 1}`. `undefined` when either is missing or
 * not a number.
 */
export function readLineRange(rawInput: unknown): string | undefined {
  if (typeof rawInput !== "object" || rawInput === null) return undefined;
  const input = rawInput as Record<string, unknown>;
  const offset = typeof input.offset === "number" ? input.offset : undefined;
  const limit = typeof input.limit === "number" ? input.limit : undefined;
  if (offset === undefined || limit === undefined) return undefined;
  return `L${offset}–${offset + limit - 1}`;
}

/**
 * The Search engine that answered a `web_search`, or `undefined` for any other
 * tool or a result with no provider. Reads the tool-result frame's
 * `details.provider`.
 *
 * This is provenance the user cannot otherwise recover: the six shipped
 * providers are free and metered MIXED together, so on `brave` + `keenable` at
 * `auto` a brave `429` failing over into a per-credit API is invisible in the
 * transcript. Hence the two rules of this reader:
 *
 *  • it renders the provider id VERBATIM (`brave`, `duckduckgo`, `keenable`,
 *    `specstream`, …). A display-name map here would be a SECOND provider list
 *    next to the Rust registry and Settings' select, and hand-maintained
 *    provider lists drifting is this repo's recurring defect class;
 *  • it never invents a value. No `details`, no `provider`, an empty string or
 *    a non-string all give `undefined` — the caller renders NOTHING, so a
 *    search whose engine is unknown never looks like a search whose engine is
 *    known.
 *
 * A FAILED result is NOT badged, and that is by construction rather than by
 * oversight: no producer emits a `provider` on the failure path today. The crate's
 * `web/tools.rs` emits `"provider":` TWICE and both emissions sit inside the
 * `is_error: false` arm — once into the `global_cache().store_with_id(…)` payload
 * and once into `details` — and its error arm is `details: Some(json!({ "error": err }))`
 * with no provider key, so the count by arm is: the success arm emits it twice, the
 * error arm never. The desktop host verb's failure crosses the
 * `Result<ToolResult, String>` seam as prose, so `details` is `None` there. Hence
 * `undefined` on both, which is what this reader's second rule already prescribes:
 * it never invents a value, so an engine that is unknown renders as nothing.
 *
 * A failed search is nevertheless not unattributed to a human: `failureText` renders
 * `details.error`, and every crate failure sentence is
 * `"[brave] error: HTTP 429"` (`format_provider_error`, whose sibling
 * `format_http_error` produces exactly that shape), so the engine name IS readable in
 * the failure tooltip. Badging it as well is possible desktop-side with NO crate
 * release — the verb can return
 * `ToolResult::fail(sentence, Some(json!({"error": …, "provider": "specstream"})))`,
 * and both keys are already in the details vocabulary — but that is a production
 * decision this reader does not make: it reads what the wire carries.
 */
export function searchProviderOf(rawOutput: unknown): string | undefined {
  if (typeof rawOutput !== "object" || rawOutput === null) return undefined;
  const result = rawOutput as Record<string, unknown>;
  // The narrow is applied to `details` (not read through a parenthesised cast
  // at the use site) so the key below is spelled `details.provider`: that is
  // the idiom `toolDetailsRegistry.test.ts`'s details-frame walk collects, and
  // a read it cannot see is a read it would file as unread.
  const details = result.details as Record<string, unknown> | undefined;
  if (typeof details !== "object" || details === null) return undefined;
  const provider = details.provider;
  return typeof provider === "string" && provider !== "" ? provider : undefined;
}

/**
 * The failure reason for a failed tool call (the failure tooltip):
 * `details.error` wins, then the first non-empty `content` text item,
 * then a bare-string result as-is. `undefined` when nothing usable.
 */
export function failureText(rawOutput: unknown): string | undefined {
  if (typeof rawOutput === "string")
    return rawOutput.trim() === "" ? undefined : rawOutput;
  if (typeof rawOutput !== "object" || rawOutput === null) return undefined;
  const result = rawOutput as Record<string, unknown>;
  const details = result.details;
  if (typeof details === "object" && details !== null) {
    const err = (details as Record<string, unknown>).error;
    if (typeof err === "string" && err.trim() !== "") return err;
  }
  if (Array.isArray(result.content)) {
    for (const item of result.content as Array<Record<string, unknown>>) {
      if (
        item &&
        item.type === "text" &&
        typeof item.text === "string" &&
        item.text.trim() !== ""
      )
        return item.text;
    }
  }
  return undefined;
}
