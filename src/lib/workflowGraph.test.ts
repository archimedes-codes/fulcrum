import { describe, expect, it } from "vitest";

import { nextStepOf, nextStepSlugs } from "./workflowGraph";
import { ARCHIVE_STAGE_SLUG } from "./archiveStage";
import type { StageDto, StageWithTasks } from "./tauri";

/**
 * `src/lib/workflowGraph.ts` — the ONE derivation of "where does a card in this
 * column go next".
 *
 * ## Why this file is the proof and not the components' own suites
 *
 * The derivation used to be spelled twice: `nextStepOf` in `TasksBoard.tsx` (the
 * card's launch pill) and `edges` in `TaskDetailDialog.tsx` (the modal's buttons).
 * `TasksBoard.tsx`'s comment said so out loud — "spelled twice rather than hoisted
 * into `lib/` … If a third surface grows the same need, that helper is the
 * extraction to make" — and the auto-advance runtime is that third surface, so the
 * extraction happened. THIS file is what the extraction is now pinned by; the two
 * components' own suites are the proof the extraction did not change what they
 * render, and they were NOT edited to make this pass.
 *
 * ## The four cases, and the one that must never collapse
 *
 * `stages.next_slugs` holds three distinct answers and the whole file is about
 * keeping them distinct (ADR 0099):
 *
 *  - `["a", "b"]` — configured. The row's OWN order, first entry is the primary.
 *  - `null`       — UNCONFIGURED: unconstrained, so fall back to the column at
 *                   `sortOrder + 1`, which is what keeps a launch button alive on
 *                   every board that predates the graph.
 *  - `[]`         — configured, and it LEADS NOWHERE. This is a decision a person
 *                   made, and it must yield NOTHING. `nextSlugs ?? fallback` gets
 *                   this right; `nextSlugs || fallback` silently converts "stop
 *                   here" into "go to the next column", which is an automation
 *                   nobody configured — the mutation this file exists to catch.
 *
 * And a fourth, on the resolution rather than the slug list: an edge naming a slug
 * the columns do not hold. `nextStepSlugs` still reports the slug (the detail
 * modal renders that edge and its skipped-column NOTE is the surface that explains
 * the stale read), and `nextStepOf` yields NOTHING (a pill has no note to fall back
 * on — it would be a control whose click moves nothing).
 */

/** A `StageDto` with the seeded defaults, so a case states only what it varies. */
function stage(overrides: Partial<StageDto> = {}): StageDto {
  return {
    spacePath: "/w/alpha",
    slug: "backlog",
    label: "Backlog",
    sortOrder: 0,
    onEnter: "none",
    onEnterSkill: null,
    nextSlugs: null,
    auto: false,
    promptPrefix: null,
    ...overrides,
  };
}

/** The board shape the derivation reads — a column with no cards is enough. */
function column(overrides: Partial<StageDto> = {}): StageWithTasks {
  // `tasks: []` — a column with no cards is enough, and the type still requires
  // the field even though nothing reads it since the board went.
  return { tasks: [], stage: stage(overrides) };
}

/** The four-column board the components' fixtures use, `sortOrder` 0..3. */
function board(
  over: Record<string, Partial<StageDto>> = {},
): StageWithTasks[] {
  return [
    column({ slug: "backlog", label: "Backlog", sortOrder: 0, ...over.backlog }),
    column({ slug: "research", label: "Research", sortOrder: 1, ...over.research }),
    column({ slug: "doing", label: "Doing", sortOrder: 2, ...over.doing }),
    column({ slug: "done", label: "Done", sortOrder: 3, ...over.done }),
  ];
}

/** A Skill-bearing column, spelled through the real field name. */
function withSkill(name: string): Partial<StageDto> {
  return { onEnterSkill: name };
}

describe("nextStepSlugs — the graph's slug list", () => {
  it("reads the configured edges in the ROW'S order, not re-sorted", () => {
    // The author of the row decided this order (spec §7.1); re-sorting it here
    // would put a second opinion on a fact the data already carries.
    const columns = board({ backlog: { nextSlugs: ["done", "research"] } });
    expect(nextStepSlugs(columns, columns[0]!.stage)).toEqual(["done", "research"]);
  });

  it("falls back to the column at sortOrder + 1 when nextSlugs is NULL", () => {
    // UNCONFIGURED is not "leads nowhere": an install that predates the graph
    // keeps its launch button. This is the case a `??` handles and a `||` also
    // handles, so it proves nothing on its own — the `[]` case below is the one
    // that tells them apart.
    const columns = board();
    expect(nextStepSlugs(columns, columns[0]!.stage)).toEqual(["research"]);
  });

  it("yields NOTHING for nextSlugs: [] and does NOT fall through to sortOrder + 1", () => {
    // THE case. `[]` is "configured, leads nowhere" — an explicit stop. A
    // truthy/falsy fallback (`nextSlugs || fallback`) treats an empty array as
    // absent and manufactures the edge the person deleted.
    const columns = board({ backlog: { nextSlugs: [] } });
    expect(nextStepSlugs(columns, columns[0]!.stage)).toEqual([]);
  });

  it("yields NOTHING when nextSlugs is NULL and there is no column above", () => {
    // The LAST column of an unconfigured board has no `sortOrder + 1`. An empty
    // list here is the same answer `[]` gives one layer up, and the runtime's
    // "no next stage" close is the same close either way.
    const columns = board();
    expect(nextStepSlugs(columns, columns[3]!.stage)).toEqual([]);
  });

  it("reports an edge whose row the columns do not hold", () => {
    // The slug survives even though it resolves to nothing: the detail modal
    // KEEPS such an edge, because its skipped-column note is the surface that
    // explains the stale read to the person who clicks it.
    const columns = board({ backlog: { nextSlugs: ["ghost"] } });
    expect(nextStepSlugs(columns, columns[0]!.stage)).toEqual(["ghost"]);
  });

  it("yields NOTHING for a board that was never loaded", () => {
    // `undefined` is "never read", not "no columns", and neither proves a next
    // column exists. Inventing one is how an automation fires on a guess.
    expect(nextStepSlugs(undefined, stage())).toEqual([]);
    expect(nextStepSlugs([], stage())).toEqual([]);
  });
});

describe("nextStepOf — the primary next step as a launch destination", () => {
  it("takes the FIRST configured edge and carries its row's fields", () => {
    // The first entry is the primary (spec §7.1), and the destination is the
    // whole row the launch needs: the Skill, the label the sentence names, and
    // the column's extra prompt — all from the SAME row, so a launch cannot
    // disagree with the column it was aimed at (ADR 0098).
    const columns = board({
      backlog: { nextSlugs: ["doing", "research"] },
      doing: withSkill("implement"),
    });
    expect(nextStepOf(columns, columns[0]!.stage)).toEqual({
      slug: "doing",
      label: "Doing",
      onEnterSkill: "implement",
      promptPrefix: null,
    });
  });

  it("resolves the sortOrder + 1 fallback into a real destination", () => {
    const columns = board({ research: withSkill("research") });
    expect(nextStepOf(columns, columns[0]!.stage)).toEqual({
      slug: "research",
      label: "Research",
      onEnterSkill: "research",
      promptPrefix: null,
    });
  });

  it("carries the next column's extra prompt", () => {
    // T5 is the reason this field is on the destination at all: the chain is
    // Skill A → Skill B → Skill C, EACH with its own column prose. A derivation
    // that dropped it would rebuild the bug T5 fixed, one hop deeper.
    const columns = board({
      research: { ...withSkill("implement"), promptPrefix: "Scope it first." },
    });
    expect(nextStepOf(columns, columns[0]!.stage)?.promptPrefix).toBe("Scope it first.");
  });

  it("yields NOTHING for nextSlugs: []", () => {
    const columns = board({ backlog: { nextSlugs: [] } });
    expect(nextStepOf(columns, columns[0]!.stage)).toBeUndefined();
  });

  it("yields NOTHING for an edge whose row the columns do not hold", () => {
    // The pill's own rule, and the reason it differs from `nextStepSlugs`: a
    // pill has no note to fall back on, so an unresolvable edge would be a
    // control whose click moves nothing while the sentence explaining it sits
    // on a different surface entirely.
    const columns = board({ backlog: { nextSlugs: ["ghost"] } });
    expect(nextStepOf(columns, columns[0]!.stage)).toBeUndefined();
  });

  it("yields NOTHING for a board that was never loaded", () => {
    expect(nextStepOf(undefined, stage())).toBeUndefined();
  });
});

describe("nextStepOf — the Archive is never a launch destination", () => {
  // ADR 0124's headline is "the Archive starts nothing", and the hand-clicked door
  // (the card's pill, the detail modal's step buttons) has NO Rust advice call in its
  // path — so `startsNothing` never reaches it the way it reaches the Auto-chain.
  // The one mechanism that does reach it is the destination's own `launches` field,
  // already obeyed by `store/taskLaunch` for `SAVE_ONLY` and for the advice.
  //
  // WHAT THIS DOES NOT DO is suppress the Archive from the graph. `nextSlugs: null`
  // means UNCONFIGURED, adjacency is what that means (`sortOrder + 1`), and Rust's
  // `edges.rs::forward_reachable` implements the same rule — a TS-only exception would
  // be the exact Rust/TS divergence both headers forbid, and it would show a control
  // whose move Rust then refuses under `board_strict`. The hazard also predates the
  // Archive: any column a person adds lands at `MAX + 1` and becomes `done`'s fallback
  // neighbour by design. So the graph answer stands and the LAUNCH answer changes.
  //
  // The fixture is the SEED, spelled the way the database spells it: five defaults at
  // `sort_order` 0..4 plus the Archive at `MAX + 1` = 5, and `next_slugs` NULL on every
  // one of them — `seed_default_stages` and `seed_archive_stage` both insert a column
  // list that omits `next_slugs`, and its `gate()` does no backfill, so a seeded column
  // holds NULL. That is why the pill resolves `done → archive` on a board nobody ever
  // drew an edge on.
  const seed = (over: Record<string, Partial<StageDto>> = {}): StageWithTasks[] => [
    column({ slug: "backlog", label: "Backlog", sortOrder: 0, ...over.backlog }),
    column({ slug: "research", label: "Research", sortOrder: 1, ...over.research }),
    column({ slug: "approved", label: "Approved", sortOrder: 2, ...over.approved }),
    column({ slug: "doing", label: "Doing", sortOrder: 3, ...over.doing }),
    column({ slug: "done", label: "Done", sortOrder: 4, ...over.done }),
    column({
      slug: ARCHIVE_STAGE_SLUG,
      label: "Archive",
      sortOrder: 5,
      ...over[ARCHIVE_STAGE_SLUG],
    }),
  ];
  const done = (columns: StageWithTasks[]): StageDto => columns[4]!.stage;

  it("the seeded `done` pill lands on the Archive, and says it starts nothing", () => {
    const columns = seed();
    // The graph answer is UNCHANGED — the Archive really is `done`'s neighbour, and
    // pretending otherwise is the divergence this file's header refuses.
    expect(nextStepSlugs(columns, done(columns))).toEqual([ARCHIVE_STAGE_SLUG]);
    // The launch answer is the one that changes.
    expect(nextStepOf(columns, done(columns))).toEqual({
      slug: ARCHIVE_STAGE_SLUG,
      label: "Archive",
      onEnterSkill: null,
      promptPrefix: null,
      launches: false,
    });
  });

  it("a DRAWN `done → archive` edge says the same thing — configured and fallback agree", () => {
    // The two routes to the same column must not disagree about whether arriving
    // there starts a Session. One is the fallback this file refuses to special-case,
    // the other is a person's own edge; both land in the Archive.
    const columns = seed({ done: { nextSlugs: [ARCHIVE_STAGE_SLUG] } });
    expect(nextStepOf(columns, done(columns))).toEqual({
      slug: ARCHIVE_STAGE_SLUG,
      label: "Archive",
      onEnterSkill: null,
      promptPrefix: null,
      launches: false,
    });
  });

  it("the flag rides the Archive edge even when the Archive is not the head", () => {
    // `done` points at `archive` and somewhere else: the pill takes the HEAD, so the
    // pill starts nothing. The modal's second button is a different destination and
    // is unaffected — the rule is about the destination resolved, not the row.
    const columns = seed({
      done: { nextSlugs: [ARCHIVE_STAGE_SLUG, "research"] },
      research: { sortOrder: 1 },
    });
    expect(nextStepOf(columns, done(columns))?.slug).toBe(ARCHIVE_STAGE_SLUG);
    expect(nextStepOf(columns, done(columns))?.launches).toBe(false);
  });

  it("a NON-Archive destination keeps `launches` absent — it still launches", () => {
    // The other half of the claim, and the one that keeps the change surgical: the
    // key stays exactly as absent as it was for every column the graph points at.
    // Asserted with `in` and not `toBeUndefined`, because `toEqual` cannot tell a
    // missing key from one set to `undefined` — a pin that cannot fail is the shape
    // this repo refuses.
    const columns = seed();
    const destination = nextStepOf(columns, columns[3]!.stage)!;
    expect(destination).toEqual({
      slug: "done",
      label: "Done",
      onEnterSkill: null,
      promptPrefix: null,
    });
    expect("launches" in destination).toBe(false);
  });

  it("keys off the SLUG and not the label — a column labelled Archive is user data", () => {
    // The same discriminator `TaskColumn.tsx`'s condensed arm uses, and for the same
    // reason: `rename_stage` writes `label` alone, so a person's column called
    // "Archive" is a column like any other and still launches.
    const columns = [
      column({ slug: "done", label: "Done", sortOrder: 0 }),
      column({ slug: "graveyard", label: "Archive", sortOrder: 1 }),
    ];
    const destination = nextStepOf(columns, columns[0]!.stage)!;
    expect(destination.slug).toBe("graveyard");
    expect("launches" in destination).toBe(false);
  });
});
