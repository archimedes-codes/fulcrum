import { unescapeAttr } from "./taskPrompt";
import type { AgentDefinitionDto, SkillInfo } from "./tauri";

/**
 * The mention regex (ZCode's exact form): a `$` followed by a lowercase
 * [a-z0-9] run, hyphen-separated. Uppercase or other chars after `$` are
 * NOT a skill token (the match must reach the end of the scanned span).
 * Implementation note: use `text.match(MENTION_RE)` (with the `/g` flag it
 * returns ALL matches and resets `lastIndex`); do NOT loop `exec`/`test`
 * against the shared module-level regex (a stale `lastIndex` across calls
 * can drop mentions on repeat sends).
 */
const MENTION_RE = /\$([a-z0-9]+(?:-[a-z0-9]+)*)/g;

/**
 * Can a `$` Mention token carry this resource name? The token grammar is
 * `[a-z0-9]+(?:-[a-z0-9]+)*` (see `MENTION_RE`) and expansion resolves a token
 * by EXACT match on `name.toLowerCase()` — so a name outside that grammar, AFTER
 * that case-FOLD, is UNNAMEABLE from the composer: typing `$has space` (or
 * `$a_b`, `$a.b`, `$café`, `$a--b`) expands NOTHING, silently. "After the fold"
 * is load-bearing, not a hedge: the fold maps some names INTO the grammar (see
 * the U+212A note at the bottom), so this predicate is the JS reader's answer,
 * and the ASCII-strict Rust one is deliberately stricter. Anything that OFFERS
 * a `$name` route to a user or a model must check this first, or it promises a
 * dead end.
 *
 * WHERE it is applied for SKILLS, precisely, on the CLIENT side: this dialog's
 * tooltip (`SkillsDialog.tsx`) AND this dialog's ROW AFFORDANCE — a row whose
 * name fails this predicate renders inert (`disabled`: `aria-disabled`, out of
 * the tab order, click and Enter inert, reason as a `$`-free VISIBLE second line
 * in the row — visible because an inert row cannot be focused, so a `title`
 * alone was reachable with a mouse only) instead of inserting a token that
 * expands nothing, and `insertSkill` guards the same
 * predicate before it dispatches (issue #10, amending ADR 0036). Plus
 * `read_skill`'s model-hidden refusal (Rust). And NOT the composer's `$`
 * picker, whose rows are the FULL skill catalog with only a name
 * -substring filter (`ChatStream.tsx`), deliberately: the Client's skill
 * catalog must stay total or the flag would delete the user's own route
 * (ADR 0036). So the `$` picker CAN offer a name whose token expands nothing —
 * the tools and the picker are allowed to disagree HERE, and only here. The
 * pickers that DO filter is the `@` catalog, built Rust-side by
 * `commands::agents::list_agent_definitions_for_space`, where an unmentionable
 * offer is always a dead token.
 *
 * The anchor is a FULL-string test (`^…$` over the whole name), NOT a search:
 * `a--b` contains a valid token but is not one.
 *
 * Deliberately a SEPARATE literal from `MENTION_RE` even though it encodes the
 * same grammar: `MENTION_RE` is `/g` and module-level, so `MENTION_RE.test(...)`
 * would leak `lastIndex` across calls (the hazard its own doc warns about) —
 * and an anchored scan is a different question from a search. Keep the two
 * grammars in step.
 *
 * MATCHED PAIR: the Rust side is `crate::skills::is_mentionable_name`
 * (`src-tauri/src/skills.rs`) — the predicate the `@` / `#` picker catalogs
 * filter on and the one `read_skill`'s model-hidden refusal branches on. Both
 * sides carry
 * tests over the same name set (`scout` / `fast-recon` / mixed case IN;
 * `has space`, `a_b`, `a.b`, `café`, `a--b`, `-lead`, `trail-` OUT); change
 * one, the other moves with it. (The Rust side is ASCII-strict, so a name
 * carrying U+212A is rejected there yet matches here — the accepted,
 * tag-safe divergence documented on both.)
 */
export function isMentionableSkillName(name: string): boolean {
  return /^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(name.toLowerCase());
}

/**
 * The `$`-only ORACLE for `expandMentions` — retained deliberately, NOT dead
 * code. It has NO production caller (the composer expands via
 * `expandMentions`) and exists solely to pin the `$` path's output
 * byte-for-byte: the `dollar_expansion_matches_expandSkillMentions` test in
 * `skills.test.ts` asserts `expandMentions` is byte-identical to this
 * function for every `$`-only case, and that byte-identity is what the
 * no-mention `mergeDedupeKey` resume guarantee rests on. Retiring one means
 * retiring the OTHER in the same change — never strip this one alone.
 *
 * Expand `$name` mentions in `text` into pi-format `<skill>` blocks.
 *
 * - Each captured name (lowercase, by the regex) is matched against
 *   `skill.name.toLowerCase()` — i.e. matching is CASE-INSENSITIVE on the
 *   SKILL-NAME side: a skill named `DeBuG` is invoked by `$debug`. (Tokens
 *   are lowercase-only: `$DEBUG` is NOT a mention — the regex cannot match
 *   it, and it passes through verbatim.)
 * - A token matching no skill is left VERBATIM (no error, no stripping).
 * - One block per matched skill, even if its token appears multiple times
 *   (deduped).
 * - Blocks are appended AFTER the user's text, separated by a blank line,
 *   in the order the skills are FIRST mentioned.
 * - The block format is the pi skill-expansion format (the exact literal
 *   below — the shape pi's native `/skill:name` expansion produces, so the
 *   agent sees the same shape whether it loaded the skill itself or the
 *   desktop injected it):
 *
 *     <skill name="NAME" location="PATH">
 *     References are relative to DIR.
 *
 *     BODY
 *     </skill>
 *
 *   where `NAME` = the skill's frontmatter name VERBATIM (not lowercased),
 *   `PATH` = `skill.path`, `DIR` = `skill.dir`, `BODY` = `skill.body`.
 *   (pi's format also supports `args` after `/skill:name` — the mention
 *   model has no args: the token is a pure trigger, the rest of the
 *   message is the user's request.)
 * - No matched token → return `text` UNCHANGED (the function is pure — no
 *   mutation of inputs).
 */
export function expandSkillMentions(text: string, skills: SkillInfo[]): string {
  const matches = text.match(MENTION_RE);
  if (matches === null) return text;

  // Group the catalog by lowercased name (preserving catalog order within a
  // group) so a token's match is an O(1) lookup.
  const byName = new Map<string, SkillInfo[]>();
  for (const skill of skills) {
    const key = skill.name.toLowerCase();
    const group = byName.get(key);
    if (group) group.push(skill);
    else byName.set(key, [skill]);
  }

  // Walk the tokens in text order; for each, emit one block per matched
  // skill (catalog order), deduped ACROSS THE WHOLE RUN (a skill mentioned
  // twice yields a single block).
  const seen = new Set<SkillInfo>();
  const blocks: string[] = [];
  for (const match of matches) {
    const token = match.slice(1); // strip the leading `$`
    const group = byName.get(token);
    if (group === undefined) continue;
    for (const skill of group) {
      if (seen.has(skill)) continue;
      seen.add(skill);
      blocks.push(buildBlock(skill));
    }
  }

  if (blocks.length === 0) return text;
  return text + "\n\n" + blocks.join("\n\n");
}

/** The pi skill-expansion block for one skill (the exact literal in the doc above). */
function buildBlock(skill: SkillInfo): string {
  return (
    `<skill name="${skill.name}" location="${skill.path}">` +
    `\nReferences are relative to ${skill.dir}.` +
    `\n\n${skill.body}` +
    `\n</skill>`
  );
}

/** One `<skill>` block parsed out of an expanded user message. */
export interface SkillBlock {
  /** The `name` attribute VERBATIM (as in the block). */
  name: string;
  /** The block's body (between the `References…` note and `</skill>`). */
  body: string;
}

/** The exact block shape `expandSkillMentions` produces (one match per block).
 * `name` is captured verbatim; the body is the content between the blank line
 * after the `References…` note and the `</skill>` line. */
const SKILL_BLOCK_RE =
  /<skill name="([^"]*)" location="[^"]*">\nReferences are relative to[^\n]*\n\n([\s\S]*?)\n<\/skill>/g;

/**
 * The `$`-only ORACLE for `splitMentionBlocks` — retained deliberately, NOT
 * dead code. It has NO production caller (`MessageBubble` splits via
 * `splitMentionBlocks`) and exists solely to pin the `$`-only split
 * behaviour: the `splitSkillBlocks` tests in `skills.test.ts` (fed with
 * `expandSkillMentions` output) pin the shapes — including the verbatim
 * NO-BLOCKS contract the content-based `mergeDedupeKey` resume-merge depends
 * on — that the generalized function must reproduce byte-for-byte. Retiring
 * one means retiring the OTHER in the same change — never strip this one
 * alone.
 *
 * Split an expanded user message back into the user's own text and the
 * appended `<skill>` blocks (the inverse of `expandSkillMentions`'s output
 * shape — display-only; the persisted/sent text is UNCHANGED).
 *
 * - `text` = the user's text with the blocks removed (trimmed of the
 *   surrounding blank line — the user's text verbatim).
 * - `blocks` = the parsed blocks in order (first-mention order).
 * - NO blocks → `{ text: <the input VERBATIM, UNCHANGED>, blocks: [] }`
 *   (byte-identical — critical for no-skill messages: a content-based
 *   `mergeDedupeKey` resume-merge stays byte-identical).
 * - Robust, not a full HTML parser: match the known shape. If a `<skill …>`
 *   opening tag is present but the shape doesn't parse cleanly (shouldn't
 *   happen — only our own expansion produces these), treat the whole text
 *   as no-blocks (verbatim).
 */
export function splitSkillBlocks(
  text: string,
): { text: string; blocks: SkillBlock[] } {
  // Count ANY `<skill` opening tag (a valid block's opening tag matches
  // exactly once; a stray `<skill` literal that is NOT a valid block makes
  // the counts disagree → verbatim).
  const opens = (text.match(/<skill[ >/]/g) ?? []).length;
  const matches: { index: number; end: number; name: string; body: string }[] =
    [];
  SKILL_BLOCK_RE.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = SKILL_BLOCK_RE.exec(text)) !== null) {
    matches.push({
      index: match.index,
      end: match.index + match[0].length,
      name: match[1],
      body: match[2].trim(),
    });
  }
  if (matches.length === 0 || matches.length !== opens) {
    return { text, blocks: [] };
  }
  // The blocks are APPENDED after the user's text, joined by a blank line
  // (the `expandSkillMentions` `\n\n` joiner), so the matches must be
  // CONTIGUOUS from the first match (each `match.index` === the previous
  // match's end + 2) AND nothing may follow the last match (the blocks are
  // the text's suffix). A gap or a suffix means the text is NOT the
  // expansion shape (e.g. a mis-terminated block whose embedded `</skill>`
  // truncated a real match, or a pasted block between the user's text and
  // an appended block) — verbatim (NO-LOSS: taking the prefix would
  // silently drop the gap/suffix text from the rendered bubble).
  for (let i = 1; i < matches.length; i++) {
    if (matches[i].index !== matches[i - 1].end + 2) {
      return { text, blocks: [] };
    }
  }
  if (text.slice(matches[matches.length - 1].end).trim() !== "") {
    return { text, blocks: [] };
  }
  // The user's text is everything before the first block (trimmed of the
  // surrounding blank line — the user's text verbatim).
  const prefix = text.slice(0, matches[0].index);
  return {
    text: prefix.replace(/\s+$/, ""),
    blocks: matches.map((m) => ({ name: m.name, body: m.body })),
  };
}

/**
 * The `$`-only ORACLE for `activeMentionToken` — retained deliberately, NOT
 * dead code. It has NO production caller: the composer's `onChange`
 * re-computation, the keydown re-evaluation and `selectMention` all use
 * `activeMentionToken`. The `activeSkillToken` tests in `skills.test.ts` pin
 * the exact `{ remainder, start }` contract that `activeMentionToken` must
 * reproduce for a `$` token. Retiring one means retiring the OTHER in the
 * same change — never strip this one alone.
 *
 * The active skill token at the caret: the span between the nearest
 * preceding whitespace (or start-of-line) and the caret. Returns `{ remainder, start }` when the span
 * starts with `$` — `remainder` is the token's remainder AFTER the `$` (a
 * bare `$` is `""`), `start` is the `$`'s index in the string — else `null`
 * (no active token: the span doesn't start with `$`, or it contains a
 * character that can't be part of a skill name, e.g. uppercase — the regex
 * `[a-z0-9-]*$` simply won't reach the caret).
 */
export function activeSkillToken(
  value: string,
  caret: number,
): { remainder: string; start: number } | null {
  const before = value.slice(0, caret);
  const m = before.match(/(^|\s)(\$[a-z0-9-]*)$/);
  if (!m) return null;
  return { remainder: m[2]!.slice(1), start: (m.index ?? 0) + m[1]!.length };
}

// ---------------------------------------------------------------------------
// Generalized picker-token + mention mechanism (`$` skills / `@` agents /
// `#` Task cards are **Mention**s; `?` File completion shares the picker and the
// token scan, but expands NOTHING — ADR 0031 vs ADR 0033)
// ---------------------------------------------------------------------------

export type MentionKind = "skill" | "agent" | "task";

/** The composer's picker prefixes. `$`/`@`/`#` are **Mention**s (they expand
 *  into a block on send); `?` is **File completion**, which expands NOTHING
 *  and only inserts a path — the three share a picker, not a semantics
 *  (ADR 0031 vs ADR 0033). `/` is a **Composer command**: it shares the picker
 *  too, and is CONSUMED on send — no user row, no prompt, nothing expanded
 *  (ADR 0044). Four prefixes, three semantics, ONE picker. */
export type ComposerPrefix = "$" | "@" | "#" | "?" | "/";

/**
 * The `@` mention regex (an agent definition): a leading whitespace or
 * line-start, then `@` + a lowercase [a-z0-9] run, hyphen-separated.
 * UNCHANGED asymmetry (invariant 3): the `#`/`@` regexes REQUIRE the
 * `(^|\s)` left boundary while the `$` one is boundary-free (ZCode parity).
 * A future reader must NOT "unify" them.
 */
export const AGENT_MENTION_RE = /(^|\s)@([a-z0-9]+(?:-[a-z0-9]+)*)/g;

/**
 * The `#` mention regex (a Task card — Task 4, and the SECOND half of the same
 * shape as `AGENT_MENTION_RE` above: same asymmetric `(^|\s)` left boundary,
 * same lowercase [a-z0-9] run with hyphen-separated segments).
 *
 * The hyphen segments are DEAD for this prefix in practice — a card is named by
 * its NUMBER (`t12`), which cannot contain a hyphen — and the grammar is kept
 * identical anyway because ADR 0031 invariant 3 forbids giving the `#` prefix
 * its own shape: the two regexes are one grammar spelled twice on purpose, and
 * a reader who "simplifies" one of them desynchronises the picker's token scan
 * (`activeMentionToken`'s `[$#@]` charset) from the expansion's.
 *
 * `#t12` and a BARE `#12` are the same token here — the charset admits a leading
 * `t` as an ordinary character — and both resolve to card 12 in
 * `expandMentions` and in the picker's `#` arm. The canonical INSERTED form is
 * `t12` in both cases (the picker's row `name`), which is what keeps ADR 0090
 * item 2 true: no host verb resolves a bare integer, and the token a pick leaves
 * behind is always the canonical key.
 */
export const TASK_MENTION_RE = /(^|\s)#([a-z0-9]+(?:-[a-z0-9]+)*)/g;

export interface MentionCatalogs {
  skills: SkillInfo[];
  /** The wire DTO (name/description/model/scope) — name + description are all the block needs. */
  agents: AgentDefinitionDto[];
  // A THIRD member here, `tasks: TaskMentionEntry[]`, went with the Task board:
  // it was the catalog the composer's `#` prefix expanded against, and there is
  // no card left for a `#` token to name. Two members is what `#` falls through
  // to — see `expandMentions`'s `#` arm.
}

/**
 * The active picker token at the caret (generalizes `activeSkillToken`):
 * the span between the nearest preceding whitespace (or start) and the caret.
 * Returns `{ prefix, remainder, start }` when the span starts with one of the
 * five prefixes — `remainder` is the token's remainder AFTER the prefix (a
 * bare `$`/`@`/`#`/`/` glyph is `""`; a bare `?` is NOT a token at all), `start`
 * is the prefix's index in the string — else `null` (no active token: the span
 * doesn't start with a prefix, or it contains a character that can't be part
 * of a token, e.g. uppercase for a Mention or a Composer command — the regex
 * `[a-z0-9-]*$` simply won't reach the caret).
 * (`$` keeps the SAME live-caret boundary as `activeSkillToken` — the
 * boundary-free-left applies to the EXPANSION regex only.)
 *
 * The `?` glyph is matched by TWO shapes, tried after the Mention shape AND
 * after the `/` Composer-command shape (ADR 0044): the out-of-Space absolute
 * one (ADR 0035) and then the relative Space one
 * (ADR 0033). The return shape is UNCHANGED by that — both file branches yield
 * `prefix: "?"`, and the caller derives the mode from `remainder` via
 * `isOutsideSpaceQuery`. Adding a mode field here would be the wrong move: the
 * grammar's only job is "which token is under the caret".
 */
export function activeMentionToken(
  value: string,
  caret: number,
): { prefix: ComposerPrefix; remainder: string; start: number } | null {
  const before = value.slice(0, caret);
  // One shared shape: the span between the nearest preceding whitespace
  // (or start) and the caret starts with a prefix + a token char class.
  const m = before.match(/(^|\s)([$#@][a-z0-9-]*)$/);
  if (m) {
    // The regex guarantees `m[2]` starts with one of the three Mention
    // glyphs — narrow explicitly (`charAt` returns `string`, which does NOT
    // satisfy the union return type under `strict` TS).
    const first = m[2]!.charAt(0) as ComposerPrefix;
    return {
      prefix: first,
      remainder: m[2]!.slice(1),
      start: (m.index ?? 0) + m[1]!.length,
    };
  }
  // The `/` Composer-command token (ADR 0044) — the SAME shape as the Mention
  // one above on purpose: the `(^|\s)` left boundary `@`/`#` require, and the
  // Mention charset (lowercase + hyphen), so a command name is matched EXACTLY
  // the way a Mention name is and `/COMPACT` forms no more of a token than
  // `$DEBUG` does. ORDER IS LOAD-BEARING: this sits AFTER the Mention shape
  // (which cannot match a `/` glyph anyway) and BEFORE the two `?` shapes,
  // because the out-of-Space `?` shape ADMITS SPACES and would otherwise claim
  // the whole draft of `"?~/notes /comp"`. That precedence is ACCEPTED and
  // pinned in `skills.test.ts`: it is the documented last-token-wins rule
  // reading the span under the caret. It cannot eat a real File token — `?` is
  // not a `(^|\s)` boundary, so `"?/etc/ho"` is still one `?` token.
  const c = before.match(/(^|\s)(\/[a-z0-9-]*)$/);
  if (c) {
    return { prefix: "/", remainder: c[2]!.slice(1), start: (c.index ?? 0) + c[1]!.length };
  }
  const f = before.match(FILE_ABSOLUTE_TOKEN_RE) ?? before.match(FILE_TOKEN_RE);
  if (!f) return null;
  // VERBATIM — a path's case is PRESERVED (no lowercasing rule applies to a
  // path, so the Mention grammar's lowercase-only rule does not apply here).
  //
  // The inserted text is then ORDINARY MESSAGE TEXT, and it is re-scanned for
  // Mentions on send like any other text. Today's rule, stated in full, because
  // a shorter version of this comment used to understate it:
  //
  //   • a `$name` inside the path expands — `MENTION_RE` has NO left boundary,
  //     so depth is irrelevant (`src/$read.md` fires for a skill named `read`).
  //   • an `@name` / `#name` expands wherever the glyph is preceded by
  //     WHITESPACE or a line start — which is NOT the same as saying
  //     "root-level". A `/` is not whitespace, so `dir/@name` does not fire, but
  //     the OUT-OF-SPACE shape admits SPACES, so a completed filename may
  //     contain ` @name` and THAT fires: `?/home/u/w/notes @draft.md` inserts a
  //     draft in which ` @draft` is a genuine, mid-path Mention trigger. Since
  //     ADR 0035, the path a picker inserts is therefore a possible SOURCE of
  //     trigger text — other people's filenames (`~/Downloads`, a cloned repo)
  //     can name a resource this app happens to have.
  //
  // ACCEPTED, and not a capability gain: a user who hand-typed the identical
  // draft got the byte-identical expansion (ADR 0033's own argument), a name
  // that is not in the catalog stays verbatim, and ADR 0031's tag-safety
  // argument rests on that EXACT-name match — so no block shape is reachable
  // from a filename. Pinned both ways (fires with the whitespace, silent without
  // it) by the "A completed path can carry a LIVE Mention" group in
  // `ChatStream.test.tsx`, plus the unit-level pins in `skills.test.ts`. A bare
  // `#` opens the Task Mention catalog (Task 4).
  // Both file shapes return the SAME `prefix` (ADR 0035): whether the token is
  // inside or outside the Space is a property of `remainder`, read by
  // `isOutsideSpaceQuery`, and is deliberately NOT part of this return value.
  return {
    prefix: "?",
    remainder: f[2]!,
    start: (f.index ?? 0) + f[1]!.length,
  };
}

/**
 * The OUT-OF-SPACE `?` token (ADR 0035): a `/`-, `~/`- or drive-rooted path.
 * It admits SPACES, which the relative shape never may — `?foo bar` must not
 * eat the sentence, while `?~/Library/Application Support/Font Book` has to be
 * typeable. The `[A-Za-z]:/` alternation is NOT a nicety: on Windows `~/`
 * expands to `C:\Users\you`, so the absolute path a DIRECTORY row inserts is
 * `C:/Users/you/…`, and if `:` cannot form a token the kept-`?` token dies
 * after ONE level of descent — invisibly to ubuntu-only CI. `[^\n?]` is what
 * keeps `??` unformable, and it stops one absolute token swallowing a later `?`
 * — though "stops swallowing" understates what a `?` does to a token: it does
 * NOT END it, it DESTROYS it. The charset cannot span the `?`, so the match
 * would have to START after it, and there the `?` is not preceded by whitespace,
 * so the `(^|\s)` boundary fails and NO token forms at all: measured,
 * `?/etc/pas?x` yields no token (not the token `/etc/pas`, and not `x` either),
 * which is the same degradation as any other unformable token — the picker
 * renders nothing and Enter sends the text verbatim.
 *
 * ACCEPTED COST: admitting spaces means prose typed after an absolute token is
 * absorbed into the query until a newline. The safety is NOT that an absorbed
 * tail cannot match: it lands inside the SEGMENT, and the matcher is a
 * SUBSEQUENCE test over the segment, so the DIRECTORY'S CONTENTS decide. Usually
 * nothing matches, because the tail makes the segment longer than any entry name.
 * But a directory holding `todo list.md` matches `?~/todo` plus the prose word
 * ` list`, and Enter then inserts and the prose is gone. Accepted because it
 * edits the draft rather than a policy, and because refusing spaces would refuse
 * `~/Library/Application Support`. (When the absorbed tail matches NOTHING, the
 * empty picker plus Enter-sends is the old path; when it matches ONE row, the
 * in-flight `pending` gate in `useCompletionDir` is not involved — that flag is
 * about rows that have not arrived, not about rows that do not exist. THE ONE
 * THING THAT DOES REACH THAT GATE is a `/` inside the absorbed prose: it extends
 * the read too (see `dirPartOfOutsideQuery`), so the draft issues a real fetch
 * for a directory that cannot exist and Enter is held for that ONE round trip
 * before sending. Pinned as a cost, not as a non-event, in
 * `ChatStream.test.tsx`.)
 *
 * ⚠ GROUP 2 MUST BE THE WHOLE REMAINDER. `activeMentionToken` returns `f[2]`
 * as `remainder`, so the OUTER group has to wrap the root AND the tail. If the
 * root alternation is the only group — `\?(~?\/|[A-Za-z]:\/)[^\n?]*$` — then
 * group 2 is just the root and the query is silently discarded: measured, that
 * form gives `?/etc/pas` → remainder `/`, while
 * `\?((?:~?\/|[A-Za-z]:\/)[^\n?]*)$` gives `/etc/pas`. The inner alternation is
 * written `(?:…)` so the group numbering stays obvious to a reader.
 *
 * ORDERING, stated honestly. This shape is tried before `FILE_TOKEN_RE` because
 * `/` is ALSO in the relative charset, so `?/etc` matches BOTH — and measured
 * over every such overlap (`?/etc`, `?/etc/pas`, `?/`, `?/a/b ?/c`) the two
 * shapes return the IDENTICAL `{ prefix, remainder, start }`, so the order of
 * the two FILE branches changes NOTHING observable today: they agree wherever
 * both match, and only one of them matches anywhere else. Trying this one first
 * keeps the absolute reading authoritative if the two charsets ever diverge.
 * The order that DOES carry behaviour is Mention-before-file: `?/etc/pas @sc`
 * matches this shape (remainder `/etc/pas @sc`) yet `@sc` wins, which is what
 * keeps a `?` token from swallowing a Mention.
 */
const FILE_ABSOLUTE_TOKEN_RE = /(^|\s)\?((?:~?\/|[A-Za-z]:\/)[^\n?]*)$/;

/** Is a `?` remainder an out-of-Space path (ADR 0035)? */
export function isOutsideSpaceQuery(remainder: string): boolean {
  return (
    remainder.startsWith("/") ||
    remainder.startsWith("~/") ||
    /^[A-Za-z]:\//.test(remainder)
  );
}

/**
 * The DIRECTORY part of an out-of-Space `?` remainder — the token's path up to
 * and including its LAST `/`, over the WHOLE remainder (`~/.config/ht` →
 * `~/.config/`, `~/notes` → `~/`, `/etc/pas` → `/etc/`,
 * `C:/Users/you/pro` → `C:/Users/you/`). This value is the catalog's CACHE KEY,
 * so it is also the ONE directory the renderer reads. `segment` in
 * `ChatStream.tsx` is the mirror image (everything AFTER that `/`), so the two
 * are the two halves of a single cut — read them together.
 *
 * WHY THE LAST `/` AND NOT THE LAST `/` BEFORE THE FIRST SPACE. The absolute
 * shape admits SPACES (see `FILE_ABSOLUTE_TOKEN_RE`) because directory NAMES
 * contain them, and a DIRECTORY row inserts its absolute path VERBATIM — so
 * clicking the row for `Application Support` leaves a token naming
 * `/home/u/Library/Application Support/`. Cut that token at its first space and
 * its `dirPrefix` is `/home/u/Library/` and its segment `Application Support/`:
 * the rows then come from the directory BEFORE the spaced name, match nothing
 * the user is looking at, and the spaced directory CANNOT BE DESCENDED INTO BY
 * CLICKING AT ALL. That kills the one example ADR 0035 admits spaces in order to
 * support (`~/Library/Application Support`), so it is not a trade worth making.
 * (Reverted here; ADR 0035 records the reversal, and the mutation check was:
 * restoring the whole-remainder derivation reddens 4 tests and nothing else.)
 *
 * THE COST, CHOSEN AND NOT HARMLESS: prose typed after an absolute token is
 * absorbed into the remainder, so when that prose carries a `/` the key extends
 * into it — `?~/notes/ see src/x` issues ONE REAL READ for `~/notes/ see src/`,
 * a directory that exists only because the sentence did. It cannot exist, so it
 * returns empty and renders nothing; and because a fetch is a fetch, since
 * the Enter-hold (ADR 0033) also briefly marks the listing `pending`, HOLDS ENTER for
 * that one round trip before sending as before. So the loss is one wasted
 * directory read and one swallowed keystroke, which is strictly cheaper than
 * undescentable spaced directories — but it is a loss, and it is here on
 * purpose. Nothing in the string tells "spaced directory name" from "prose
 * after a path" (the same shape: a space, then text containing a `/`); only a
 * filesystem probe could, and that is a different feature.
 *
 * The result is never empty: the root alternation in `FILE_ABSOLUTE_TOKEN_RE`
 * requires a `/` at the start, so every outside remainder has one to cut at.
 */
export function dirPartOfOutsideQuery(remainder: string): string {
  return remainder.slice(0, remainder.lastIndexOf("/") + 1);
}

// The `?` token (ADR 0033) — deliberately NOT the mention charset: a PATH
// query needs `.` `_` `/` and UPPERCASE (README.md is spelled that way, and the
// insertion is verbatim — no lowercasing rule applies to a path — so case
// is preserved). It ALSO requires ≥1 char (a bare `?` opens nothing): that
// is what keeps `??`
// (git-status porcelain, or a doubled question mark) from opening the
// picker and turning Enter into an INSERTION instead of a send. The
// `(^|\s)` boundary does the rest — `a?.b`, `x ? y` and `url?query` fail it.
//
// This is the RELATIVE shape (ADR 0035): it stays inside the Space, so its
// charset is deliberately unchanged — no `~`, no `:`, and NO SPACE, because
// `?foo bar` must not eat the sentence. The out-of-Space shape is the one above
// it, which is tried FIRST.
const FILE_TOKEN_RE = /(^|\s)\?([a-zA-Z0-9._/-]+)$/;

/**
 * Expand `$` / `@` / `#` mentions in `text` into their block forms (the
 * generalization of `expandSkillMentions` — the `$` path produces the SAME
 * output the old function produced for a skills-only catalog).
 *
 * - Case policy (invariant 4): tokens are lowercase-only; catalog matching
 *   is case-insensitive on the resource-NAME side.
 * - A token matching NO catalog entry is left VERBATIM (no error, no
 *   stripping — invariant 5). One block per matched resource, deduped ACROSS
 *   THE WHOLE RUN. Blocks in first-mention (text-position) order.
 * - Tag-safety (invariant 6) — the SOUND argument, read it before changing
 *   the matching: the block literals interpolate the resource's CATALOG name
 *   UNESCAPED (into `name="…"`, and into the body's `"NAME"` / `agentName
 *   "NAME"` / `connect: "NAME"` spans), and nothing CHECKS that name for
 *   unsafe characters. It is safe because of an emergent property of EXACT
 *   MATCHING: a hit requires `entry.name.toLowerCase() === token`, and a
 *   token is `[a-z0-9]+(-[a-z0-9]+)*` by the regexes above. The LOAD-BEARING
 *   fact is therefore NARROWER than "the name is `[a-zA-Z0-9-]`": every
 *   character that is tag-UNSAFE or simply off the token charset (`"`, `<`,
 *   whitespace including `\n` / `\t`, and the other control characters) is
 *   LEFT ALONE by `toLowerCase()`, so a name containing one of them
 *   lowercases to a string still CONTAINING it, which no token equals. Such
 *   a name is thus UNMATCHABLE, hence never interpolated: none of them can
 *   reach a tag.
 *   (Do NOT restate this as "lowercasing is injective, so the name must be
 *   `[a-zA-Z0-9-]`" — that is FALSE: JS `"K".toLowerCase() === "k"` for
 *   U+212A KELVIN SIGN, so a name carrying U+212A CAN equal a token. It
 *   happens to be harmless because U+212A is itself TAG-SAFE — it is not a
 *   quote, a `<`, or a control character — so it cannot break the tag; the
 *   conclusion stands on the narrower fact above, not on injectivity.)
 *
 *   The name is size-UNCAPPED, but self-limiting: the picker row visibly
 *   renders the interpolated name, so an absurd one is on screen before the
 *   pick.
 *
 *   What tag-safety does NOT cover is the interpolated FREE text: an agent
 *   `description` is arbitrary prose, so it can carry
 *   `\n</agent>\n<agent name="evil">` and emit a degenerate two-tag text (the
 *   length cap cannot help — a newline is one code point). That is handled
 *   DOWNSTREAM by `splitMentionBlocks`' robustness policy: the per-kind tag
 *   count disagrees with the parsed-block count, so the display split returns
 *   the text VERBATIM with no blocks — no data loss, no corrupted bubble
 *   (pinned by the
 *   `a_hostile_agent_description_that_breaks_the_tag_degrades_to_verbatim`
 *   test).
 *
 *   Accepted divergence (do NOT "fix" it by case-folding in Rust): the Rust
 *   picker predicate `is_mentionable_name` requires `is_ascii_alphanumeric`,
 *   so it HIDES a name like `fe\u{212A}tch` — yet TS expansion WOULD match
 *   that name, since `"fe\u{212A}tch".toLowerCase() === "fetch"`. A
 *   divergence in the LOST-FEATURE direction (the picker won't offer it;
 *   a hand-typed `@fetch` still expands), never in the UNSAFE one — U+212A
 *   is tag-safe, so the block stays well-formed. Accepted as proportionate
 *   for a character nobody names resources with; case-folding before the
 *   grammar check in Rust is not worth the complexity.
 *
 *   ⚠ This holds ONLY while matching stays EXACT. The `#` Task Mention's PICKER
 *   already filters by title substring and tag (Task 4), and that is compatible
 *   with the argument above for ONE reason worth writing down: the fuzzy matching
 *   decides which ROWS to SHOW, while EXPANSION still resolves `#t12` by
 *   `number` — the inserted token is the canonical `t<number>`, never the
 *   substring the user typed — and the block's FREE-TEXT title is ESCAPED at the
 *   injection point (`buildTaskMentionBlock`) rather than relying on this
 *   argument at all. ADR 0033 draws exactly that line, and ADR 0031 §3's
 *   argument survives untouched because nothing about matching changed.
 *
 *   ⚠ This holds ONLY while matching stays EXACT. If matching ever becomes
 *   prefix / fuzzy / substring (the PICKER already filters by substring, so
 *   the temptation is real), the argument COLLAPSES and the name MUST be
 *   validated or escaped at the injection point instead — otherwise
 *   `<agent name='x" onload="y'>` style breakout becomes reachable from
 *   repo-controlled files (a cloned repo's `.agents/agents/*.md`, whose
 *   frontmatter names are arbitrary YAML strings). The same applies if
 *   `toLowerCase()` ever gains a competitor that folds some tag-UNSAFE char
 *   ONTO a token char (U+212A shows such folds exist — it lands on `k`; today
 *   nothing unsafe folds onto `[a-z0-9]`, and that is part of what keeps the
 *   argument sound, so a change to the folding function is NOT a cosmetic
 *   change). The `expandMentions — tag safety of the interpolated catalog
 *   name` tests pin this consequence: an unsafe-named entry is UNMATCHABLE, so
 *   the text stays byte-identical. Treat a red pin there as "the invariant
 *   broke", not as a test to update.
 *
 *   Related: such a name is also UNNAMEABLE from the composer (no token can
 *   ever equal it), so the picker must NOT offer it — the Rust mention
 *   surface (`commands::agents::list_agent_definitions_for_space`) drops every
 *   name that cannot equal a token (`skills.rs`' `is_mentionable_name` — a
 *   name with a SPACE is tag-safe but still unnameable, so the picker
 *   predicate is strictly stronger than tag-safety) so a pick can never insert
 *   a dead token. Discovery itself must NOT filter (the harness's `agentName`
 *   dispatch and `list_agents` still honor unsafe-named definitions — see
 *   `agents.rs`).
 * - The agent block (the exact literal — the `—` is an EM DASH; the first
 *   line is `NAME — DESCRIPTION`, or `NAME` alone when the description is
 *   empty):
 *
 *     <agent name="NAME">
 *     NAME — DESCRIPTION
 *     The user has explicitly named the agent definition "NAME" for this
 *     request. Dispatch a subagent with agentName "NAME" to handle it
 *     (the definition's frontmatter defines its model, tools, and system
 *     prompt; your explicit tool params layer over the definition).
 *     </agent>
 *
 * - No matched token → return `text` UNCHANGED (byte-identical, invariant 1;
 *   the function is pure — invariant 2, no mutation of inputs).
 *
 * The `#` MCP block is RETIRED and `#` now names a **Task card**: the glyph's
 * second owner arrived (Task 4) and reads `c.tasks`, expanding into a
 * `<taskmention>` block. A `<mcp>` block is neither produced nor parsed any more.
 */
export function expandMentions(text: string, c: MentionCatalogs): string {
  // Collect hits from every regex in one stateless pass.
  // `matchAll` is used deliberately (NO shared-state `exec`/`test` loop —
  // the module's stale-`lastIndex` warning in `MENTION_RE`'s doc applies
  // to a manual loop; `matchAll` resets per call).
  const hits: { index: number; kind: MentionKind; token: string }[] = [];
  for (const m of text.matchAll(MENTION_RE))
    hits.push({ index: m.index, kind: "skill", token: m[1] });
  for (const m of text.matchAll(AGENT_MENTION_RE))
    hits.push({ index: m.index + m[1].length, kind: "agent", token: m[2] });
  for (const m of text.matchAll(TASK_MENTION_RE))
    hits.push({ index: m.index + m[1].length, kind: "task", token: m[2] });
  hits.sort((a, b) => a.index - b.index); // first-mention (text-position) order

  // Case-insensitive name lookup per kind (the skill-side `byName` map,
  // generalized — catalog order within a name group).
  const skillsByName = new Map<string, SkillInfo[]>();
  for (const s of c.skills) {
    const key = s.name.toLowerCase();
    const group = skillsByName.get(key);
    if (group) group.push(s);
    else skillsByName.set(key, [s]);
  }
  const agentsByName = new Map<string, AgentDefinitionDto[]>();
  for (const a of c.agents) {
    const key = a.name.toLowerCase();
    const group = agentsByName.get(key);
    if (group) group.push(a);
    else agentsByName.set(key, [a]);
  }
  // Walk the hits in text order; a token matching NO catalog entry is
  // skipped (verbatim, invariant 5); one block per matched resource,
  // deduped ACROSS THE WHOLE RUN (a Set keyed by the catalog entry, like
  // the existing code).
  //
  // `emit` is GENERIC over the catalog-entry type, so each kind keeps its own
  // concrete `Map<string, T[]>` and its own block builder and NO cast is
  // needed anywhere (the single-kind `expandSkillMentions` this mirrors needs
  // none either; a union-typed `group` would have forced two). The `seen`
  // Set stays GLOBAL across the two kinds — kinds are disjoint by prefix, so
  // an entry can only ever be reached through one of them, and the identity
  // dedupe is exactly the old behaviour.
  const seen = new Set<unknown>();
  const blocks: string[] = [];
  const emit = <T,>(group: T[] | undefined, build: (entry: T) => string) => {
    if (group === undefined) return;
    for (const entry of group) {
      if (seen.has(entry)) continue;
      seen.add(entry);
      blocks.push(build(entry));
    }
  };
  // EXHAUSTIVE over `MentionKind` with NO fall-through arm: a bare `else` used
  // to route every unrecognised kind to the MCP builder, which silently made a
  // NEW kind an MCP mention. A `switch` with no `default` is a compile error the
  // day a kind is added, which is the only shape that cannot rot quietly.
  for (const hit of hits) {
    switch (hit.kind) {
      case "skill":
        emit(skillsByName.get(hit.token), buildBlock);
        break;
      case "agent":
        emit(agentsByName.get(hit.token), buildAgentBlock);
        break;
      case "task":
        // `#` FALLS THROUGH TO NOTHING. It used to `emit(tasksByName.get(…))`
        // against the card catalog; that catalog went with the Task board, so
        // there is no group to emit and an unmatched token's ADR-0033
        // degradation is "verbatim" — which is exactly what this arm now is.
        //
        // THE ARM STAYS rather than being deleted, and the `switch` keeps its
        // no-`default` shape for the reason the comment above gives: a NEW
        // kind added to `MentionKind` must be a COMPILE ERROR here, not a
        // silent MCP mention. Removing the `case` would leave the switch
        // non-exhaustive (a different error) or invite a `default` (the rot the
        // comment names). An empty arm is the honest one: it says "this kind is
        // recognised and deliberately expands to nothing".
        break;
    }
  }

  if (blocks.length === 0) return text; // NO hits matching any catalog → verbatim (invariant 1)
  return text + "\n\n" + blocks.join("\n\n");
}


/**
 * The budget for ANY repo-controlled free text interpolated into a mention
 * block (today: the agent `description`) — the SKILL side's number: `skills.rs`
 * skips a skill whose frontmatter `description` exceeds 1024 chars. Agents
 * cannot be skipped at discovery (the harness's `agentName` dispatch must keep
 * honoring the definition), so it is TRUNCATED here instead — the value is
 * prompt-injected AND comes from a repo-controlled file (`.agents/agents/*.md`
 * frontmatter), so an uncapped value would flood the prompt and the persisted
 * message from a single `@name`.
 *
 * Counts CODE POINTS (not UTF-16 units) so a cut never lands between the
 * halves of a surrogate pair, and uses the codebase's truncation marker
 * convention (`toolOutput.ts`'s private `truncate`: the ellipsis `…`).
 */
const MENTION_INTERPOLATED_BUDGET = 1024;

function capInterpolated(text: string): string {
  // `Array.from` iterates code points; `String.length` would count UTF-16
  // units (a CJK / emoji value would be cut ~2x too early, and the
  // `slice` could split a surrogate pair into a lone surrogate).
  const chars = Array.from(text);
  return chars.length > MENTION_INTERPOLATED_BUDGET
    ? chars.slice(0, MENTION_INTERPOLATED_BUDGET).join("") + "…"
    : text;
}

/** The agent block (the exact literal in `expandMentions`'s doc above). */
function buildAgentBlock(agent: AgentDefinitionDto): string {
  // The description is CAPPED before interpolation (see
  // `MENTION_INTERPOLATED_BUDGET`); the NAME needs no cap — no tag-UNSAFE
  // character can survive the exact match (invariant 6), and its size is
  // self-limiting (the picker row renders it).
  const description = capInterpolated(agent.description);
  const firstLine =
    description === "" ? agent.name : `${agent.name} — ${description}`;
  return (
    `<agent name="${agent.name}">` +
    `\n${firstLine}` +
    `\nThe user has explicitly named the agent definition "${agent.name}" for this` +
    `\nrequest. Dispatch a subagent with agentName "${agent.name}" to handle it` +
    `\n(the definition's frontmatter defines its model, tools, and system` +
    `\nprompt; your explicit tool params layer over the definition).` +
    `\n</agent>`
  );
}


/** One mention block parsed out of an expanded user message.
 *
 * A DISCRIMINATED UNION on `kind`, not one interface with a `kind` field: TS
 * narrows a FIELD only inside the operand where the test is written, so
 * `MessageBubble`'s `kind === "skill" ? <SkillBlockCard> : <NamedResourceChip>`
 * used to hand its `else` arm a plain `MentionBlock` with no proof it was an
 * agent block — which is exactly how the retired `#` kind rendered as an "MCP"
 * chip. A union narrows at the BINDING, so "the `else` arm is exhaustive" is a
 * compile-time claim rather than a comment.
 */
export type MentionBlock =
  | {
      kind: "skill";
      /** The `name` attribute VERBATIM. */
      name: string;
      /** The block's BODY (between the `References…` note and `</skill>`). */
      body: string;
    }
  | {
      kind: "agent";
      /** The `name` attribute VERBATIM. */
      name: string;
      /** The block's hint content (between the tag lines). */
      body: string;
    }
  /**
   * The `#` Task Mention (Task 4). The block carries the card's whole identity,
   * so the parsed form carries it too: a chip that could only say "a card" would
   * be the mis-rendering the union exists to prevent, one kind at a time.
   *
   * Every field is UNESCAPED here — `unescapeAttr` is `taskPrompt.ts`'s private
   * twin of `escapeAttr`, and a block that came back escaped would show the
   * user `&lt;/taskmention&gt;` where their own card says `</taskmention>`.
   */
  | {
      kind: "task";
      /** The canonical `t<number>` token as written in the block. */
      name: string;
      /** The `tsk_` key, unescaped. */
      id: string;
      /** The per-Space number, parsed back to an integer. */
      number: number;
      /** The card's Stage slug, unescaped. */
      stage: string;
      /** The card's tags, split back out of the comma-joined attribute. */
      tags: string[];
      /** The card's title, unescaped. */
      title: string;
      /** The block's body (the card's prose, capped at expansion time). */
      body: string;
    };

/**
 * The exact block shapes `expandMentions` produces (one match per block —
 * known-shape regexes, NOT a full HTML parser; the skill shape is the
 * EXISTING `SKILL_BLOCK_RE` unchanged).
 */
const AGENT_BLOCK_RE =
  /<agent name="([^"]*)">\n([\s\S]*?)\n<\/agent>/g;

/**
 * The `<taskmention>` block's opening tag, then its element content (title,
 * optional blank body line, and the body). Group 2 is everything between the
 * `>` and `</taskmention>`, and `splitMentionBlocks` cuts the title off the
 * first line of it — the same "the first line is the title" rule the builder
 * writes, read back.
 */
const TASK_MENTION_BLOCK_RE =
  /<taskmention name="([^"]*)" id="([^"]*)" number="([^"]*)" stage="([^"]*)"(?: tags="([^"]*)")?>\n([\s\S]*?)\n<\/taskmention>/g;

/**
 * Split an expanded user message back into the user's own text and the
 * appended mention blocks (the inverse of `expandMentions`'s output shape —
 * the generalization of `splitSkillBlocks`;
 * display-only; the persisted/sent text is UNCHANGED).
 *
 * - `text` = the user's text with the blocks removed (trimmed of the
 *   surrounding blank line — the user's text verbatim, the existing policy).
 * - `blocks` = the parsed blocks in order (first-mention order).
 * - NO blocks → `{ text: <the input VERBATIM, UNCHANGED>, blocks: [] }`
 *   (byte-identical).
 * - Robust, not a full HTML parser (the EXISTING policy, generalized): the
 *   opening tags are counted PER KIND (`<skill[ >/]`, `<agent[ >/]`,
 *   `<taskmention[ >/]`); the per-kind counts must equal the per-kind
 *   parsed-block counts (a stray tag that isn't a valid block makes them
 *   disagree → the whole text is verbatim). The matches (all kinds,
 *   index-sorted) must be CONTIGUOUS from the first (each `index` === the
 *   previous `end + 2` — the `\n\n` joiner) AND nothing may follow the last
 *   match (NO-LOSS). Any disagreement → `{ text, blocks: [] }` (verbatim,
 *   byte-identical).
 *
 * THE `<taskmention` COUNT IS ITS OWN KEY, and `/<taskmention[ >/]/` is NOT
 * `/<task[ >/]/` — Decision 3, and the one line in this file a future "unify
 * the tag names" edit must not touch: the launch path counts `/<task[ >/]/` and
 * would read a mention block as a launch block.
 */
export function splitMentionBlocks(
  text: string,
): { text: string; blocks: MentionBlock[] } {
  /** The task kind parses MORE than the other two (six attributes plus a
   *  two-line body), so it gets its own `Parse`-shaped reader rather than a
   *  wider shared one: the shared `parse` is `{ index, end, kind, name, body }`
   *  and bolting an optional payload onto it would put a `undefined`-checking
   *  branch in the loop that reads all three kinds. */
  const parseTask = (): Parse[] => {
    const out: Parse[] = [];
    for (const m of text.matchAll(TASK_MENTION_BLOCK_RE)) {
      const newline = m[6].indexOf("\n");
      out.push({
        index: m.index,
        end: m.index + m[0].length,
        kind: "task",
        name: m[1],
        body: m[6].slice(newline + 1).trim(),
        task: {
          id: unescapeAttr(m[2]),
          number: Number(m[3]),
          stage: unescapeAttr(m[4]),
          tags:
            m[5] === undefined
              ? []
              : m[5]
                  .split(", ")
                  .map(unescapeAttr)
                  .filter((t) => t !== ""),
          title: unescapeAttr(m[6].slice(0, newline)),
        },
      });
    }
    return out;
  };
  type Parse = {
    index: number;
    end: number;
    kind: MentionKind;
    name: string;
    body: string;
    /** Present on the `task` kind ONLY — the other two carry nothing beyond
     *  `name` / `body`. */
    task?: Omit<Extract<MentionBlock, { kind: "task" }>, "kind" | "name" | "body">;
  };
  const parse = (kind: MentionKind, re: RegExp): Parse[] => {
    const out: Parse[] = [];
    for (const m of text.matchAll(re)) {
      out.push({
        index: m.index,
        end: m.index + m[0].length,
        kind,
        name: m[1],
        body: m[2].trim(),
      });
    }
    return out;
  };
  const parsed = [
    ...parse("skill", SKILL_BLOCK_RE),
    ...parse("agent", AGENT_BLOCK_RE),
    ...parseTask(),
  ];
  // Count the opening tags PER KIND (a valid block's opening tag matches
  // exactly once; a stray tag that isn't a valid block makes the counts
  // disagree → verbatim).
  const opensByKind: Record<MentionKind, number> = {
    skill: (text.match(/<skill[ >/]/g) ?? []).length,
    agent: (text.match(/<agent[ >/]/g) ?? []).length,
    task: (text.match(/<taskmention[ >/]/g) ?? []).length,
  };
  if (parsed.length === 0) return { text, blocks: [] };
  for (const kind of Object.keys(opensByKind) as MentionKind[]) {
    if (parsed.filter((p) => p.kind === kind).length !== opensByKind[kind]) {
      return { text, blocks: [] };
    }
  }
  // The blocks are APPENDED after the user's text, joined by a blank line
  // (the `\n\n` joiner), so the matches (all kinds, index-sorted) must be
  // CONTIGUOUS from the first (each `index` === the previous `end + 2`) AND
  // nothing may follow the last match (NO-LOSS).
  parsed.sort((a, b) => a.index - b.index);
  for (let i = 1; i < parsed.length; i++) {
    if (parsed[i].index !== parsed[i - 1].end + 2) return { text, blocks: [] };
  }
  if (text.slice(parsed[parsed.length - 1].end).trim() !== "") {
    return { text, blocks: [] };
  }
  // The user's text is everything before the first block (trimmed of the
  // surrounding blank line — the user's text verbatim).
  const prefix = text.slice(0, parsed[0]!.index);
  return {
    text: prefix.replace(/\s+$/, ""),
    blocks: parsed.map((p) => toBlock(p)),
  };
}

/**
 * ONE parsed match → its `MentionBlock`. The two non-task kinds are a two-field
 * spread; the task kind has to NAME its kind, because a `kind` typed as the
 * whole `MentionKind` union does not narrow the discriminated union it is being
 * assigned to (the same fact that moved the narrowing to `MessageBubble`'s call
 * site in Task 2 — TS narrows a FIELD only inside the operand where the test is
 * written).
 */
function toBlock(p: {
  kind: MentionKind;
  name: string;
  body: string;
  task?: Omit<Extract<MentionBlock, { kind: "task" }>, "kind" | "name" | "body">;
}): MentionBlock {
  if (p.kind !== "task") return { kind: p.kind, name: p.name, body: p.body };
  // `task` is present by construction: `parseTask` is the only writer of the
  // `"task"` kind and it always fills it. The fallback keeps the function total
  // rather than throwing on a shape no caller can produce.
  return {
    kind: "task",
    name: p.name,
    body: p.body,
    ...(p.task ?? { id: "", number: 0, stage: "", tags: [], title: "" }),
  };
}
