import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  attachTaskBlock,
  buildResendText,
  extractEditableUserText,
  extractTrailingTaskBlock,
  sliceMessagesBeforeUser,
  trailingUserCountFor,
  type UserMessage,
} from "./transcriptRewind";
import { rewindTranscriptToUserMessage } from "../store/transcriptRewind";
import type { Message } from "./sessionTypes";
import { expandSkillMentions, expandMentions } from "./skills";
import { taskBlock } from "./taskPrompt";
import type { TaskRow } from "./tauri";
import { rewindSession } from "./tauri";
import { useSessions } from "../store/sessions";
import { useMailAi } from "../store/mailAi";
import { resetStores } from "../test/resetStores";

vi.mock("./tauri", async () => {
  const actual = await vi.importActual<Record<string, unknown>>("./tauri");
  return {
    ...actual,
    rewindSession: vi.fn().mockResolvedValue(undefined),
  };
});

const u = (text: string, at: number): UserMessage => ({ kind: "user", text, at });
const a = (id: string, text: string, at: number): Message => ({
  kind: "agent-text",
  messageId: id,
  text,
  at,
});

describe("transcriptRewind", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetStores();
  });

  it("computes trailingUserCount from the end regardless of interleaved assistant rows", () => {
    const u1 = u("first", 1);
    const u2 = u("second", 3);
    const u3 = u("third", 5);
    const list: Message[] = [u1, a("a1", "r1", 2), u2, a("a2", "r2", 4), u3, a("a3", "r3", 6)];

    expect(trailingUserCountFor(list, u3)).toBe(1);
    expect(trailingUserCountFor(list, u2)).toBe(2);
    expect(trailingUserCountFor(list, u1)).toBe(3);
    expect(trailingUserCountFor(list, u("missing", 99))).toBeNull();
  });

  it("extracts clean user-authored text without expanded mention XML blocks", () => {
    const expanded = expandSkillMentions("fix $debug", [
      {
        name: "debug",
        description: "Debug",
        path: "/s/.agents/skills/debug/SKILL.md",
        dir: "/s/.agents/skills/debug",
        scope: "space",
        body: "Step 1",
        disableModelInvocation: false,
        shadowed: [],
      },
    ]);
    expect(extractEditableUserText(expanded)).toBe("fix $debug");
    expect(extractEditableUserText("plain prompt")).toBe("plain prompt");
  });

  it("slices messages strictly before the target user message", () => {
    const u1 = u("first", 1);
    const u2 = u("second", 3);
    const list: Message[] = [u1, a("a1", "r1", 2), u2, a("a2", "r2", 4)];
    expect(sliceMessagesBeforeUser(list, u2)).toEqual([u1, a("a1", "r1", 2)]);
    expect(sliceMessagesBeforeUser(list, u1)).toEqual([]);
  });

  // ── Finding 2: Resend / Edit must keep the `<task>` launch block ───────────

  const card: TaskRow = {
    id: "t-42",
    title: "Ship the rewind fix",
    body: "Walk the transcript.\nKeep the block intact.",
    stageSlug: "implement",
  } as unknown as TaskRow;
  const taskText = taskBlock(card, ["research", "plan"]);

  it("extractTrailingTaskBlock returns the verbatim <task> block, or null when absent", () => {
    expect(extractTrailingTaskBlock(`Let's work on Implement.\n\n${taskText}`)).toBe(taskText);
    expect(extractTrailingTaskBlock("plain prompt")).toBeNull();
    // A task-looking tag that is not a valid trailing block degrades to null (no loss).
    expect(extractTrailingTaskBlock("<task id=\"x\">loose</task> trailing prose")).toBeNull();
  });

  it("buildResendText keeps the <task> block verbatim after the stripped prose", () => {
    const expanded = expandSkillMentions("fix $debug", [
      {
        name: "debug",
        description: "Debug",
        path: "/s/.agents/skills/debug/SKILL.md",
        dir: "/s/.agents/skills/debug",
        scope: "space",
        body: "Step 1",
        disableModelInvocation: false,
        shadowed: [],
      },
    ]);
    const raw = `${expanded}\n\n${taskText}`;
    expect(buildResendText(raw)).toBe(`fix $debug\n\n${taskText}`);
  });

  it("buildResendText returns the bare <task> block when the message has no prose", () => {
    expect(buildResendText(taskText)).toBe(taskText);
  });

  it("buildResendText leaves a plain prompt with no blocks unchanged", () => {
    expect(buildResendText("plain prompt")).toBe("plain prompt");
  });

  it("buildResendText round-trips through expandMentions without re-expanding a $token inside the task title", () => {
    // A Task title is free text: a `$deploy` inside it must NOT expand on resend.
    const hostile = taskBlock({ ...card, title: "Run $deploy now" } as TaskRow, []);
    const resend = buildResendText(`fix $debug\n\n${hostile}`);
    const expanded = expandMentions(resend.replace(hostile, ""), {
      skills: [
        {
          name: "deploy",
          description: "Deploy",
          path: "/s/.agents/skills/deploy/SKILL.md",
          dir: "/s/.agents/skills/deploy",
          scope: "space",
          body: "Deploy body",
          disableModelInvocation: false,
          shadowed: [],
        },
      ],
      agents: [],
      // `tasks` REPLACES the retired `mcpServers` field (ADR 0137): `#` names a
      // Task card now, and `MentionCatalogs` REQUIRES it, so an empty catalog is
      // `tasks: []`. Written here rather than left out because the interface has no
      // `default` on the switch — the no-silent-green rule
      // `MentionCatalogs.tasks`'s doc states.
    });
    expect(expanded).not.toContain('<skill name="deploy"');
    expect(resend.endsWith(hostile)).toBe(true);
  });

  it("attachTaskBlock joins non-empty prose and the block with a blank line, or returns whichever is non-empty", () => {
    expect(attachTaskBlock("edited prose", taskText)).toBe(`edited prose\n\n${taskText}`);
    expect(attachTaskBlock("", taskText)).toBe(taskText);
    expect(attachTaskBlock("edited prose", null)).toBe("edited prose");
    expect(attachTaskBlock("   ", null)).toBe("   ");
  });


  it("invokes rewindSession IPC and trims useSessions messages + stopReasons", async () => {
    const u1 = u("first", 1);
    const u2 = u("second", 3);
    const list: Message[] = [u1, a("a1", "r1", 2), u2, a("a2", "r2", 4)];
    useSessions.setState({
      messages: { s1: list },
      stopReasons: { s1: "max_tokens" },
    });

    const result = await rewindTranscriptToUserMessage("s1", list, u2);
    expect(rewindSession).toHaveBeenCalledWith("s1", 1);
    expect(result).toEqual({
      rawText: "second",
      editableText: "second",
      resendText: "second",
      taskBlockRaw: null,
      images: undefined,
    });
    expect(useSessions.getState().messages["s1"]).toEqual([u1, a("a1", "r1", 2)]);
    expect(useSessions.getState().stopReasons["s1"]).toBeUndefined();
  });

  it("returns the <task> block separately so Resend and Edit can each keep it", async () => {
    const u1 = u("first", 1);
    const card = {
      id: "t-7",
      title: "Ship it",
      body: "Do the thing.",
      stageSlug: "implement",
    } as unknown as TaskRow;
    const block = taskBlock(card, []);
    const u2 = u(`Let's work on Implement.\n\n${block}`, 3);
    const list: Message[] = [u1, a("a1", "r1", 2), u2];
    useSessions.setState({ messages: { s1: list } });

    const result = await rewindTranscriptToUserMessage("s1", list, u2);
    expect(result?.taskBlockRaw).toBe(block);
    expect(result?.editableText).toBe("Let's work on Implement.");
    expect(result?.resendText).toBe(`Let's work on Implement.\n\n${block}`);
  });

  it("trims the Mail AI tenant's resumedHistory alongside the live messages", async () => {
    // THE TENANT THAT SURVIVED. This file used to hold three tenant cases — the
    // Spaces workspace (`useChat`), the Task Assistant (`useTaskAssistant`) and
    // Mail — because `rewindTranscriptToUserMessage` trimmed `resumedHistory` in
    // all three stores. The first two went with the modes they served; Mail is
    // what is left, and a rewind that left a stale entry behind would resurrect
    // the messages the rewind just removed.
    //
    // The Mail tenant is `useMailAi`, and its `resumedHistory` is keyed by
    // SESSION id, so the seed below uses the session the rewind is aimed at.
    const mailList = [u("first", 1), u("second", 3)];
    useMailAi.setState({ resumedHistory: { "m1": mailList } });
    useSessions.setState({ messages: { m1: mailList } });

    const result = await rewindTranscriptToUserMessage("m1", mailList, mailList[1]!);
    expect(result).not.toBeNull();
    // The TARGET MESSAGE ITSELF is gone with everything after it:
    // `trimResumedMap` returns `existing.slice(0, idx)`, so a target at index 1
    // leaves the ONE message before it. The key survives (a trimmed list is not an
    // absent entry) — which is the distinction this pin exists to make: an
    // implementation that deleted the key wholesale would pass an
    // `toBeUndefined()` assertion and be wrong about the first message.
    expect(useMailAi.getState().resumedHistory["m1"]).toEqual([mailList[0]]);
  });
});
