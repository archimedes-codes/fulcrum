import { sendPrompt, type StopReason } from "../lib/tauri";
import { useSessions } from "./sessions";
import { useInteractive } from "./interactive";
import { useQueuedPrompts } from "./queuedPrompts";

/**
 * Prefix a user follow-up with `@<agentName>` unless the text already opens
 * with that mention, so the parent session knows which subagent the follow-up
 * targets.
 */
export function formatSubagentFollowUp(
  agentName: string,
  text: string,
): string {
  const trimmed = text.trim();
  if (!trimmed) return "";
  const mention = `@${agentName}`;
  if (
    trimmed.toLowerCase().startsWith(`${mention.toLowerCase()} `) ||
    trimmed.toLowerCase() === mention.toLowerCase()
  ) {
    return trimmed;
  }
  return `${mention} ${trimmed}`;
}

function isParentBusy(parentSessionId: string): boolean {
  const s = useSessions.getState();
  const interactive = useInteractive.getState();
  const agentState = interactive.agentState[parentSessionId];
  return (
    Boolean(s.inTurn[parentSessionId]) ||
    Boolean(s.compacting[parentSessionId]) ||
    agentState === "working" ||
    agentState === "blocked"
  );
}

/**
 * Deliver a follow-up prompt authored in a subagent's view to its parent
 * session.
 *
 * Subagent workers in `archimedes-codes-harness-worker` close on settle and return
 * to the parent session, so follow-ups route through the parent addressed to
 * `@<agentName>`:
 * - If the parent is currently busy, enqueue into the parent's prompt queue so
 *   `usePromptQueueFlusher` delivers it automatically when the parent settles.
 * - If the parent is idle (resuming it first if it was stored), send directly
 *   via `sendPrompt`.
 */
export async function dispatchSubagentFollowUp(
  parentSessionId: string,
  agentName: string,
  rawText: string,
  opts?: { onStarted?: () => void },
): Promise<"sent" | "queued"> {
  const formatted = formatSubagentFollowUp(agentName, rawText);
  if (!formatted) return "queued";

  if (isParentBusy(parentSessionId)) {
    useQueuedPrompts.getState().enqueue(parentSessionId, {
      id: crypto.randomUUID(),
      text: formatted,
      attachments: [],
      state: "queued",
    });
    opts?.onStarted?.();
    return "queued";
  }

  let sessionsState = useSessions.getState();
  const isLive = sessionsState.sessions.some(
    (s) => s.sessionId === parentSessionId,
  );
  if (!isLive) {
    await sessionsState.resumeSession(parentSessionId);
    sessionsState = useSessions.getState();
  }

  // Re-check busy after any resume await.
  if (isParentBusy(parentSessionId)) {
    useQueuedPrompts.getState().enqueue(parentSessionId, {
      id: crypto.randomUUID(),
      text: formatted,
      attachments: [],
      state: "queued",
    });
    opts?.onStarted?.();
    return "queued";
  }

  sessionsState.addUserMessage(parentSessionId, formatted);
  sessionsState.beginTurn(parentSessionId);
  opts?.onStarted?.();
  try {
    const reason = (await sendPrompt(parentSessionId, formatted)) as StopReason;
    useSessions.getState().turnCompleted(parentSessionId, reason);
    return "sent";
  } catch (err) {
    useSessions.getState().turnCompleted(parentSessionId, "cancelled");
    throw err;
  }
}

/**
 * Drain all live prompts queued under a subagent session when that subagent
 * finishes and forward them in order to its parent session.
 */
export async function flushSubagentQueuedPrompts(
  childSessionId: string,
  parentSessionId: string,
  agentName: string,
): Promise<void> {
  const queueStore = useQueuedPrompts.getState();
  const takenTexts: string[] = [];
  while (true) {
    const next = queueStore.takeHead(childSessionId);
    if (!next) break;
    queueStore.forget(childSessionId, next.id);
    if (next.text.trim()) {
      takenTexts.push(next.text);
    }
  }
  for (const text of takenTexts) {
    try {
      await dispatchSubagentFollowUp(parentSessionId, agentName, text);
    } catch (err) {
      console.error("Failed to forward queued subagent follow-up:", err);
    }
  }
}
