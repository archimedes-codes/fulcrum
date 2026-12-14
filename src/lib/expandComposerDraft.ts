import { expandMentions } from "./skills";
import type { AgentDefinitionDto, SkillInfo } from "./tauri";

export interface ExpandDraftMentionsArgs {
  rawText: string;
  skills: SkillInfo[];
  agents: AgentDefinitionDto[];
  // THREE fields went with the Task board: `tasks` (the card catalog the `#`
  // prefix expanded against) plus the two optional seams `catalogIsCold` /
  // `ensureTaskCatalog` that let a send read a cold board slice on demand.
  // `#` now falls through to the skills arm, so there is nothing left to read
  // and the whole cold-slice dance is gone.
}

/**
 * Expand `$skill` / `@agent` mentions while masking RETIRED
 * `[image #N]` attachment markers so their `#` is never mistaken for a `#` task
 * mention.
 *
 * ONLY THE RETIRED SPELLING NEEDS THE MASK. The marker `imageMarker()` writes
 * today is `[image-N]` — no `$`, no `@`, no `#` — so it passes through expansion
 * untouched (measured, not assumed). The mask is here for text written by
 * v0.19.0 and earlier, which still carries `[image #N]`.
 *
 * THE MASK STILL EARNS ITS PLACE even though the Task board is gone. `#` no longer
 * expands as a task mention, so `[image #N]` can no longer be eaten by the task
 * arm — but `#` DID fall through to the skills arm, and an unmasked `[image #N]`
 * would put a `#N` token in front of the skill resolver. The mask is cheaper than
 * reasoning about which arm a future `#` change lands on, and it costs one pass
 * over text that is already in memory.
 */
export async function expandDraftMentions({
  rawText,
  skills,
  agents,
}: ExpandDraftMentionsArgs): Promise<string> {
  const marks: string[] = [];
  const masked = rawText.replace(/\[image #(\d+)\]/g, (marker) => {
    marks.push(marker);
    return "\uE000";
  });
  if (marks.length > 0 && rawText.includes("\uE000")) {
    return rawText;
  }
  const expanded = expandMentions(masked, { skills, agents });
  let markIndex = 0;
  return expanded.replace(/\uE000/g, () =>
    markIndex < marks.length ? marks[markIndex++] : "\uE000",
  );
}
