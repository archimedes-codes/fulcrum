import { describe, expect, it } from "vitest";

/**
 * THE ACCENT ROLE GATE — nothing paints `--color-accent` as TEXT, and the accent
 * is never itself a SURFACE.
 *
 * ---------------------------------------------------------------------------
 * WHY A GATE AT ALL: THE DRIFT WAS SILENT, NOT VISIBLE
 * ---------------------------------------------------------------------------
 *
 * Nothing in the suite asserted anything about `--color-accent` except hex
 * EQUALITY inside `MEANINGFUL_TOKENS` (`themeTokens.test.ts:311`), and that gate
 * loops `RAMP_BLOCKS` (`themeTokens.test.ts:400-411`) so it can never see a light
 * block (see `it` 4 below — zero light readings declare a ramp token, which is
 * what makes widening `RAMP_BLOCKS` a no-op rather than a fix). The accent
 * therefore drifted into a role NO palette in this set documents, across six light
 * readings, with nothing red anywhere. This file lands the fence.
 *
 * ---------------------------------------------------------------------------
 * WHY THE GATE PINS A ROLE AND NOT A RATIO
 * ---------------------------------------------------------------------------
 *
 * Because this app's own ledger rejects the ratio. The palette spec rows carry 97
 * `expiresAt: 4.5` exemptions for the de-emphasis ladder, and `everforest.ts`
 * exempts `color-foreground-subtle` at floor 2.55 and `color-foreground-subtlest`
 * at 2.11 — the light reading's own reason being that it "*cannot be lifted to 4.5
 * without becoming the body copy*". A 4.5 gate on the accent would assert a bar
 * the codebase already refuses, in the one file whose whole job is to refuse it.
 * So: (a) the accent TEXT utility has zero consumer sites under `src/`, and (b)
 * the accent never EQUALS a surface token in its own block. Both are statements
 * about what the token IS FOR, which is what actually drifted.
 *
 * NOT DONE HERE, deliberately: `color-accent` is NOT added to
 * `GRADED_TEXT_TOKENS`, `RAMP_BLOCKS` is NOT widened, `SURFACE_TOKEN_PATTERN` is
 * NOT widened, and no `MEANINGFUL_TOKENS` distinctness gate is added (18 distinct
 * duplicate-hex combinations exist today, so one would need an 18-entry allow-list
 * on day one).
 *
 * AND THE NEW ROLE IS UNGATED TOO, stated rather than left to be discovered: with
 * the text role retired, the accent is understood as a FILL, and its contrast AS A
 * FILL is gated by nothing in this suite — no assertion here compares the accent
 * against a plane it is painted on. `scripts/palette-preview.mjs` is the tool that
 * measures it (it renders the accent on both deciding planes and computes the two
 * numbers); it is a harness to be LOOKED AT, not a gate, so a regression in
 * accent-on-plane contrast lands red nowhere.
 *
 * ---------------------------------------------------------------------------
 * THE TWO IDIOMS THIS FILE COPIES, and why they are not optional
 * ---------------------------------------------------------------------------
 *
 * (1) THE FORBIDDEN NAME IS CONSTRUCTED, NEVER SPELLED. The sweep in `it` 1 walks
 *     every text file under `src/` — and `src/lib/accentRole.test.ts` is one of
 *     them. A gate that spelled the utility name in its own prose would BE the
 *     file that keeps the sweep non-empty, and would then need a hole cut for
 *     itself to pass: a gate the size of its own exception. The precedent is
 *     `DEAD_ROW_KIND_PREFIX = "traje" + "ctory"` (`themeTokens.test.ts:818`), whose
 *     comment says exactly this, and whose non-vacuity test asserts the file
 *     really is word-free. `it` 1 does the same for this file. Every message and
 *     every probe below interpolates the CONSTRUCTED constant, so the name appears
 *     at runtime and nowhere on disk in this file.
 *
 * (2) `node:fs` COMES THROUGH A COMPUTED SPECIFIER. This app ships no `@types/node`,
 *     so `import … from "node:fs"` does not typecheck and `pnpm build` fails. The
 *     idiom is `const NODE_FS = "node:" + "fs"` (`themeTokens.test.ts:828`).
 */

import { cssReader, listPaletteSpecs, readCssFile, stripComments } from "./paletteTestKit";
import { paletteClass, themeClassNames } from "./palettes";
import { SURFACE_TOKEN_PATTERN } from "./paletteSpec";
import { createSourceSweep } from "./sourceSweep";

/** The utility whose text role is retired. Assembled from halves — see idiom (1). */
const FORBIDDEN = "text-" + "accent";

/**
 * The three FILL utilities this gate deliberately does NOT gate, built from a
 * prefix list plus a constructed tail for the SAME reason `FORBIDDEN` is
 * constructed — idiom (1). The reason is not stylistic here: Tailwind v4 derives
 * its sources from the CWD and scans every `.ts` under `src/`, THIS FILE INCLUDED,
 * so a utility name spelled whole anywhere in it — in a `className`, in a string,
 * or in a sentence of PROSE — is compiled into the SHIPPED stylesheet. A comment
 * that spelled the three names to say "nothing uses these" would therefore be the
 * one thing in the repo that uses them, and the sheet would ship three accent
 * fills on the strength of the sentence denying them. Measured on the built sheet
 * before the assertion in `it` 1 existed: all three utilities were present, from
 * this file's prose alone, and all three are absent on `main`. `it` 1 asserts the
 * names stay unspellable HERE, so the trap cannot reopen quietly.
 */
const ACCENT_TAIL = "accent";
const UNGATED_FILL_UTILITIES = ["bg-", "border-", "ring-"].map(
  (prefix) => prefix + ACCENT_TAIL,
);

/** See idiom (2). */
const NODE_FS = "node:" + "fs";

const { readdirSync } = (await import(NODE_FS)) as {
  readdirSync: (path: string, options: { recursive: true; encoding: string }) => string[];
};

/** Write/delete, for the non-vacuity probe in `it` 1. Same computed specifier. */
const fs = (await import(NODE_FS)) as unknown as {
  writeFileSync: (path: string, data: string) => void;
  rmSync: (path: string, options?: { force?: boolean; recursive?: boolean }) => void;
  mkdirSync: (path: string, options?: { recursive?: boolean }) => void;
};

/** Reads go through the SWEEP READER for the reason `themeTokens.test.ts:831-843`
 *  gives: this file lists `src/` and opens every path in a later loop, and vitest
 *  runs test FILES concurrently across workers, so a listed path can be deleted
 *  between the listing and the open by another worker's `finally` (the live palette
 *  guard writes `src/styles/guardprobe.css`, which this sweep picks up).
 *  `named()` for a path a LITERAL names — missing there is a broken gate, not a
 *  moving tree, so it throws. `listed()` for a path that came out of the walk —
 *  missing there means it is gone, so it is skipped and RECORDED. */
const sweep = createSourceSweep();
const readListed = (file: string): string => sweep.listed(file) ?? "";
const readNamed = (file: string): string => sweep.named(file);

/**
 * Remove comments from a TS/TSX/CSS source, so a class name that appears only in
 * PROSE is not counted as a consumer.
 *
 * COPIED FROM `themeTokens.test.ts:877` — this repo DUPLICATES this helper per
 * test file rather than exporting it. COUNT IT, DO NOT RECALL IT: the census is
 * `grep -rln 'const stripJsComments' src/ | wc -l`, which prints 14 at this
 * writing (this gate is the 14th; `main` had 13), and that command — not the
 * number — is what stays true when the next copy lands. This file follows the
 * duplication rather than starting an export of its own. The `/* … *\/` arm is what
 * makes it work on the `.css` files this sweep includes, which matters here
 * specifically: FOUR
 * comments under `src/styles/` already quote this utility by name (two in
 * `catppuccin.css`, one each in `dracula.css` and `everforest.css`) as durable
 * history of the role. Without the strip the gate could never pass, and with it
 * those comments stay exactly where they are.
 *
 * THE KNOWN BLIND SPOT, stated rather than implied: block comments and WHOLE-LINE
 * `//` are dropped, a TRAILING `// note` is NOT — telling a comment from a
 * `"https://…"` string needs a real parser and this repo ships none.
 * `themeTokens.test.ts:1320-1349` measures the same gap and handles it by asserting
 * that no trailing comment in its governed files names a utility. `it` 1 does the
 * same over THIS gate's swept set, so the blind spot cannot start mattering
 * silently. It is NOT fixed here.
 */
const stripJsComments = (source: string): string =>
  source
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .split("\n")
    .filter((line) => !/^\s*\/\//.test(line))
    .join("\n");

/** Text files under a directory, recursively. `.css` is in scope alongside
 *  `.ts`/`.tsx` because a CSS file can carry the utility in a selector or a
 *  `@apply`, and the extension filter is here so a future font or image cannot
 *  turn this sweep into a binary read. */
const textFilesUnder = (dir: string): string[] =>
  readdirSync(dir, { recursive: true, encoding: "utf8" })
    .filter((p) => /\.[cm]?[jt]sx?$|\.css$/.test(p))
    .map((p) => `${dir}/${p}`);

/** The predicate, over TEXT (not a path): does this source use the accent as text? */
const namesAccentAsText = (text: string): boolean => stripJsComments(text).includes(FORBIDDEN);

/**
 * The consumers in a LIST of paths — extracted as a pure function over the list so
 * the non-vacuity probe in `it` 1 can drive THIS predicate, the one that guards,
 * over a listing it controls. A vacuity check over a second copy of a scanner is
 * decoration; `tauriBoundary.test.ts`'s one-predicate-used-twice lesson.
 *
 * A path that vanished since the listing contributes nothing and lands in
 * `sweep.skipped()` — see `sourceSweep.ts`. */
const accentTextConsumersIn = (files: readonly string[]): string[] =>
  files.filter((file) => namesAccentAsText(readListed(file)));

/* -------------------------------------------------------------------------- *
 * THE 13 READINGS, DERIVED FROM THE REGISTRY
 * -------------------------------------------------------------------------- */

const SPECS = await listPaletteSpecs();

const escapeRegExp = (value: string): string =>
  value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** The selector for a registry reading (`theme-x-dark` → `.theme-x-dark`). */
const selectorFor = (className: string): string => `.${className}`;

/** A stylesheet as the kit's reader, COMMENTS STRIPPED FIRST — `cssReader` runs
 *  `block()` on the text as given, and a selector can be named in PROSE long
 *  before any block opens (`themeTokens.test.ts`'s `readerFor`, same reason). */
const readerFor = (path: string) => cssReader(stripComments(readCssFile(path)));

/** Which file declares a reading's block, by asking the spec rows. An UNOWNED
 *  reading throws rather than falling back to the base file: reading the wrong
 *  file is how `block()` returns tokens the block never declared. */
const fileForReading = (selector: string): string => {
  const owner = SPECS.find((spec) =>
    (["light", "dark"] as const).some(
      (mode) => selectorFor(paletteClass(spec.id, mode)) === selector,
    ),
  );
  if (!owner) {
    throw new Error(
      `${selector} is a reading the registry offers but no row in src/lib/palettes/ owns, ` +
        `so this gate cannot know which CSS file declares it`,
    );
  }
  return owner.cssFile;
};

/** One graded block: its selector, and its declarations as `name -> value`. */
type Block = { name: string; values: Record<string, string> };

/** Every reading the registry can apply, each read from the CSS file its own spec
 *  row names. DERIVED, not listed — a Palette that ships a reading joins this loop
 *  the moment it is registered, which is the defect the `themeTokens.test.ts:380-410`
 *  derivation exists to close. `@theme` and `.dark` are NOT here: this gate is about
 *  palette readings, and `it` 4 explains why the base layers are a different case. */
const READINGS: Block[] = themeClassNames().map((className) => {
  const selector = selectorFor(className);
  const reader = readerFor(fileForReading(selector));
  const body = reader.block(new RegExp(`^${escapeRegExp(selector)}\\s*\\{`, "m"));
  return { name: selector, values: reader.values(body) };
});

/** The LIGHT palette readings — those the class model puts on a light plane.
 *  `@theme` is deliberately NOT one of them even though it is the classless light
 *  reading (`themeTokens.test.ts:20-26`), because `@theme` DOES ship a thinking
 *  ramp; including it would make `it` 4 assert a falsehood about the world. */
const LIGHT_READINGS = READINGS.filter((block) => block.name.endsWith("-light"));

/**
 * The accent-equals-a-surface detector, over a LIST of blocks, for the same reason
 * `accentTextConsumersIn` is a function over a list: `it` 2 drives the guard itself
 * over a synthetic block to prove it fires.
 *
 * LITERALS ONLY — a value is compared with `===`, and `var()` / `color-mix()` are
 * NEVER RESOLVED. Resolution would flag `everforest.css`'s
 * `--color-terminal-bright-blue: var(--color-accent)`, which is legitimate and
 * points the CORRECT direction (a terminal hue that rides the accent, not a plane
 * that eats it). The limit is real and stated: an accent declared as `var()` into a
 * surface token would slip through this gate. `@theme`
 * (`var(--color-sky-50)`) and `.dark` (`color-mix(...)`) are exactly that shape and
 * are not graded here anyway.
 *
 * The surface set is `SURFACE_TOKEN_PATTERN` (`paletteSpec.ts:48-49`) rather than a
 * re-declared list, so the two cannot drift. KNOWN GAP, stated not fixed: that
 * regex does NOT include `surface`, so `--color-surface` / `--color-surface-hover`
 * (`theme.css:45-46`, and `bg-surface` / `bg-surface-hover` are consumed in dozens
 * of components) are tokens this gate does not treat as a surface even though they
 * paint a plane. This gate's set is therefore THE KIT'S GRADED-SURFACE SET, not
 * "every token that paints a plane". The regex is NOT widened: it is the ladder's
 * graded-surface set and widening it re-grades the ladder across all 13 readings.
 */
const accentSurfaceCollisionsIn = (blocks: readonly Block[]): string[] =>
  blocks.flatMap((block) => {
    const accent = block.values["color-accent"];
    if (accent === undefined) return [];
    const shared = Object.entries(block.values)
      .filter(([name, value]) => SURFACE_TOKEN_PATTERN.test(name) && value === accent)
      .map(([name]) => name);
    return shared.length === 0
      ? []
      : [`${block.name}: ${accent} == ${shared.join(", ")}`];
  });

describe("the accent role (--color-accent)", () => {
  it("paints the accent as text nowhere under src/ (the role is retired)", () => {
    /* ---- non-vacuity FIRST, so the red run below carries its own proof ---- *
     * Two different reds are possible here and they must not be confusable. The
     * gate is red on the base commit because two components still use the utility;
     * it would ALSO be red — for a much worse reason — if the sweep read nothing or
     * the detector matched nothing. Running the probe first separates them by
     * MESSAGE: a broken detector fails on "the detector did not report a planted
     * site" and never reaches the consumer list, so a red whose message NAMES
     * consumers is a red in which the detector really observed them.
     *
     * THE PROBE LIVES IN `.tmp/`, NOT IN `src/`, for the reason
     * `classNameConvention.test.ts:330-352` and `layerBoundary.test.ts:349-363`
     * both give: `.tmp/` is gitignored and outside `src/`, so a probe can never
     * become a fake component in the tree this guard grades. Writing into `src/`
     * instead would drop a `.tsx` into the five concurrent sweeps that walk `src/`
     * (`themeTokens`, `tauriBoundary`, `tauriBarrel`, `classNameConvention`,
     * `paletteCompleteness`), and `classNameConvention`'s SOURCES filter is
     * "`.tsx` OR `.ts`, non-test, under `src/`" with an offender list that must
     * `toEqual(BASELINE)` — a composed probe would make that green file red.
     *
     * THE PROBE'S TEXT SPELS THE LITERAL, and that is safe ONLY because the `finally`
     * deletes it. A probe holding the JS expression `"text-" + "accent"` would not,
     * as TEXT, contain the name a sweep for the literal is looking for, and the
     * non-vacuity check would be vacuous in exactly the way this file warns about
     * elsewhere. The literal is therefore produced at RUNTIME by interpolating the
     * constructed constant into the written source: the bytes ON DISK in the probe
     * spell the name, the bytes in THIS file never do. Hence the `finally` is not
     * tidiness — a leaked probe file would sit in `.tmp/`, and `.tmp/` is gitignored
     * precisely so that a scratch file there cannot reach a commit or the shipped
     * stylesheet. */
    const probe = ".tmp/accentRole";
    const doomed = `${probe}/Doomed.tsx`;
    /** A realistic shape — the exact shape of the two live sites. */
    const probeSource = (): string =>
      `export const ThinkingLevel = () => <span className="${FORBIDDEN} font-mono" />;\n`;

    // The swept set, pinned before the conclusion: a `filter` over an empty listing
    // is an empty list, which would satisfy the gate for the wrong reason. Taken
    // BEFORE the probe exists, and the probe is in `.tmp/` anyway, so the listing
    // this gate grades never contains a file this test wrote.
    const files = textFilesUnder("src");
    expect(files.length, "the sweep found almost nothing to read").toBeGreaterThan(100);
    expect(files.some((f) => f.endsWith("accentRole.test.ts"))).toBe(true);

    fs.mkdirSync(probe, { recursive: true });
    fs.writeFileSync(doomed, probeSource());
    sweep.resetSkipped();
    try {
      // The probe really does spell the name on disk, unstripped. Without this the
      // check below could be satisfied by a probe whose content was the expression.
      expect(
        readNamed(doomed),
        "the probe file must contain the utility name as literal text",
      ).toContain(FORBIDDEN);

      // Drive the REAL predicate over a listing this test controls: one clean real
      // file and one doomed probe. The doomed one must be reported.
      const real = "src/lib/paletteSpec.ts";
      const reported = accentTextConsumersIn([real, doomed]);
      expect(
        reported,
        `the detector did not report a planted ${FORBIDDEN} site — the gate is vacuous`,
      ).toEqual([doomed]);
      expect(sweep.skipped(), "nothing has vanished yet").toEqual([]);

      // And it stays quiet on a file that does not name it, so the report above is
      // a detection and not an "everything is a hit".
      expect(namesAccentAsText(readNamed(real)), `${real} unexpectedly names it`).toBe(false);

      // THIS file must not contain the name it gates on, or its own sweep cannot
      // pass and the gate needs a hole the size of the gate (`themeTokens.test.ts`
      // asserts the same about its own subject file, for the same reason).
      const selfSource = readNamed("src/lib/accentRole.test.ts");
      expect(
        namesAccentAsText(selfSource),
        "this file must not contain the name it gates on, or its own sweep cannot pass",
      ).toBe(false);

      // AND THE FILL NAMES MUST STAY UNSPELLABLE HERE — a different reader than this
      // sweep, the same self-reference. Tailwind v4 scans every `.ts` under `src/`,
      // this file included, and compiles any whole utility name it finds into the
      // SHIPPED stylesheet, prose included. Spelling the three ungated fill
      // utilities here to say they are unused would mint three accent fills in
      // `dist/` from the sentence denying them, and would make a later `grep` for
      // those names find a "consumer" that is this comment. Measured: all three were
      // in the built sheet before this assertion existed, and all three are absent on
      // `main`. See the comment on `UNGATED_FILL_UTILITIES`.
      const spellableFills = UNGATED_FILL_UTILITIES.filter((name) =>
        selfSource.includes(name),
      );
      expect(
        spellableFills,
        `this file spells ${spellableFills.join(", ")} whole — Tailwind's source scan ` +
          `compiles it into the shipped stylesheet from this file's prose, which is the ` +
          `silent drift this branch exists to close; build the name from a prefix and ` +
          `the constructed ${ACCENT_TAIL} tail instead`,
      ).toEqual([]);

      // THE BLIND SPOT, measured not assumed: the stripper cannot see a trailing
      // `// note`. That gap is only harmless while no trailing comment in the swept
      // set names the utility, so look for exactly that and name the file if it ever
      // appears. (Over a swept set this size a URL in a comment is common enough
      // that the `//` test alone would be noise; what is asserted is a name to the
      // RIGHT of the `//`.)
      const UTILITY = new RegExp(`${FORBIDDEN}\\b`);
      const blindSpots = files.flatMap((file) => {
        const lines = stripJsComments(readListed(file))
          .split("\n")
          .filter((line) => {
            const at = line.indexOf("//");
            return at >= 0 && UTILITY.test(line.slice(at));
          });
        return lines.map((line) => `${file}: ${line.trim()}`);
      });
      expect(
        blindSpots,
        `a trailing // comment names ${FORBIDDEN}, which stripJsComments cannot see — ` +
          `the consumer gate below would then be reading prose as a consumer`,
      ).toEqual([]);
    } finally {
      fs.rmSync(probe, { force: true, recursive: true });
      sweep.resetSkipped();
    }

    /* ------------------------------ THE GATE ------------------------------ *
     * Zero consumer sites. Two exist on the base commit — a `className` entry in
     * `SubagentDelegatingCard.tsx`'s metadata parts and a `<span>` in
     * `SubagentDetailHost.tsx` — and retiring both is the change this fence is
     * written around. The three FILL utilities — the `bg-`, `border-` and `ring-`
     * prefixes each carrying the tail assembled in `ACCENT_TAIL` — are NOT gated:
     * they have no consumers and no objection. Their names are deliberately left
     * unbuilt in this sentence, and that is the same idiom `FORBIDDEN` is built
     * from for: Tailwind v4 scans this file as a source, so writing any one of the
     * three whole HERE would compile that utility into the shipped sheet and make
     * this very sentence the only thing in the repo that uses it — a "consumer" a
     * later grep would find and read as evidence that accent fills are in use. The
     * assertion above keeps that from reopening. And the sweep is the EXACT name,
     * so `accent-primary` in `OnboardingWorkflowsStep.tsx` — the CSS `accent-color`
     * property, a different family that is not a token consumer — is not swept up. */
    const consumers = accentTextConsumersIn(files);
    expect(
      consumers,
      `${FORBIDDEN} is still used as a text utility in: ${consumers.join(", ")} — the ` +
        `accent is not a text role in any palette in this set, and the two de-emphasis ` +
        `labels that used it belong on the neutral caption ladder their siblings use`,
    ).toEqual([]);
  });

  it("never lets the accent BE a surface token in its own block", () => {
    // The generalised form of the Rosé Pine Dawn bug: a reading that declares its
    // accent as the SAME hex as one of its own planes renders the accent invisible
    // wherever it is painted. This is the invariant that gate could not express —
    // and the reason it lives here rather than in the existing collision gate is
    // E6: that gate loops `RAMP_BLOCKS` (`themeTokens.test.ts:400-411`), which
    // admits `@theme`, `.dark`, and readings whose `extraBeyondDefault` names
    // `color-thinking-low`. ZERO light readings do (pinned by `it` 4), so the light
    // half of the cascade is invisible to it and widening it would add nothing. Do
    // not "fix" this by widening `RAMP_BLOCKS`.
    //
    // Vacuity first: the pattern has to actually match the vocabulary, and the
    // detector has to actually fire. `composer` and `chat` are the two planes the
    // deciding surfaces sit on, and they are what makes this able to catch the bug
    // at all — without them an accent that IS the chat plane reads as clean.
    expect(SURFACE_TOKEN_PATTERN.test("color-chat"), "color-chat must be a graded surface").toBe(true);
    expect(SURFACE_TOKEN_PATTERN.test("color-composer"), "color-composer must be a graded surface").toBe(true);
    // A token that shares a value but paints no plane must NOT be swept up — the
    // detector reports surfaces, not "anything with the same hex".
    expect(
      accentSurfaceCollisionsIn([
        {
          name: ".synthetic-clean",
          values: {
            "color-accent": "#f4ede8",
            "color-chat": "#fffaf3",
            "color-foreground-subtle": "#f4ede8",
          },
        },
      ]),
      "an accent equal to a NON-surface token is not this gate's subject",
    ).toEqual([]);
    expect(
      accentSurfaceCollisionsIn([
        { name: ".synthetic-doomed", values: { "color-accent": "#f4ede8", "color-chat": "#f4ede8" } },
      ]),
      "the detector cannot detect an accent that IS its own chat plane — the gate is vacuous",
    ).toEqual([".synthetic-doomed: #f4ede8 == color-chat"]);
    // And every graded block really does carry surface tokens; a block with none
    // would make the loop below pass on an unread block.
    for (const block of READINGS) {
      const surfaces = Object.keys(block.values).filter((name) =>
        SURFACE_TOKEN_PATTERN.test(name),
      );
      expect(
        surfaces.length,
        `${block.name} declares almost no graded surface token — the block was probably not read`,
      ).toBeGreaterThan(10);
    }

    // THE PASS CONDITION: no block, anywhere, whose accent IS a surface token.
    // Stated as the DESIRED invariant, so it is RED on the base commit (where
    // `.theme-rose-pine-light` declares `--color-accent: #f4ede8`, the same hex as
    // its own `--color-chat`) and GREEN once that reading's accent is re-hued to
    // `#d7827e`. It is deliberately NOT written as "the offenders are exactly
    // {rose-pine light}": that would be green today AND green after the fix, i.e.
    // vacuous in the opposite direction — a gate that cannot tell a fixed tree from
    // a broken one.
    const offenders = accentSurfaceCollisionsIn(READINGS);

    // While it is red, the red must be EXACTLY the one block E3 names. This branch
    // is consulted ONLY while the gate is failing, so it cannot help the gate pass:
    // today it pins that the single failure is Rosé Pine Dawn and its three planes
    // (`#f4ede8` is that block's `color-chat`, `color-popover-header` AND
    // `color-terminal-bg`), and after the fix it is dead code. Its value is the
    // drift signal — if a later change introduces a SECOND collision, or a different
    // one, this names it instead of letting the count speak.
    if (offenders.length > 0) {
      expect(
        offenders,
        "the accent-is-a-surface failures are expected to be exactly Rosé Pine Dawn; a second one is a new role violation",
      ).toEqual([".theme-rose-pine-light: #f4ede8 == color-chat, color-popover-header, color-terminal-bg"]);
    }

    expect(
      offenders,
      `these readings declare an accent that IS one of their own surface tokens, so the accent is not a text hue there at all: ${offenders.join(" | ")}`,
    ).toEqual([]);
  });

  it("keeps the accent declared in every reading (retiring the role orphans no token)", () => {
    // Retiring the ROLE must not become deleting the TOKEN. `--color-accent` stays
    // declared in all 13 readings on purpose: spec fidelity (each palette publishes
    // an accent and the declaration arithmetic counts it), the `MEANINGFUL_TOKENS`
    // membership in `themeTokens.test.ts:311`, and the fact that a token with no
    // text consumer still has a fill role available to it. A future cleanup that
    // drops one fails here by name.
    expect(READINGS.length, "the registry offers an unexpected number of readings").toBe(15);
    const undeclared = READINGS.filter((block) => block.values["color-accent"] === undefined).map(
      (block) => block.name,
    );
    expect(
      undeclared,
      `these readings no longer declare color-accent; retiring the text role orphans no token: ${undeclared.join(", ")}`,
    ).toEqual([]);
  });

  it("notes that a light thinking ramp would change the collision picture", () => {
    // Not documentation — a pinned FACT, and the fact is what makes `RAMP_BLOCKS`
    // the wrong place for the collision gate in `it` 2. That gate loops
    // `RAMP_BLOCKS` (`themeTokens.test.ts:400-411`), which admits `@theme`, `.dark`,
    // and any reading whose `extraBeyondDefault` names `color-thinking-low`. No
    // light reading names a ramp token, so no light reading joins it, so widening it
    // to "all light blocks" would grade a ramp that does not exist and still miss
    // every light collision. THAT is why the accent/surface invariant lives in this
    // file.
    //
    // If a light ramp is ever shipped, this reddens. Do not adjust the number: go
    // back to E6 and re-derive whether the existing gate can see light blocks after
    // all — if it can, part of this file becomes redundant and that is the
    // conversation to have. See E6 and `themeTokens.test.ts:400-411`.
    expect(LIGHT_READINGS.length, "no light reading was found to grade").toBeGreaterThan(0);
    const withRamp = LIGHT_READINGS.filter((block) =>
      Object.keys(block.values).some((name) => name.startsWith("color-thinking-")),
    ).map((block) => block.name);
    expect(
      withRamp,
      `light readings now declare a color-thinking-* ramp: ${withRamp.join(", ")} — the ` +
        `premise that makes widening RAMP_BLOCKS a no-op is gone. Re-read E6 and ` +
        `themeTokens.test.ts:400-411 before touching this assertion: the collision gate ` +
        `there may now be able to see light blocks, and this file may be partly redundant.`,
    ).toEqual([]);

    // The counter-reading, pinned so the zero above is an absence and not a blind
    // spot: dark readings DO declare a ramp, so the sweep can see one when it is
    // there.
    const rampTokens = READINGS.reduce(
      (n, block) =>
        n + Object.keys(block.values).filter((name) => name.startsWith("color-thinking-")).length,
      0,
    );
    expect(
      rampTokens,
      "no reading declares a thinking ramp at all — the detector cannot see a ramp",
    ).toBeGreaterThan(0);
  });
});
