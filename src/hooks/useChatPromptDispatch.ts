import { useState } from "react";
import type { RefObject } from "react";
import { sendPrompt, compactSession, type StopReason } from "../lib/tauri";
import { describeIpcError } from "../lib/ipcError";
import { parseComposerCommand } from "../lib/composerCommands";
import { expandMentions } from "../lib/skills";
import { splitTaskBlock } from "../lib/taskPrompt";
import {
  attachTaskBlock,
  extractTrailingTaskBlock,
} from "../lib/transcriptRewind";
import {
  agentSupportsImages,
  draftIsMarkerOnly,
  readAttachmentAsBase64,
  type ChatComposerAttachment,
  type ImageRef,
} from "../lib/chatAttachments";
import { useSessions } from "../store/sessions";
import { useQueuedPrompts } from "../store/queuedPrompts";
import {
  MARKER_ONLY_REFUSED_AGENT_CAPABILITY,
  MARKER_ONLY_REFUSED_NOTHING_STAGED,
} from "../components/IpcErrorLine";
import type { MarkerSpan } from "../lib/draftMarkerLedger";
import type {
  AgentDefinitionDto,
  SkillInfo,
} from "../lib/tauri";

/**
 * The composer's **Prompt dispatch** (issue #135 §2): `sendText` (the shared send
 * tail), `send` (the typed-prompt dispatch — the ADR 0069 queue fork, the ADR 0044
 * `/compact` interception and the double-send guard) and `resume` — all MOVED
 * VERBATIM out of `ChatStream.tsx`, comments and load-bearing order included.
 * Nothing here is improved: the order inside `send` IS the feature (the locked
 * fork sits BEFORE the double-send claim and before the `try`; the `/compact`
 * consumption sits INSIDE the `try` and BEFORE the auto-resume), and every
 * placement comment that records why moved with its code.
 *
 * WHAT THE HOOK OWNS: one state cell, `resuming` — `resume`'s own re-entrancy
 * flag, whose only readers are inside `resume` (verified: `resuming` appeared in
 * `ChatStream.tsx` solely as its declaration and inside `resume`, with no JSX
 * consumer). It owns NO draft, NO error line, NO attachment state: `send` writes
 * the draft through the caller's `setDraft`, lands errors through the caller's
 * `setError`, and reaches the attachment lifecycle through the
 * `useChatAttachments` boundary functions it RECEIVES (`clearStaged`,
 * `moveOutForSend`, `restoreHeldForSend`, `releaseHeldForSend`) — `useMentionPicker`'s
 * "the hook never owns the draft" is the precedent, and wave 2 already moved the
 * held-for-send map into that hook.
 *
 * THE ONE double-send **Set**: `sendingSessionsRef` is an ARGUMENT, created by
 * `ChatStream` and handed to this hook AND to `usePromptQueueFlusher`. A second
 * `Set` anywhere would defeat the guard — a manual send in flight would not be
 * visible to the **Flush**'s check-and-add — so neither hook may create one. The
 * failure mode of getting this wrong is a session stranded in the **Set**: "the
 * composer would look alive and never fire".
 *
 * EQUIVALENCE SUBSTITUTIONS (the ONLY textual changes to the moved bodies; each
 * is observationally identical because every entry point runs from an event
 * handler — i.e. AFTER the render-phase ref re-syncs `draftRef.current = draft`
 * and `activeSessionIdRef.current = activeSessionId`, so at call time the ref
 * holds exactly what the matching render's closure held):
 *  1. `send`'s `const targetSessionId = activeSessionId;` → the live ref read.
 *     The post-await switch is still guarded by the SEPARATE
 *     `activeSessionIdRef.current !== targetSessionId` check (unchanged).
 *  2. `send`'s `const rawText = draft.trim();` → the live `draftRef` read. The
 *     stale-draft guard that later compares `draftRef.current.trim() !== rawText`
 *     is unchanged — it still reads the LIVE ref after the awaits.
 *  3. `hasImages`'s initial value is the ARG (the component's const); the
 *     resume-arm re-derivation rebinds this hook's LOCAL `let`, reading
 *     `attachments.length` from the ARG snapshot — identical to the closure read,
 *     including the pre-window "drop during the resume await is not seen" semantics.
 *  4. `resume`'s `if (!activeSessionId || resuming)` → the live ref read (same
 *     reasoning as 1; `resume` is only ever called from `send`).
 *  5. The RENDER-SNAPSHOT reads inside `send` (`attachments.length` at the
 *     re-derive, `attachments.map` in the FileReader block) use the `attachments`
 *     ARG; the LIVE reads (`attachmentsRef.current` at the fork's `const moved`,
 *     and at the `liveIds` reconcile) use the `attachmentsRef` arg. The two are
 *     deliberately NOT collapsed — the original read the ref for the move and the
 *     reconcile, and the snapshot for the payload build.
 */

/** The reconciled attachment payload `sendText` takes (id-bearing, unlike the
 * `ImageRef` that goes on the wire). Exported because Task 5's Flush builds one. */
export type SendTextImages = {
  id: string;
  name: string;
  mimeType: string;
  sizeBytes: number;
  data: string;
}[];

export interface UseChatPromptDispatchArgs {
  // Component setters — the hook owns NEITHER cell (the same split as
  // `useChatAttachments`: "the hook owns none of them").
  setDraft: (value: string) => void;
  setError: (value: string | null) => void;
  // Live refs — handled in, exactly as `send` reads them today.
  draftRef: RefObject<string>;
  activeSessionIdRef: RefObject<string | null>;
  /** THE ONE double-send **Set** — created by `ChatStream`, handed to BOTH hooks.
   * Never create a second one anywhere (see the header). */
  sendingSessionsRef: RefObject<Set<string>>;
  // Render values, captured per render exactly as `send`'s closure captured them.
  composerLocked: boolean;
  isLive: boolean;
  canResume: boolean;
  /** The component's `hasImages` derivation (the render's value; the resume arm
   * re-derives a LOCAL copy inside `send`). */
  hasImages: boolean;
  /** The RENDER-SNAPSHOT staged list (payload build), distinct from the LIVE
   * `attachmentsRef` reads (the move + the reconcile) — see substitution 5. */
  attachments: ChatComposerAttachment[];
  attachmentsRef: RefObject<ChatComposerAttachment[]>;
  // The Mention catalogs — `sendText` expands against THESE (the
  // catalog of THAT moment; ADR 0069 stores the RAW draft for exactly this).
  skills: SkillInfo[];
  agents: AgentDefinitionDto[];
  // THREE arguments went with the Task board: `tasks` (the card catalog the
  // `#` prefix expands against), `catalogIsCold` and `ensureTaskCatalog` — the
  // synchronous cold-slice gate and the on-demand board read that only existed so
  // a send whose text named a card the CURRENT catalog did not know could still
  // expand it. `#` now falls through to the skills arm (see `lib/skills`'s
  // `#`-arm comment), so a send needs no catalog the composer did not already
  // hold, and with no await in the path the stale-draft window those two closed
  // cannot open. ADR 0069's raw-draft rule is untouched by this: it is about
  // WHEN the draft is read, and that timing has not moved.
  // The `useChatAttachments` boundary — RECEIVED, never re-owned.
  moveOutForSend: (targetSessionId: string, sentIds: Set<string>) => void;
  restoreHeldForSend: (
    targetSessionId: string,
    errorMsg: string,
    setError: (value: string | null) => void,
    setDraft: (value: string) => void,
  ) => void;
  releaseHeldForSend: (targetSessionId: string) => void;
  clearStaged: () => void;
  /**
   * The composer's marker LEDGER, read at the queue fork (card #102) and handed
   * to the entry as `markerSpans`. A FUNCTION and not a value, for the same reason
   * `attachmentsRef` is a ref: the fork runs from an event handler, so it must see
   * the spans as they are NOW and not as of the last render — a second paste
   * between renders would otherwise enqueue a stale ledger.
   *
   * OPTIONAL: a caller with no ledger to give (a test harness, a future surface
   * with no staging) simply omits it, and the queued row then degrades to "rewrite
   * nothing" — the safe side, see `QueuedPrompt.markerSpans`.
   */
  readMarkerSpans?: () => readonly MarkerSpan[];
  /**
   * The `<task>` block a rewind held back on Edit (Greptile #255 P1). Read-only
   * here: `send()` re-attaches it to the prose it sends and consumes it ONLY once
   * the send has committed, so every early return (a stale draft, a failed read,
   * a queued or compacted prompt) leaves it in place for the next submit. The
   * `sessionId` is checked against the send's target, so a block can never leak
   * across sessions.
   */
  pendingTaskBlock?: { sessionId: string; rawBlock: string } | null;
  /** Called once the send that carried `pendingTaskBlock` has committed (the
   * user row was written), so the block is spent. */
  consumeTaskBlock?: () => void;
}

export interface UseChatPromptDispatchResult {
  sendText: (
    sessionId: string,
    rawText: string,
    images: SendTextImages | undefined,
    onCommitted: (sentIds: Set<string>) => void,
  ) => Promise<StopReason | null>;
  send: () => Promise<void>;
}

/**
 * `resume` is deliberately NOT part of the result: it moved in as a private
 * closure used by `send`'s `!isLive` arm. `ChatStream` never destructures a
 * `resume` handle, and `noUnusedLocals` would reject the binding — the wave-2
 * precedent is `stageFiles`, returned by `useChatAttachments` but not
 * destructured because its consumers moved with it.
 */
export function useChatPromptDispatch(
  args: UseChatPromptDispatchArgs,
): UseChatPromptDispatchResult {
  const {
    setDraft,
    setError,
    draftRef,
    activeSessionIdRef,
    sendingSessionsRef,
    composerLocked,
    isLive,
    canResume,
    hasImages: hasImagesArg,
    attachments,
    attachmentsRef,
    skills,
    agents,
    moveOutForSend,
    restoreHeldForSend,
    releaseHeldForSend,
    clearStaged,
    readMarkerSpans,
    pendingTaskBlock,
    consumeTaskBlock,
  } = args;
  // The re-entrancy flag for `resume` — the ONE cell this hook owns (see header).
  const [resuming, setResuming] = useState(false);
  const addUserMessage = useSessions((s) => s.addUserMessage);
  // A Client-authored transcript line — the `/compact` no-op's only feedback
  // (ADR 0044). Pulled the same way every other store action is pulled here.
  const addSystemLine = useSessions((s) => s.addSystemLine);
  const beginTurn = useSessions((s) => s.beginTurn);
  const turnCompleted = useSessions((s) => s.turnCompleted);
  const resumeSession = useSessions((s) => s.resumeSession);
  // `hasImages`: a staged attachment AND the capability — the last line of the
  // fail-closed defense. The component derives the render's value (its comment
  // block travels with the derivation); `let` because the resume arm below
  // RE-DERIVES it — the FRESH agent's capabilities (not the saved ones) decide
  // whether images ship.
  let hasImages = hasImagesArg;

  /**
   * WHICH of the two causes `!hasImages` is standing for, as the refusal line.
   *
   * THIS SITE KNOWS BOTH, and it is the only one of the four that does: the
   * capability behind `hasImages` is in hand here — `hasImagesArg` comes from
   * `useChatSessionDerivations.imageCapable` = `agentSupportsImages(...)`, and
   * the resume arm below RE-DERIVES `hasImages` from the FRESH agent before it
   * reaches its own guard. So the line is chosen from state rather than hedged
   * over both causes:
   *   - `hasImages === false` because the AGENT lacks `promptCapabilities.image`
   *     → (a), and no attachment would help;
   *   - `hasImages === false` with a capability that DOES advertise images →
   *     the attachments are simply empty, which is (b), and attaching IS the fix.
   *
   * THE CAPABILITY IS READ OFF THE LIVE SESSION ROW, and that is deliberate rather
   * than convenient: the resume arm reassigns `hasImages` from `fresh` but cannot
   * reassign a separate capability flag without a second piece of state to keep in
   * step with it, and a stale flag is exactly the wrong-line bug this split exists
   * to end. The store read is fresh at every call because the resume's
   * `resumeSession` upsert has already landed by the time its guard runs.
   *
   * THE TEST IS `agentSupportsImages(session?.capabilities)` — the same one
   * `useChatSessionDerivations` makes, spelled through the live row rather than
   * through a second flag to keep in step with `hasImages`. `undefined`
   * capabilities fail CLOSED to (a): the safe default, because it refuses to tell
   * a user "attach one" when the app cannot see an agent that would take it.
   */
  function markerRefusalLine(): string {
    const session = useSessions
      .getState()
      .sessions.find((x) => x.sessionId === activeSessionIdRef.current);
    return agentSupportsImages(session?.capabilities)
      ? MARKER_ONLY_REFUSED_NOTHING_STAGED
      : MARKER_ONLY_REFUSED_AGENT_CAPABILITY;
  }

  /** The shared send tail: expand → normalise → the user row → beginTurn →
   * sendPrompt. `rawText` is the RAW draft and `images` is the CALLER's already
   * reconciled attachment list (id-bearing); the caller owns composer STATE, so
   * this never calls `setDraft` / `setAttachments` and never calls `turnCompleted`.
   *
   * `onCommitted(sentIds)` fires immediately BEFORE `addUserMessage` — that is
   * where `send()`'s `setDraft("")` and its held-attachment move sit today, and
   * `sentIds` is what the move filters on.
   *
   * Resolves `null` for "NOTHING was dispatched — bail silently, do NOT settle":
   * it can only come from the every-attachment-removed-with-no-text arm below,
   * which runs BEFORE `addUserMessage`, so on that path no user row exists,
   * `onCommitted` never fired, `beginTurn` never ran and there is no turn to
   * settle. `null` therefore means the caller's draft was NEVER wiped — which is
   * exactly what today's `return` at `:1074` guarantees, and the reason the draft
   * wipe had to move inside this function. */
  const sendText = async (
    sessionId: string,
    rawText: string,
    images: SendTextImages | undefined,
    onCommitted: (sentIds: Set<string>) => void,
  ): Promise<StopReason | null> => {
    // THE `<task>` BLOCK IS SPLIT OFF BEFORE EXPANSION, and that is a security
    // property, not tidiness (see `lib/taskPrompt.ts`'s `buildLaunchMessage`).
    // A Task title is free text, so a `$token` in it must never expand into a
    // skill block: `expandMentions` appends its blocks at the END of the text it
    // is given, which would also put a skill block after the task block. So the
    // trailing block is lifted out, only the prose is expanded, and the block is
    // re-attached verbatim below. A message with no trailing block is unaffected.
    const taskBlockRaw = extractTrailingTaskBlock(rawText);
    const proseRaw =
      taskBlockRaw === null ? rawText : splitTaskBlock(rawText).text;
    // EXPANSION: expand `$` / `@` / `#` mentions into their block forms
    // BEFORE both `addUserMessage` and `sendPrompt` (the REFINEMENT — the
    // live bubble, the persisted record, and the agent's input must all
    // carry the SAME text, so the content-based dedupe key in
    // `mergeDedupeKey` matches across a resume reload). Declared HERE
    // (immediately after the caller's stale-draft guard, BEFORE the images-empty
    // block below which still references `text`) — the placement is
    // load-bearing (a TDZ trap: a later declaration would make the
    // unchanged `if (!text)` a "used before its declaration" error;
    // semantically it's safe — expansion maps `""`→`""`, so `!text` is
    // identical to `!rawText`).
    //
    // THE MASK, and why it is not cosmetic: a RETIRED `[image #3]` marker IS a
    // syntactically valid `#` token, and `#` now HAS an owner — the Task Mention
    // (Task 4) — so an un-masked marker would be a card token the user never
    // typed, expanding into a `<taskmention>` block for whichever card happens to
    // carry that number. The markers are lifted out BEFORE the expansion and put
    // back byte-exact AFTER it, so expansion sees no `#` token from a marker at
    // all, and the marker text is stashed rather than re-derived, so the round
    // trip is exact.
    //
    // THIS NOW PROTECTS LEGACY TEXT ONLY. `imageMarker()` writes `[image-N]` — no
    // `$`, no `@`, no `#` — so it holds nothing this mask exists for and passes
    // through expansion untouched (measured: the pattern below matches nothing in
    // `"look at [image-3] and #t12"`). The mask is still needed because drafts,
    // queued prompts and sent messages written by v0.19.0 and earlier carry
    // `[image #N]`. DO NOT widen this pattern to cover `[image-N]`: there is no
    // `#` to protect, and a wider match would only make the sentinel round trip
    // longer than it has to be. (The mask was written while `#` named nothing, as protection against
    // a future owner; that future arrived and the mask is now load-bearing.)
    //
    // THE SENTINEL IS PASTABLE, and that is what the collision guard below is
    // for. `\uE000` is a Private Use Area codepoint: no keyboard produces it —
    // TRUE — but a PASTE carries arbitrary codepoints, and pasted logs, data
    // dumps and mojibake are exactly where PUA characters live. So the mask is
    // NOT structurally un-obtainable and the round trip is not automatically a
    // bijection: a draft can arrive at the un-mask holding a sentinel that no
    // marker put there. What makes the design safe is the guard, not the
    // choice of codepoint.
    const marks: string[] = [];
    const masked = proseRaw.replace(/\[image #(\d+)\]/g, (marker) => {
      marks.push(marker);
      return "\uE000";
    });
    // A PASTED sentinel sitting in a draft that also has a marker: the un-mask
    // cannot tell the user's stray byte from one of our placeholders, so the
    // round trip could hand a marker's text to the wrong position. Such a
    // draft is pathological (nothing the composer produces writes a PUA
    // character), and the two ways out are not equal: sending the user's own
    // text UNEXPANDED costs one send its `<skill>` / `<agent>` blocks, while
    // continuing would CORRUPT the prompt the model reads. Degrading is the
    // safe side, so that is what this does.
    //
    // A sentinel in a draft with NO marker needs no guard: nothing was masked,
    // so nothing can be mis-restored — the bounded replacer below just lets the
    // user's byte pass through, and expansion runs normally.
    let proseText: string;
    if (marks.length > 0 && proseRaw.includes("\uE000")) {
      proseText = proseRaw;
    } else {
      // THE ON-DEMAND TASK CATALOG. The task catalog is fetched lazily (a `#`
      // token open at the CARET), so a `#` token the user did not type into the
      // composer — a paste, a queued prompt — arrives with an EMPTY or stale task
      const expanded = expandMentions(masked, { skills, agents });
      let markIndex = 0;
      // BOUNDED on purpose, and it is not defensive noise: an unbounded
      // `marks[markIndex++]` returns `undefined` once the stashes run out, and
      // `String.prototype.replace` STRINGIFIES what a replacer returns — so a
      // pasted sentinel would ship the literal word "undefined" to the model in
      // place of the user's character. Returning the sentinel itself keeps the
      // text byte-identical to what the user had.
      proseText = expanded.replace(
        /\uE000/g,
        () => (markIndex < marks.length ? marks[markIndex++] : "\uE000"),
      );
    }
    // The verbatim task block goes back on AFTER expansion, joined the same way
    // `buildLaunchMessage` joins a launch (a blank line), so the sent text is the
    // expanded prose followed by the untouched block.
    const text = attachTaskBlock(proseText, taskBlockRaw);
    // Every staged image was removed during the read (the composer isn't
    // locked until `beginTurn`, so a thumbnail can be removed during the
    // read): with no text there's nothing meaningful left to send; with
    // text, normalize to `undefined` so the 2-arg `sendPrompt` path is taken
    // (an empty `[]` is truthy and would take the 3-arg path, sending an
    // empty images array).
    if (images !== undefined && images.length === 0) {
      // THE ONLY ROUTE TO `null` — and it is narrower than it looks. Simply
      // removing a thumbnail during the read does NOT reach it: `removeAttachment`
      // renumbers the draft, which drops the `[image #N]` marker text, so the
      // CALLER's stale-draft guard (`draftRef.current.trim() !== rawText`)
      // aborts first — the test "an image-only send with the image removed during
      // the read sends nothing" in `ChatStream.test.tsx` documents exactly that
      // (its own comment: "the STALE-DRAFT GUARD ... fires before the
      // images-empty block below, which no longer sees an empty text to
      // reject"). To land here a send must arrive with the reconcile yielding
      // `images === []` AND `text === ""`: stage attachments, delete the
      // `[image #N]` marker text BY HAND so the draft is already empty when the
      // read lands (the stale-draft guard then passes, because empty == empty),
      // and remove every thumbnail during the `FileReader` await.
      //
      // Returning `null` here — and NOT calling `onCommitted` first — is what
      // keeps the user's draft intact: nothing was dispatched, no user row
      // exists, `beginTurn` never ran, so there is no turn to settle and the
      // composer must not be wiped.
      if (!text) return null;
      images = undefined;
    }
    // `sentIds` is derived from what was ACTUALLY sent (the reconciled
    // `images`), not the stale closure list: on success, release/clear ONLY
    // these. Anything staged after the read — e.g. a drop during the
    // FileReader `await`, or attachments staged in ANOTHER session while
    // this turn was running — must survive.
    const sentIds = new Set(images?.map((i) => i.id) ?? []);
    // `ImageRef` has no `id` field — built field-by-field rather than by
    // discarding `id` in a destructure, because `noUnusedLocals` is ON and an
    // underscore does NOT exempt a destructured binding from being "unused".
    const imageRefs: ImageRef[] | undefined = images?.map((i) => ({
      name: i.name,
      mimeType: i.mimeType,
      sizeBytes: i.sizeBytes,
      data: i.data,
    }));
    onCommitted(sentIds);
    addUserMessage(sessionId, text, imageRefs); // EXPANDED
    beginTurn(sessionId);
    // Pass the third arg ONLY when there are images: a text-only send (and
    // an all-images-removed send, normalized above) calls
    // `sendPrompt(id, text)` — the pre-existing 2-arg call the existing tests
    // assert (`toHaveBeenCalledWith("s1", "hello")`; vitest compares arg
    // arrays by length, so an explicit `undefined` third arg would break it).
    const stopReason = imageRefs
      ? await sendPrompt(sessionId, text, imageRefs) // EXPANDED
      : await sendPrompt(sessionId, text); // EXPANDED
    // NOTE: no `turnCompleted` here. The success path releases `heldForSendRef`
    // BEFORE settling and the `catch` settles BEFORE `setError` + the
    // attachment restore (one React 19 batch), so moving the settle in here
    // would invert both orders — each caller owns its own settle.
    return stopReason;
  };
  const send = async () => {
    // EQUIVALENCE SUBSTITUTION (header, note 1): the original read
    // `activeSessionId`; the live ref holds the SAME value the render that
    // produced this click saw, because `send` only runs from an event handler —
    // after the render-phase re-sync. The post-await switch guard below is the
    // SEPARATE `activeSessionIdRef.current !== targetSessionId` check, unchanged.
    const targetSessionId = activeSessionIdRef.current;
    if (!targetSessionId) return;
    // EQUIVALENCE SUBSTITUTION (header, note 2): `draft.trim()` → the live ref
    // (the stale-draft guard further down still reads the LIVE ref, unchanged).
    const rawText = (draftRef.current ?? "").trim();
    // A marker is draft TEXT, so "the user pasted a screenshot and typed
    // nothing" is no longer `rawText === ""` — it reads `[image #1]`. Without
    // `draftIsMarkerOnly`, an image-only send on a session whose capability has
    // regressed would ship the SENTENCE "here is [image #1]" to an agent that
    // receives no image at all, which is worse than the empty prompt this guard
    // exists to block. Real prose is unaffected (still sent text-only).
    //
    // SPLIT (ADR 0069): the emptiness check and the LOCK check are no longer one
    // condition. Empty stays a silent no-op — there is nothing to queue — but a
    // non-empty draft while the composer is locked now has somewhere to go: the
    // **Prompt queue**. The lock itself is unchanged (`composerLocked`, and
    // `ComposerRow`'s `disabled` props): the harness is still one-turn-at-a-time
    // and a queued prompt is NEVER dispatched here — the **Flush** sends it later
    // as an ordinary `send_prompt`.
    //
    // THE MARKER HALF SPEAKS (card #101). The guard is deliberate and fail-closed
    // and stays exactly as narrow as it was — but a NON-EMPTY draft it drops used
    // to vanish with no send, no queue entry and no feedback at all, which is a
    // dead Send button as far as the user can tell. So it now borrows the
    // mechanism the locked fork's `/compact` case two branches down already uses
    // for the same problem: a VISIBLE Client-authored line, and the draft left
    // alone so the same Enter works once the reason is gone. An EMPTY draft still
    // returns above, silently — there is nothing to explain.
    //
    // THE TWO `return`s ARE NOT REORDERABLE. Both sit ABOVE the fork, so neither
    // can queue; splitting them is what lets the emptiness arm stay silent while
    // the marker arm speaks, and merging them back into one condition would put
    // the silence back.
    if (!hasImages && rawText === "") return;
    if (!hasImages && draftIsMarkerOnly(rawText)) {
      addSystemLine(targetSessionId, markerRefusalLine());
      return;
    }
    // ── The fork. It sits BEFORE `sendingSessionsRef` and before the `try`, so a
    // queueing press never occupies the double-send slot (and, because it returns
    // ahead of the `try`, it must not rely on the `finally` for cleanup — and it
    // needs none: `setDraft` and the hook's non-revoking `clearStaged()` are its
    // only effects).
    if (composerLocked) {
      // A **Composer command** is NEVER queued, and the two contracts are why:
      // ADR 0044's defining act is that `/compact` is CONSUMED (nothing sent, no
      // user row), while a queue entry's whole contract is "becomes an ordinary
      // `send_prompt`". Queuing it would deliver the literal text `/compact` to
      // the model. It gets a VISIBLE line instead of today's dead key — and the
      // draft is left alone, so the same Enter works once the turn ends.
      const command = parseComposerCommand(rawText);
      if (command) {
        addSystemLine(
          targetSessionId,
          `/${command.name} runs when this turn ends — try again then.`,
        );
        return;
      }
      // The URLs MOVE with the text: never revoke here, or the queue row's
      // preview and the later send both lose the file. The `[image #N]` markers
      // travel UNTOUCHED for the same reason-in-reverse: the numbering is
      // per-message, message-ness is preserved by the move, so there is nothing
      // to renumber. Nor is the text expanded — ADR 0069 stores the RAW draft so
      // expansion runs at send, against the catalog of THAT moment.
      const moved = attachmentsRef.current;
      clearStaged(); // ref + state emptied; the URLs MOVE with the text (no revoke)
      // The Edit-held `<task>` block (see `pendingTaskBlock`) travels WITH the queued
      // text. The entry is the record of what will be sent, so the block is folded
      // into it here, and the held copy is spent at this point: it has left the
      // composer's hands for the queue. Without this, the block stays armed and the
      // next unrelated prompt the user sends picks it up. `sendText` lifts the
      // trailing block off before expansion at Flush, so it still reaches the wire
      // verbatim and is never expanded.
      const heldBlock =
        pendingTaskBlock && pendingTaskBlock.sessionId === targetSessionId
          ? pendingTaskBlock.rawBlock
          : null;
      useQueuedPrompts.getState().enqueue(targetSessionId, {
        id: crypto.randomUUID(),
        text: heldBlock !== null ? attachTaskBlock(rawText, heldBlock) : rawText,
        attachments: moved,
        // THE MARKER LEDGER TRAVELS WITH THE TEXT (card #102). The spans exist at
        // THIS moment and were being dropped here, which left the queued row's
        // thumbnail ✕ with only the whole-draft regex to rewrite with — one that
        // deletes or decrements every `image-<N>` above the removed position,
        // prose included, and whose output the **Flush** then sends verbatim. See
        // `QueuedPrompt.markerSpans` for the field's contract and its degrade.
        //
        // THE OFFSETS ARE RECORDED AGAINST THE UNTRIMMED DRAFT, and the entry does
        // NOT store that text — which is why the claim this comment used to make
        // ("valid against `rawText`") was FALSE and is replaced here rather than
        // kept. `recordBatch` is handed the caret position inside
        // `draftRef.current`, and `useChatAttachments.removeAttachment` splices
        // against `draftRef.current` too, so a span's offsets name positions in the
        // draft AS THE USER TYPED IT; this hook's `rawText` is that draft `.trim()`ed,
        // and the entry stores `rawText`. With a leading or trailing blank the two
        // strings differ by that blank, so `reconcile`'s case 1 (the identity test at
        // the span's own offsets) usually FAILS on the entry's text and case 2
        // re-anchors instead — onto the unique bounded marker of the same number,
        // which is the same marker.
        //
        // THE RESULT IS STILL CORRECT, and that is the reason this is safe rather
        // than an argument about offsets lining up: `reconcile` never trusts an
        // offset it cannot verify. A span whose number resolves re-anchors onto the
        // one bounded hit, and a span whose number does not resolve is DROPPED (see
        // `lib/draftMarkerLedger.ts`'s RULE 5); `lib/queuedPromptMarkers.ts` splices
        // only what came back. A wrong-by-one offset therefore costs a re-anchor, not
        // a corrupted prompt.
        //
        // With a held `<task>` block the block is appended PAST every span, so no
        // offset moves and the same two cases apply. (A held block is lifted off
        // before expansion at Flush and re-attached verbatim, so it never lands
        // inside a marker.)
        markerSpans: readMarkerSpans ? readMarkerSpans().slice() : [],
        state: "queued",
      });
      if (heldBlock !== null) consumeTaskBlock?.();
      setDraft("");
      return;
    }
    if (sendingSessionsRef.current.has(targetSessionId)) return; // guard: see the ref's comment above
    sendingSessionsRef.current.add(targetSessionId);
    try {
      setError(null);
      // ── A **Composer command** is consumed HERE and goes no further (ADR
      // 0044): no `addUserMessage`, no `beginTurn`, no `sendPrompt`, no
      // `turnCompleted`. ADR 0031's byte-identity contract is deliberately
      // narrower than "nothing in the draft is rewritten" — it governs text that
      // IS SENT, and this sends nothing.
      //
      // TWO PLACEMENT RULES, both load-bearing:
      //  • INSIDE the `try`, not before it. `send()` ends in a
      //    `finally { sendingSessionsRef.current.delete(targetSessionId) }`, so an early `return` above
      //    the `try` would leave the session stuck in the set and silently break EVERY
      //    later send — the composer would look alive and never fire.
      //  • BEFORE the `if (!isLive)` auto-resume block below. A command that
      //    fell through it would RESUME a stored session purely to compact it —
      //    the exact flow ADR 0044 rejects — and would then make
      //    `compact_session` report the session LIVE, so the non-live answer
      //    below could never happen. The order is the feature.
      // Because it also precedes the FileReader block, staged attachments are
      // left staged and unsent: a Composer command is not a prompt.
      const command = parseComposerCommand(rawText);
      if (command) {
        setDraft("");
        if (command.name === "compact") {
          // `args` are the user's extra summary instructions; an argument-less
          // `/compact` is `null`, NOT `""` (see `compactSession`). `false` is the
          // not-live answer, not an error, and this line is its only feedback —
          // a silent no-op would look like a dead button.
          const live = await compactSession(
            targetSessionId,
            command.args || null,
          );
          if (!live) {
            addSystemLine(
              targetSessionId,
              "Nothing to compact — this session is not open.",
            );
          }
        }
        return;
      }
      // Auto-resume a stored (non-live) session before sending. A non-resumable
      // stored session can't be sent to; a failed resume aborts (error already set).
      if (!isLive) {
        if (!canResume) return;
        if (!(await resume())) return;
        // The resume reconnected to a FRESH agent: the SAVED capabilities
        // that gated `hasImages` above are stale. Re-derive from the live
        // session's capabilities (the store's `resumeSession` just upserted
        // the resume result): if the fresh agent doesn't advertise
        // `promptCapabilities.image`, proceed text-only (the same
        // fail-closed treatment — an image-ONLY send is blocked, a text
        // send simply doesn't attach the staged images); if it DOES
        // advertise images, include them.
        const fresh = useSessions
          .getState()
          .sessions.find((x) => x.sessionId === targetSessionId);
        hasImages =
          attachments.length > 0 && agentSupportsImages(fresh?.capabilities);
        // A marker is draft TEXT, so `rawText === ""` alone no longer describes
        // "the user attached a screenshot and typed nothing" — the draft now
        // reads `[image #1]`. Without this, a staged image plus a fresh agent
        // that cannot take images would send the sentence "look at [image #1]"
        // to a model that receives NO image, which is worse than the empty
        // prompt this guard exists to block. So "nothing but markers" counts as
        // no prose: the same fail-closed posture, unchanged for real text.
        //
        // AND IT SPEAKS (card #101), same line as the guard above and for the
        // same reason: this arm runs INSIDE the `try`, so the refusal lands after
        // `setError(null)` and the `finally` below still releases the
        // double-send slot. The draft is left alone.
        if (!hasImages && rawText === "") return;
        if (!hasImages && draftIsMarkerOnly(rawText)) {
          addSystemLine(targetSessionId, markerRefusalLine());
          return;
        }
      }
      let images: SendTextImages | undefined;
      if (hasImages) {
        try {
          const read = await Promise.all(
            attachments.map(async (att) => ({
              id: att.id,
              name: att.filename,
              mimeType: att.mimeType,
              sizeBytes: att.sizeBytes,
              data: await readAttachmentAsBase64(att),
            })),
          );
          // Reconcile against the LIVE list: the composer isn't locked until
          // beginTurn, so a thumbnail removed during the read must not be sent.
          const liveIds = new Set(attachmentsRef.current.map((a) => a.id));
          images = read.filter((i) => liveIds.has(i.id));
        } catch {
          if (activeSessionIdRef.current === targetSessionId) {
            setError("Failed to read an attached image");
          }
          return; // attachments stay staged; `sendingSessionsRef` resets in `finally`
        }
      }
      // Session switched during the read (the composer isn't locked until
      // beginTurn): the closure's `activeSessionId` is stale — abort without
      // sending, without wiping the draft, without completing a turn.
      if (activeSessionIdRef.current !== targetSessionId) return;
      // Draft edited during the read (the composer isn't locked until
      // `beginTurn`): sending the stale text and wiping the new draft is a
      // silent data loss — abort without sending, without wiping the draft,
      // without completing a turn (the user simply sends again). The guard
      // compares the RAW text (expansion is re-derived from the FRESH draft
      // below, so comparing expanded texts would be wrong).
      if (draftRef.current.trim() !== rawText) return;
      // The send tail — expansion, the images-empty normalisation, the user
      // row, `beginTurn`, `sendPrompt` — now lives in `sendText` so the prompt
      // queue's Flush runs the SAME code a typed prompt does (a queued Mention
      // must never expand differently from a typed one). `images` is passed
      // RECONCILED (the `liveIds` filter above already ran) because `sendText`
      // derives `sentIds` from what is actually going on the wire.
      //
      // `onCommitted` is where `setDraft("")` and the held-attachment move used
      // to sit, merged into ONE callback: today the held block ran three
      // statements after `setDraft("")` with **no `await` between them**, and
      // both are synchronous ref/state writes that React 19 batches into the
      // same commit — so firing them together at `setDraft`'s old position is
      // observationally identical, not a reordering a user or a test can see.
      // The Edit-held `<task>` block (see `pendingTaskBlock`): attached to the text
      // `sendText` receives, so the block reaches the wire verbatim (`sendText`
      // lifts a trailing block off before expansion). It is attached only when it
      // belongs to THIS session, and it is consumed inside `onCommitted`, which runs
      // right before the user row is written — the first point where the send is
      // committed. A send that returns before that point never spends it.
      const heldBlock =
        pendingTaskBlock && pendingTaskBlock.sessionId === targetSessionId
          ? pendingTaskBlock.rawBlock
          : null;
      const stopReason = await sendText(
        targetSessionId,
        heldBlock !== null ? attachTaskBlock(rawText, heldBlock) : rawText,
        images,
        (sentIds) => {
          setDraft("");
          if (heldBlock !== null) consumeTaskBlock?.();
          // The staged `File`/object-URL pair has NO remaining job once the
          // base64 copies are on the user message: hold exactly the sent
          // attachments OUT of `attachments` so their thumbnails leave the
          // composer NOW instead of sitting there for the whole turn. They are
          // held, not released — the `catch` below puts them back on a failed
          // send, and the success path releases them when the turn settles.
          // `activeSessionIdRef` guard: a send whose session was switched away
          // during the read never touches the (now other session's) composer state.
          if (sentIds.size > 0 && activeSessionIdRef.current === targetSessionId) {
            moveOutForSend(targetSessionId, sentIds);
          }
        },
      );
      // NOTHING was dispatched (every attachment removed with no text): bail
      // silently, do NOT settle — no user row exists and `beginTurn` never ran.
      // This `return` sits AFTER the `sendText` await and so still runs the
      // `finally` below, releasing the double-send slot — exactly what today's
      // in-line `return` did.
      if (stopReason === null) return;
      // Success: the turn settled, so the held attachments have no job left —
      // release them for good and drop the map entry. Released from the HELD
      // list (they left `attachments` at send), NOT by re-filtering the staged
      // list by `sentIds`. The state is untouched here: the composer is
      // already clean, so only the `activeSessionIdRef`-guarded map entry has
      // to go (the held objects are released either way — a revoked URL is not
      // session-scoped).
      releaseHeldForSend(targetSessionId);
      turnCompleted(targetSessionId, stopReason);
    } catch (err) {
      turnCompleted(targetSessionId, "end_turn");
      // Tauri IPC rejections are strings OR plain objects (`{kind, message}`) —
      // `src/lib/ipcError.ts` is the one renderer for both shapes.
      const msg = describeIpcError(err);
      // The failed-send attachment restore — the whole block (the held list
      // merged back IN FRONT of whatever was staged during the turn, the
      // `MAX_CHAT_ATTACHMENTS` ceiling with the overflow released, the draft's
      // marker shift by the number ACTUALLY restored, the map delete, and the
      // error line) lives in `useChatAttachments.restoreHeldForSend`, whose
      // comment block records the contract. It is ONE synchronous call, so the
      // restore and the error line land in the same React 19 batch exactly as
      // when the block was inline (the pinned reason the error-line test is not
      // flaky), and the hook re-checks
      // `activeSessionIdRef.current === targetSessionId` for BOTH the restore
      // and the error line while ALWAYS running the map delete — so a session
      // switched away mid-send still restores nothing and shows no error, and
      // the delete stays a no-op once the session-switch effect released the
      // entry. `turnCompleted` above still settles the turn FIRST: each caller
      // owns its own settle.
      restoreHeldForSend(targetSessionId, msg, setError, setDraft);
    } finally {
      sendingSessionsRef.current.delete(targetSessionId);
    }
  };

  const resume = async (): Promise<boolean> => {
    // EQUIVALENCE SUBSTITUTION (header, note 4): `!activeSessionId` → the live
    // ref (same reasoning as note 1 — `resume` is only ever called from `send`,
    // which runs from an event handler after the render-phase re-sync).
    if (!activeSessionIdRef.current || resuming) return false;
    setResuming(true);
    setError(null);
    try {
      await resumeSession(activeSessionIdRef.current);
    } catch (err) {
      setError(describeIpcError(err));
      return false;
    } finally {
      setResuming(false);
    }
    return true;
  };

  return { sendText, send };
}
