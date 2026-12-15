#!/usr/bin/env node
/**
 * scripts/palette-preview.mjs — render EVERY Palette reading from the REAL compiled
 * stylesheet, so hue and contrast can be looked at instead of only computed.
 *
 * Why this exists: every ratio quoted about the accent-as-text defect was arithmetic
 * on declared hexes, and a hue can clear a ratio and still be wrong (Catppuccin
 * Latte's accent sits two steps from its own warning hue; Rosé Pine Dawn's was
 * literally its own chat plane, so the label rendered invisible). Nothing could be
 * LOOKED AT. This generator writes a page that reproduces the app's real markup on
 * the real sheet, and computes its own numbers IN THE PAGE.
 *
 * Three constraints, each learned by building a throwaway version that SILENTLY LIED.
 * They are the reason this file is shaped the way it is:
 *
 *  (a) THE ANCESTOR CHAIN MUST BE THE REAL ONE. The first cut put the row directly on
 *      `bg-chat`, reported the wrong plane for the directory row, and its numbers were
 *      self-consistent — so nothing looked wrong. `SubagentDelegatingCard.tsx` wraps
 *      every row in a `bg-composer` card; `SubagentDetailHost.tsx`'s header sits on
 *      `bg-chat`. BOTH structures are rendered here, and every token is graded against
 *      BOTH planes.
 *  (b) `dist/` IS GITIGNORED (.gitignore), so a fresh worktree has no stylesheet at
 *      all and a stale one is always possible. Hence: regenerate by default, build
 *      anyway when the sheet is simply missing (a wave worktree), and HARD-FAIL — not
 *      warn — when the sheet lacks a `.theme-*` block the registry says exists. That
 *      error is the only protection when two builds share one tree.
 *      MEASURED, because a step in this harness's own testing creates one: Tailwind v4
 *      auto-detects its sources from the CWD, so ANY untracked sibling copy of the
 *      build tree is scanned and its minified string literals become real utilities in
 *      the SHIPPED sheet. `mv dist dist.bak` was measured to add 71 utilities and 9 KB
 *      to `dist/assets/index-*.css`, reproducibly. The page this script writes lands in
 *      `dist/`, which IS ignored, so it perturbs nothing — verified by rebuilding with
 *      and without it and comparing bytes. Do not park a copy of `dist/` beside it.
 *      And NOTE, because it bit this file directly: Tailwind scans THIS script too, so
 *      any utility name inside it that Tailwind can resolve — a comment or a CSS literal
 *      included — ships in the app's stylesheet (measured: 4 utilities, 768 bytes, from
 *      one prose list of example class names and one collapsing-border property in the
 *      page's own CSS; re-measured today by injecting a probe name nothing else uses —
 *      the `text-fuchsia-` prefix with a shade number that exists — which then appeared
 *      as a real rule in the sheet, while the same prefix with an unresolvable shade
 *      did not. That probe is why THIS sentence does not spell it: doing so would mint
 *      it, which is the trap being described).
 *      E8 in miniature. Keep this file free of bare Tailwind utility names — including
 *      in the prose that warns about it, which is how this note had to be rewritten
 *      twice. MEASURED TODAY, because the claim needed checking: this file contributes
 *      ZERO utilities the app does not already emit — deleting it from the tree and
 *      rebuilding produces a BYTE-IDENTICAL sheet (177,534 bytes, md5 319dfffc…, both
 *      ways), i.e. every name it spells is already emitted from somewhere else. The
 *      retired accent-as-text class is now assembled at runtime for that discipline
 *      rather than for effect — see `RETIRED_TEXT_UTILITY`. And the claim that this file
 *      was "the only thing keeping the utility in the sheet" is FALSE, for a reason worth
 *      stating exactly: `.mjs` IS a source type the shipped build scans, so prose in
 *      THIS file would mint whatever it spells — which is why it spells nothing, and why
 *      deleting this file from the tree leaves the sheet byte-identical (re-measured on
 *      the current bytes, both ways: 177,534 bytes, md5 319dfffc…). The single thing
 *      emitting the retired rule today is the research doc's prose,
 *      `docs/research/surface-separation-the-fallback-adr-0096-assumed-does-not-exist.md`;
 *      neutralise that alone and the rule goes to 0 and the sheet to 177,495 bytes. The
 *      four spellings under `src/styles/` are NOT emitters — the shipped build takes no
 *      candidate from a `.css` file at all, comments included, which is what
 *      `src/styles/kanagawa.css` measures and what the build matrix here re-measured.
 *  (c) VALUES ARE NOT ALL HEX. `--color-foreground` resolves to `oklch(…)`,
 *      `--color-foreground-subtle` to `oklab(… / 0.6)`, others to `color-mix(…)`. A
 *      naive hex parser calls those unresolvable; a parser that IGNORES alpha reported
 *      default light's `foreground-subtlest` at 14.25 (`#262626` read as opaque) where
 *      the truth is 2.35 (`#262626` at 40% over `#f8f8f8`) — a ~6x inflation. So the
 *      page resolves every value through canvas (`fillStyle` + `getImageData`) and
 *      composites alpha over the backdrop walked up the real DOM.
 *
 * Usage:
 *   node scripts/palette-preview.mjs
 *     [--skip-build] [--serve] [--out <file>] [--variant <name>]...
 *     [--accent <palette-id> <mode> <hex>]... [--shot [dir]]
 *
 * `#` IN A HEX, WHEN YOU COME IN THROUGH MAKE: quote ONLY the hex
 * (`PREVIEW_ARGS="--accent rose-pine light '#d7827e'"`) or backslash-escape it
 * (`\#d7827e`). Outer single quotes are the one form that silently loses the value:
 * your shell eats them, make still passes the `#` through intact, and it is the
 * SHELL that runs the recipe — which sees the hex unquoted — that treats the bare
 * `#` as a comment and drops it. See the `PREVIEW_ARGS` note in the Makefile, which
 * carries the same correction.
 *
 * No new dependency. Plain ESM, node builtins only.
 */

import { spawnSync } from "node:child_process";
import { createRequire } from "node:module";
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, "..");

const DIST = path.join(ROOT, "dist");
const ASSETS = path.join(DIST, "assets");
const DEFAULT_OUT = path.join(DIST, "palette-preview.html");
/* NOT /tmp: on this machine /tmp is a shared tmpfs and Chrome dies writing its
 * profile there (see the --shot message). dist/ sits on the real disk. */
const DEFAULT_SHOT_DIR = path.join(DIST, "palette-shots");

const REGISTRY_TS = path.join(ROOT, "src", "lib", "palettes.ts");
const SPEC_TS = path.join(ROOT, "src", "lib", "paletteSpec.ts");
const KIT_TS = path.join(ROOT, "src", "lib", "paletteTestKit.ts");

const die = (msg) => {
  process.stderr.write(`palette-preview: ${msg}\n`);
  process.exit(1);
};

/* -------------------------------------------------------------------------- */
/* CLI                                                                        */
/* -------------------------------------------------------------------------- */

const parseArgs = (argv) => {
  const opts = {
    skipBuild: false,
    serve: false,
    out: DEFAULT_OUT,
    variants: [],
    accents: [],
    shot: null, // null = not requested; a string = the directory to write into
  };
  const need = (flag, i, n) =>
    i + n > argv.length && die(`${flag} needs ${n} argument(s)`);

  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === "--skip-build") opts.skipBuild = true;
    else if (a === "--serve") opts.serve = true;
    else if (a === "--out") need(a, i, 1), (opts.out = path.resolve(argv[++i]));
    else if (a === "--variant")
      need(a, i, 1), opts.variants.push(String(argv[++i]));
    else if (a === "--shot") {
      // The directory is optional: a bare --shot takes dist/palette-shots.
      const next = argv[i + 1];
      opts.shot = next && !next.startsWith("--") ? path.resolve(argv[++i]) : DEFAULT_SHOT_DIR;
    } else if (a === "--accent") {
      need(a, i, 3);
      const [id, mode, hex] = [argv[++i], argv[++i], argv[++i]];
      if (!/^(light|dark)$/.test(mode))
        die(`--accent mode must be "light" or "dark", got "${mode}"`);
      if (!/^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(hex))
        die(`--accent hex must look like #d7827e, got "${hex}"`);
      opts.accents.push({ id, mode, hex });
    } else die(`unknown argument "${a}" (see the header of this file)`);
  }

  if (opts.variants.length === 0) opts.variants = ["current"];
  /* Refuse a doomed flag COMBINATION before the build, not after it: `pnpm build` is
   * the expensive half of this run and `--serve --out <outside dist/>` can never
   * produce a serving page, so learning that post-build wastes a minute to say nothing
   * new. `serve()` keeps its own guard as the authoritative one. */
  if (opts.serve) {
    const relOut = path.relative(DIST, opts.out);
    if (relOut === "" || relOut.startsWith("..") || path.isAbsolute(relOut))
      die(
        `--serve serves ${path.relative(ROOT, DIST)}/ and cannot serve --out ` +
          `"${path.relative(ROOT, opts.out)}", which is outside it. Drop --out or drop --serve.`,
      );
  }
  const seen = new Set();
  for (const v of opts.variants) {
    if (seen.has(v))
      die(`--variant "${v}" given twice — the two states must be nameable apart`);
    /* The variant becomes a CLASS, and a `--accent` override selects on it
     * (`.stage.<variant>.theme-<id>-<mode>`). A name carrying a dot or a space —
     * `before.fix` — still renders as a stage class, but the override rule then means
     * "an element with class `before` AND class `fix`", which no stage has: the page
     * prints the override in its lede and shows the UNCHANGED colour. That is the
     * silently-dead-rule failure this script refuses everywhere else (see the
     * `--accent` registry check in `main`), so refuse the name here, at parse time,
     * where the fix is one flag rather than a hunt through a plausible-looking page.
     * The allowed shape is a plain CSS ident, which is also a safe filename stem for
     * `--shot`. */
    if (!/^[A-Za-z_][A-Za-z0-9_-]*$/.test(v))
      die(
        `--variant "${v}" is not usable as a CSS class name (use a plain identifier: ` +
          `letters, digits, "_" and "-", not starting with a digit). The variant becomes a ` +
          `stage class AND the scope of any --accent override, so a name with a dot or a ` +
          `space would leave the override selecting nothing while the page still printed it.`,
      );
    seen.add(v);
  }

  // Every override must name a reading the registry actually has. Checked in main(),
  // once the registry is parsed — see `assertOverridesResolve` there. An override for a
  // reading that does not exist would be a silently dead CSS rule.
  return opts;
};

const opts = parseArgs(process.argv.slice(2));

/* -------------------------------------------------------------------------- */
/* The reading list — from the REGISTRY, never invented                       */
/* -------------------------------------------------------------------------- */

/**
 * Parse `PALETTE_REGISTRY` out of `src/lib/palettes.ts` as TEXT.
 *
 * A plain `.mjs` has no business importing a `.ts`, so the registry is read the way
 * the rest of `scripts/` reads source: with a regex over the file. `id:` is sometimes
 * a bare identifier (`DEFAULT_PALETTE_ID`) rather than a string literal, so a bare
 * name is resolved against the file's own `const <NAME> = "…"` declarations.
 */
const readRegistryFromText = () => {
  const src = fs.readFileSync(REGISTRY_TS, "utf8");
  const start = src.indexOf("const PALETTE_REGISTRY");
  if (start < 0) die(`${REGISTRY_TS} no longer declares PALETTE_REGISTRY`);
  const end = src.indexOf("] as const", start);
  if (end < 0) die("PALETTE_REGISTRY no longer ends with `] as const`");
  const body = src.slice(start, end);

  const literal = (name) => {
    const m = src.match(new RegExp(`const ${name}\\s*=\\s*"([^"]+)"`));
    return m ? m[1] : null;
  };

  const readings = [];
  for (const chunk of body.split(/\n\s*\{\n/).slice(1)) {
    const idRaw = chunk.match(/\bid:\s*([A-Za-z_$][\w$]*|"[^"]+")/);
    const modesRaw = chunk.match(/\bmodes:\s*\[([^\]]*)\]/);
    if (!idRaw || !modesRaw) continue;
    const id = idRaw[1].startsWith('"')
      ? idRaw[1].slice(1, -1)
      : (literal(idRaw[1]) ?? die(`registry id "${idRaw[1]}" is neither a literal nor a known const`));
    const modes = [...modesRaw[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
    if (modes.length === 0) die(`registry entry "${id}" declares no modes`);
    for (const mode of modes) readings.push({ id, mode });
  }
  if (readings.length === 0) die("the registry parse found no readings at all");
  return readings;
};

/**
 * The clean TS import, VERIFIED HERE rather than assumed: Node >= 22.18 strips types
 * on `import()` of a `.ts` file, and `palettes.ts` has zero imports, so the registry
 * CAN be loaded for real. It is used as a CROSS-CHECK on the text parse, never as the
 * authority — on an older Node (or once `palettes.ts` gains an import) the load
 * throws, and the text parse stands alone. A disagreement between the two is an error:
 * one of them is lying about what the app ships.
 */
const crossCheckRegistry = async (textReadings) => {
  let loaded;
  try {
    ({ PALETTES: loaded } = await import(pathToFileURL(REGISTRY_TS).href));
  } catch {
    return "registry import unavailable here (Node cannot strip this .ts) — text parse only";
  }
  const fromTs = loaded.flatMap((p) => p.modes.map((mode) => `${p.id}:${mode}`)).sort();
  const fromText = textReadings.map((r) => `${r.id}:${r.mode}`).sort();
  if (fromTs.join(",") !== fromText.join(","))
    die(
      `the registry IMPORT (${fromTs.join(", ")}) disagrees with the TEXT PARSE ` +
        `(${fromText.join(", ")}). One of them is wrong about what ships — fix the parse.`,
    );
  return `registry cross-checked against the live import (${fromTs.length} readings)`;
};

/* -------------------------------------------------------------------------- */
/* The stylesheet — regenerate, then refuse to trust a stale one              */
/* -------------------------------------------------------------------------- */

const newestSheet = () => {
  if (!fs.existsSync(ASSETS)) return null;
  const sheets = fs
    .readdirSync(ASSETS)
    .filter((f) => f.endsWith(".css"))
    .map((f) => ({ f, mtime: fs.statSync(path.join(ASSETS, f)).mtimeMs }))
    .sort((a, b) => b.mtime - a.mtime);
  return sheets.length ? path.join(ASSETS, sheets[0].f) : null;
};

const runBuild = (why) => {
  process.stdout.write(`palette-preview: pnpm build (${why})\n`);
  const r = spawnSync("pnpm", ["build"], { cwd: ROOT, stdio: "inherit" });
  if (r.error) die(`could not run pnpm build: ${r.error.message}`);
  if (r.status !== 0) die(`pnpm build exited ${r.status} — the page would grade a stylesheet that does not compile`);
};

/* -------------------------------------------------------------------------- */
/* Token lists — read from the SAME files the tests grade, so neither drifts   */
/* -------------------------------------------------------------------------- */

/** `GRADED_TEXT_TOKENS`, out of the kit that owns it (src/lib/paletteTestKit.ts). */
const readGradedTextTokens = () => {
  const src = fs.readFileSync(KIT_TS, "utf8");
  const at = src.indexOf("export const GRADED_TEXT_TOKENS");
  if (at < 0) die(`${KIT_TS} no longer exports GRADED_TEXT_TOKENS`);
  const open = src.indexOf("[", at);
  const close = src.indexOf("]", open);
  const toks = [...src.slice(open, close).matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  if (toks.length === 0) die("GRADED_TEXT_TOKENS parsed empty");
  return toks;
};

/** `SURFACE_TOKEN_PATTERN`, out of the module that exports it (src/lib/paletteSpec.ts). */
const readSurfacePattern = () => {
  const src = fs.readFileSync(SPEC_TS, "utf8");
  const m = src.match(/export const SURFACE_TOKEN_PATTERN\s*=\s*(\/.*\/)\s*;/);
  if (!m) die(`${SPEC_TS} no longer exports SURFACE_TOKEN_PATTERN as a regex literal`);
  return new RegExp(m[1].slice(1, -1));
};

/* -------------------------------------------------------------------------- */
/* The page                                                                   */
/* -------------------------------------------------------------------------- */

const esc = (s) =>
  String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

/** JSON that is safe to drop inside a <script>: no `</script>` can be formed. */
const json = (v) => JSON.stringify(v).replace(/</g, "\\u003c");

/**
 * The RETIRED text utility, assembled from halves so this file contributes no
 * whole name for Tailwind's source scan to compile — the idiom
 * `src/lib/accentRole.test.ts` uses for the name it gates on, and for the reason
 * its header gives. The page below renders the PRE-FIX state, so the class has to
 * appear on the graded labels; it appears at RUNTIME, in the generated HTML, and
 * nowhere in this file's bytes.
 *
 * Stated honestly, because the obvious reason does not hold here and an inaccurate
 * one becomes an argument later: this split does NOT remove the rule from the
 * sheet. Measured — the sheet is byte-identical (177,534 bytes, md5 319dfffc…) with
 * this file present, with it rewritten as here, and with it deleted from the tree
 * outright, because every utility name this file spells is already used by a real
 * component. The retired utility's rule is NOT emitted by this file: `.mjs` is a source
 * type the shipped build scans, so prose here would mint what it spells, and this file
 * now spells nothing spellable — deleting it leaves the sheet byte-identical. What emits
 * the rule today is the research doc's prose,
 * `docs/research/surface-separation-the-fallback-adr-0096-assumed-does-not-exist.md`,
 * which names the class. Neutralise that prose alone and the rule drops to 0
 * (measured: 177,495 bytes against 177,534), while neutralising only the four spellings
 * under `src/styles/` drops nothing at all — the shipped build takes no candidate from a
 * `.css` file at all, which `src/styles/kanagawa.css` measures. So the split is the
 * discipline applied where it
 * is free, not a fix; the harness still renders the "before" state correctly, which is
 * what it is for.
 */
const RETIRED_TEXT_UTILITY = "text-" + "accent";

/**
 * The two REAL ancestor chains, verbatim in their class strings.
 *
 * `data-probe` names each graded label for the in-page measurement, and
 * `data-plane` names the token the label actually paints — the whole point of
 * constraint (a).
 */
const markup = () => `
  <div class="pagechain bg-background" data-probe="page" data-plane="--color-background">
    <!-- SubagentDetailHost.tsx: <main class="m-1 … rounded-xl bg-chat"> — the ISLAND. -->
    <div class="island m-1 rounded-xl bg-chat" data-probe="island" data-plane="--color-chat">
      <div class="plane-tag">island &mdash; <code>--color-chat</code>
        <span class="plane-why">SubagentDetailHost's <code>&lt;main class="m-1 … bg-chat"&gt;</code>; its header row declares no background, so the island shows through.</span>
      </div>

      <!-- SubagentDetailHost.tsx:141-142 — the SHEET HEADER. Declares no background of
           its own: the plane under the thinking label here IS --color-chat. -->
      <div class="sheet-header flex min-w-0 items-center gap-2 border-b border-border/50 px-4 py-2.5">
        <span class="min-w-0 truncate capitalize text-ui-base font-medium text-foreground">Explore</span>
        <span class="shrink-0 text-ui-xs text-foreground-subtle">running</span>
        <!-- MutedCaption: text-ui-xs text-foreground-subtlest — the label's own sibling. -->
        <span class="shrink-0 font-mono text-ui-xs text-foreground-subtlest">&middot; claude-haiku</span>
        <!-- THE GRADED LABEL. The real span's "hidden … sm:inline" is dropped: a
             responsive DISPLAY rule, with no bearing on ink or plane, that would make
             this probe measure a display:none element at a narrow viewport. -->
        <span class="shrink-0 font-mono text-ui-xs ${RETIRED_TEXT_UTILITY}" data-probe="label" data-role="sheet-header">thinking: high</span>
      </div>

      <!-- SubagentDelegatingCard.tsx:494 — <div class="mt-1.5 … rounded-xl bg-composer p-1.5">.
           THE COMPOSER CARD. The row is INSIDE it. -->
      <div class="composer-card mt-1.5 divide-y divide-border/50 rounded-xl bg-composer p-1.5" data-probe="composer" data-plane="--color-composer">
        <div class="plane-tag">composer card &mdash; <code>--color-composer</code>
          <span class="plane-why">SubagentDelegatingCard wraps every directory row in this <code>bg-composer</code> card. The row itself is <code>&lt;Button variant="ghost"&gt;</code> — <code>text-foreground hover:bg-hover</code>, transparent at rest — so the composer shows through.</span>
        </div>
        <div class="flex w-full flex-col">
          <button type="button" tabindex="-1"
            class="ghost-row border-0 h-auto justify-start whitespace-normal select-auto transition-none flex w-full items-start gap-2.5 rounded-lg px-2.5 py-2 text-left text-foreground"
            data-probe="row">
            <span class="flex min-w-0 flex-col gap-0.5">
              <span class="min-w-0 truncate text-ui-base font-medium">general-subagent</span>
              <!-- MutedCaption as="div" + the pushed className, exactly as metadataParts renders it. -->
              <span class="metadata flex min-w-0 items-center gap-1.5 truncate font-mono text-ui-xs text-foreground-subtlest">
                <span class="flex shrink-0 items-center gap-1.5"><span class="text-foreground-subtle">claude-haiku</span></span>
                <span class="flex shrink-0 items-center gap-1.5"><span class="opacity-50">&middot;</span><span class="${RETIRED_TEXT_UTILITY}" data-probe="label" data-role="directory-row">thinking: high</span></span>
                <span class="flex shrink-0 items-center gap-1.5"><span class="opacity-50">&middot;</span><span class="text-foreground-subtle">12.4k tok</span></span>
              </span>
            </span>
          </button>
        </div>
      </div>
    </div>
  </div>`;

/**
 * The in-page half: canvas resolution, the backdrop walk, and the tables.
 *
 * `lumOf` / `contrast` are COPIED VERBATIM from `src/lib/paletteTestKit.ts`
 * (`lumOf` at :180, `contrast` at :190) so the page reports the SAME numbers the
 * vitest gates compute. It is a copy and not an import for the same reason the
 * registry is parsed rather than imported: this generator is plain `.mjs` and the kit
 * is `.ts`. Keep the two in step by eye if the kit's definition ever changes.
 * (Its `lumOf` is WCAG 2.x relative luminance; the column is headed `L*` because that
 * is what the card calls it — it is the same figure the kit grades with.)
 */
const PAGE_JS = String.raw`
const CANVAS = document.createElement('canvas');
CANVAS.width = CANVAS.height = 1;
const CTX = CANVAS.getContext('2d', { willReadFrequently: true });

/* CONSTRAINT (c). The canvas 'fillStyle' setter accepts #rgb/#rgba/#rrggbbaa and REJECTS anything else
 * by leaving the property untouched — so a sentinel tells us whether the value parsed,
 * and getImageData hands back the sRGB bytes Chrome really resolved for oklch(),
 * oklab(… / a) and color-mix(…). No hex parser is involved, so nothing can silently
 * read an alpha-bearing value as opaque (the 14.25-vs-2.35 trap).
 *
 * ONE MEASURED COST, stated so nobody chases it as a bug: getImageData returns ALPHA
 * QUANTISED TO 8 BITS, so a declared /0.9 comes back as 230/255 = 0.90196. On an
 * alpha-bearing token that is up to 1/255 in a channel and up to ~0.08 in a ratio —
 * rose-pine light's foreground-subtle reads 5.52 here where float arithmetic on the
 * declared 0.9 gives 5.46. The quantised figure is the one that actually paints (a
 * real compositor works in 8 bits), so it is kept; recovering the exact float would
 * mean parsing the value, which is the thing this function exists to avoid. Ratios
 * here are therefore good to about +-0.08 on alpha-bearing tokens and exact on
 * opaque ones. */
const resolveRGBA = (value) => {
  const raw = String(value).trim();
  if (!raw) return null;
  CTX.fillStyle = '#010203';
  CTX.fillStyle = raw;
  if (CTX.fillStyle === '#010203') return null; // Chrome refused it
  CTX.clearRect(0, 0, 1, 1);
  CTX.fillStyle = raw;
  CTX.fillRect(0, 0, 1, 1);
  const d = CTX.getImageData(0, 0, 1, 1).data;
  return [d[0], d[1], d[2], d[3] / 255];
};

const hexOf = (rgb) =>
  '#' + [rgb[0], rgb[1], rgb[2]]
    .map((v) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, '0'))
    .join('');

/* COPIED FROM src/lib/paletteTestKit.ts (:175, 'over') — composite 'color' at alpha
 * 'a' over an OPAQUE 'bg', per channel. */
const over = (color, a, bg) => color.map((c, i) => a * c + (1 - a) * bg[i]);

/* COPIED FROM src/lib/paletteTestKit.ts (:180, 'lumOf') — sRGB relative luminance. */
const lumOf = (hex) => {
  const n = parseInt(hex.slice(1), 16);
  const [r, g, b] = [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  const f = (v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
};

/* COPIED FROM src/lib/paletteTestKit.ts (:190, 'contrast') — WCAG ratio of two OPAQUE
 * #rrggbb colours. */
const contrast = (a, b) => {
  const [x, y] = [lumOf(a), lumOf(b)].sort((m, n) => n - m);
  return (x + 0.05) / (y + 0.05);
};

const tokenValue = (el, token) => getComputedStyle(el).getPropertyValue(token).trim();

/**
 * The OPAQUE hex that actually paints behind 'el', built by walking the REAL ancestor
 * chain up to (and including) the stage and compositing each layer's own
 * background-color over the one below. This is what makes constraint (a) measurable:
 * a 'bg-chat' at 70% alpha over a 'bg-background' page is NOT its declared hex, and an
 * alpha-blind walk reports a ratio ~6x off.
 */
const backdropOf = (el, stage) => {
  const layers = [];
  for (let node = el; node && node !== stage.parentElement; node = node.parentElement) {
    const rgba = resolveRGBA(getComputedStyle(node).backgroundColor);
    if (rgba && rgba[3] > 0) layers.push(rgba);
    if (node === stage) break;
    if (!node.parentElement) break;
  }
  /* Seed with white, then composite root-ward layers first. The app's own root is
   * transparent (a frameless window), so a fully transparent chain has nothing better
   * to be graded against than the browser's default paper. */
  let acc = [255, 255, 255];
  for (let i = layers.length - 1; i >= 0; i -= 1) {
    const l = layers[i];
    acc = l[3] >= 1 ? [l[0], l[1], l[2]] : over([l[0], l[1], l[2]], l[3], acc);
  }
  return hexOf(acc);
};

const FLOOR = 4.5;
const cell = (ratio) =>
  '<td class="' + (ratio >= FLOOR ? 'pass' : 'fail') + '">' + ratio.toFixed(2) + '</td>';

/** One graded row: token, resolved hex, L*, ratio vs EACH of the two planes.
 *  'required' separates the two ways a value can come back empty. A graded TEXT token
 *  that will not resolve is a broken harness — the canvas resolver was bypassed — and
 *  must be shouted. A SURFACE candidate absent on this stage is just a name another
 *  reading's block owns (see the surface-candidate note in the generator): it is
 *  skipped, and the surface candidate set is a superset by design. */
const gradeRow = (stage, token, planes, required) => {
  const raw = tokenValue(stage, token);
  const rgba = resolveRGBA(raw);
  if (!rgba) {
    if (!required) return '';
    /* A hole in the graded table means the canvas resolver was bypassed — it must
     * never ship, so it is also shouted into the page, not just left as a dash. */
    window.__UNRESOLVED__ = window.__UNRESOLVED__ || [];
    window.__UNRESOLVED__.push(stage.dataset.reading + ' ' + token + ' = ' + JSON.stringify(raw));
    return '<tr class="unresolved"><td class="tok">' + token + '</td><td colspan="4">' +
      'UNRESOLVABLE ' + escHtml(raw) + '</td></tr>';
  }
  const hex = hexOf(rgba);
  const alpha = rgba[3];
  const cells = planes.map((p) =>
    alpha >= 1
      ? cell(contrast(hex, p.hex))
      : cell(contrast(hexOf(over([rgba[0], rgba[1], rgba[2]], alpha, hexToRgb(p.hex))), p.hex)),
  );
  return '<tr><td class="tok">' + token + (alpha < 1 ? ' <span class="a">' + alpha.toFixed(2) + 'a</span>' : '') +
    '</td><td class="hex">' + hex + '</td><td class="lum">' + lumOf(hex).toFixed(3) +
    '</td>' + cells.join('') + '</tr>';
};

const hexToRgb = (hex) => {
  const n = parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
};

const escHtml = (s) => String(s).replace(/[&<>]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c]);

const HEAD = '<tr><th>token</th><th>resolved</th><th>L*</th><th class="ph">:composer</th><th class="ph">:chat</th></tr>';

for (const stage of document.querySelectorAll('.stage')) {
  const island = stage.querySelector('[data-probe="island"]');
  const composer = stage.querySelector('[data-probe="composer"]');
  const page = stage.querySelector('[data-probe="page"]');
  const islandHex = backdropOf(island, stage);
  const composerHex = backdropOf(composer, stage);
  const pageHex = backdropOf(page, stage);
  /* The label elements are the probes; their BACKDROPS are what the two planes must
   * equal. If the walk is wrong these two numbers collapse onto each other, which is
   * exactly the first-cut bug — so they are printed, not assumed. */
  for (const label of stage.querySelectorAll('[data-probe="label"]')) {
    const behind = backdropOf(label, stage);
    const wants = label.dataset.role === 'directory-row' ? composerHex : islandHex;
    if (behind !== wants) label.classList.add('wrong-plane');
  }

  const planes = [
    { hex: composerHex },
    { hex: islandHex },
  ];

  const text = window.__TEXT_TOKENS__
    .map((t) => gradeRow(stage, '--' + t, planes, true))
    .join('');
  const surfaces = window.__SURFACES__[stage.dataset.reading]
    .map((t) => gradeRow(stage, '--' + t, planes, false))
    .filter(Boolean)
    .join('');

  const meta = stage.querySelector('.readings-meta');
  meta.innerHTML =
    '<span class="planeval">page <code>' + pageHex + '</code></span>' +
    '<span class="planeval">island <code>' + islandHex + '</code></span>' +
    '<span class="planeval">composer <code>' + composerHex + '</code></span>';

  stage.querySelector('.text-table').innerHTML = HEAD + text;
  stage.querySelector('.surface-table').innerHTML = HEAD + surfaces;

  /* The accent, stated on both planes in words — the two numbers the card argues about. */
  const acc = resolveRGBA(tokenValue(stage, '--color-accent'));
  if (acc) {
    const accHex = hexOf(acc);
    const on = (p) => (acc[3] >= 1
      ? contrast(accHex, p.hex)
      : contrast(hexOf(over([acc[0], acc[1], acc[2]], acc[3], hexToRgb(p.hex))), p.hex));
    stage.querySelector('.accent-line').innerHTML =
      '<code>--color-accent</code> ' + accHex +
      ' &rarr; <b class="' + (on(planes[0]) >= FLOOR ? 'pass' : 'fail') + '">' + on(planes[0]).toFixed(2) +
      ' on the composer card</b> &middot; <b class="' + (on(planes[1]) >= FLOOR ? 'pass' : 'fail') + '">' +
      on(planes[1]).toFixed(2) + ' on the island</b>';
  }
}

window.__READY__ = true;
if (window.__UNRESOLVED__ && window.__UNRESOLVED__.length) {
  const banner = document.createElement('div');
  banner.className = 'banner';
  banner.textContent = 'UNRESOLVED TOKENS — the canvas resolver was bypassed: ' + window.__UNRESOLVED__.join(' | ');
  document.body.prepend(banner);
}
`;

const CSS = `
  :root { color-scheme: light dark; }
  body { margin: 0; padding: 24px; font: 13px/1.5 ui-sans-serif, system-ui, sans-serif; }
  h1 { font-size: 18px; margin: 0 0 4px; }
  .lede { max-width: 78ch; margin: 0 0 20px; opacity: .8; }
  .lede code, .plane-tag code, .accent-line code, .meta code, .readings-meta code { padding: 0 3px; border-radius: 3px; background: rgba(127,127,127,.18); font-family: ui-monospace, monospace; }
  .variant-band { margin: 34px 0 10px; font-weight: 700; letter-spacing: .08em; text-transform: uppercase; font-size: 11px; opacity: .7; }
  .section { margin: 0 0 30px; }
  .section > h2 { font-size: 14px; margin: 0 0 2px; }
  .meta { font-size: 11px; opacity: .7; margin: 0 0 8px; }
  .readings-meta { display: flex; gap: 12px; flex-wrap: wrap; font-size: 11px; margin: 0 0 8px; }
  /* CONSTRAINT (a): the palette class lives on the STAGE, so each section resolves its
     own tokens. Putting it only on <html> made every section identical. */
  .stage { padding: 10px; border: 1px solid rgba(127,127,127,.35); border-radius: 12px; }
  .pagechain { padding: 8px; border-radius: 12px; }
  .island { padding: 0; }
  .composer-card { margin-left: 8px; margin-right: 8px; margin-bottom: 8px; }
  .plane-tag { font-size: 10.5px; padding: 6px 10px; opacity: .85; }
  .composer-card > .plane-tag { padding-left: 4px; }
  .plane-why { display: block; opacity: .72; font-size: 10px; max-width: 74ch; }
  .wrong-plane { outline: 2px solid #e0343f; outline-offset: 2px; }
  .wrong-plane::after { content: " ← backdrop is NOT the plane this label sits on"; font-size: 10px; color: #e0343f; }
  .tables { display: flex; gap: 18px; flex-wrap: wrap; margin-top: 10px; }
  /* 'border-spacing: 0' rather than the collapsing variant, on purpose: the literal
     name of that Tailwind utility in this file would be extracted by Tailwind's source
     scan and shipped in the APP's stylesheet (see the header). Zero spacing renders
     identically here because these cells carry only a bottom border. */
  table { border-spacing: 0; font: 11px/1.45 ui-monospace, monospace; }
  th, td { text-align: left; padding: 1px 7px; border-bottom: 1px solid rgba(127,127,127,.22); }
  th { font-weight: 600; opacity: .75; }
  th.ph { text-align: right; }
  td.pass { color: #0a7f37; font-weight: 700; text-align: right; }
  td.fail { color: #c0182b; font-weight: 700; text-align: right; }
  td.na { opacity: .5; text-align: right; }
  td.hex, td.lum { text-align: right; }
  tr.unresolved td { color: #c0182b; font-weight: 700; }
  .a { opacity: .55; }
  .accent-line { font-size: 12px; margin-top: 8px; }
  .banner { background: #c0182b; color: #fff; padding: 8px 12px; margin-bottom: 14px; font-weight: 700; border-radius: 8px; }
  .caption { font-size: 11px; opacity: .7; margin: 4px 0 0; }
`;

const sectionHtml = (r, variant) => `

  <section class="section">
    <h2>${esc(r.id)} &middot; ${esc(r.mode)}</h2>
    <p class="meta">class <code>theme-${esc(r.id)}-${esc(r.mode)}</code>${r.mode === "dark" ? ' + <code>dark</code>' : ""} &mdash; on the stage, not on <code>&lt;html&gt;</code></p>
    <div class="stage ${esc(variant)} theme-${esc(r.id)}-${esc(r.mode)}${r.mode === "dark" ? " dark" : ""}" data-reading="${esc(r.id)}-${esc(r.mode)}">
      <p class="readings-meta"></p>
      ${markup()}
      <p class="accent-line"></p>
      <div class="tables">
        <div>
          <table class="text-table" data-swatches="text"></table>
          <p class="caption">graded text, against BOTH planes</p>
        </div>
        <div>
          <table class="surface-table" data-swatches="surface"></table>
          <p class="caption">surface steps, against BOTH planes</p>
        </div>
      </div>
    </div>
  </section>`;

const buildPage = ({ sheetHref, readings, surfacesByReading, textTokens }) => {
  const overrides = opts.accents.map((a) => {
    /* An override lands on the LAST `--variant`, which is the "after" state by the
     * convention `--variant before --variant after`. Targeting a literal "after" would
     * name a stage that does not exist for `--variant old --variant new`, and a rule
     * for a non-existent class is silently dead — the worst kind of miss here, because
     * the page would still print a confident table. */
    const variant = opts.variants[opts.variants.length - 1];
    const stage = `theme-${a.id}-${a.mode}`;
    /* SCOPED. An override written as a bare `.theme-… { … }` leaks into the OTHER
     * variant — hit while prototyping. Three classes beat the sheet's one. */
    return `.stage.${variant}.${stage} { --color-accent: ${a.hex}; }`;
  });

  const body = opts.variants
    .map(
      (v) =>
        `<div class="variant-band">variant: ${esc(v)}</div>` +
        readings.map((r) => sectionHtml(r, v)).join("\n"),
    )
    .join("\n");

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Fulcrum palette preview</title>
<link rel="stylesheet" href="${sheetHref}">
<style>${CSS}</style>
<style>/* --accent overrides, scoped to one variant's stage. */
${overrides.join("\n")}</style>
</head>
<body>
<h1>Fulcrum palette preview</h1>
<p class="lede">Every reading in <code>PALETTE_REGISTRY</code>, rendered from the real
compiled stylesheet and wrapped in the app's real ancestor chain: page
<code>--color-background</code> &rarr; island <code>--color-chat</code> &rarr; composer card
<code>--color-composer</code> &rarr; ghost row. Two metadata lines are shown because the two
consumers sit on <b>different</b> planes &mdash; the directory row on the composer card, the sheet
header directly on the island. <b>Read the two painted <code>thinking:</code> labels as the
ACCENT, not as the app:</b> each stage deliberately paints that label with
<code>--color-accent</code>, because the accent-as-text role is what this page exists to measure;
the app itself paints it with the caption ink, whose ratio is the <code>--color-foreground-subtle</code>
row in the left table. Every number below is computed in this page: values are resolved
through canvas (the sheet ships <code>oklch()</code>, <code>oklab(&hellip; / a)</code> and
<code>color-mix()</code>, not hex) and composited over the backdrop walked up the DOM. Green is
&ge; 4.5, red below &mdash; and note the app's own ledger exempts the de-emphasis ladder below
that bar in 97 recorded places, so red here is a measurement, not a verdict.
${opts.accents.length ? `Overrides: ${opts.accents.map((a) => `<code>${esc(a.id)} ${esc(a.mode)} &rarr; ${esc(a.hex)}</code>`).join(", ")} (scoped to one stage).` : ""}</p>
${body}
<script>
window.__TEXT_TOKENS__ = ${json(textTokens)};
window.__SURFACES__ = ${json(surfacesByReading)};
</script>
<script>
${PAGE_JS}
</script>
</body>
</html>
`;
};

/* -------------------------------------------------------------------------- */
/* Serve / shoot                                                              */
/* -------------------------------------------------------------------------- */

const serve = (outPath) => {
  const root = DIST;
  /* The document that was just written, expressed as a path under the served root.
   * `--out` accepts any path, and one outside `dist/` cannot be served by a server
   * rooted at `dist/` — so that case refuses loudly instead of quietly serving a
   * DIFFERENT (older, or absent) page under the name it printed. Inside `dist/` the
   * relative path is what the URL and the log line both use, so the printed URL opens
   * the page this run generated rather than a stale `palette-preview.html`. */
  const rel = path.relative(root, outPath);
  if (rel === "" || rel.startsWith("..") || path.isAbsolute(rel))
    die(
      `--serve serves ${path.relative(ROOT, root)}/ and cannot serve --out ` +
        `"${path.relative(ROOT, outPath)}", which is outside it. Drop --out or drop --serve.`,
    );
  const urlPath = rel.split(path.sep).join("/");
  const server = http.createServer((req, res) => {
    /* A malformed percent-escape (`/%zz`) makes decodeURIComponent THROW, and the
     * file's own discipline is to refuse LOUDLY rather than crash: an uncaught
     * exception here surfaces as a reset connection and, depending on the caller,
     * can take the server down mid-session. Same for the read — `existsSync` and
     * `readFileSync` are two calls, so anything that removes the file between them
     * (a concurrent build wiping `dist/`) throws for the same reason. Both become a
     * status code. */
    let target;
    try {
      const got = decodeURIComponent((req.url || "/").split("?")[0]).replace(/^\/+/, "");
      /* "/" is the page this run wrote — not a hardcoded filename, which is how a
       * `--out dist/custom.html --serve` came to advertise a URL opening someone
       * else's document. */
      target = path.resolve(root, got === "" ? urlPath : got);
    } catch {
      res.writeHead(400, { "content-type": "text/plain; charset=utf-8" }).end("bad request: malformed percent-escape");
      return;
    }
    /* Confine to dist/. The sheet must be reachable at /assets/<hash>.css for the
     * page's own <link> to resolve, which is what makes the served page the same
     * document as the file on disk. The containment test is UNCHANGED and stays
     * outside the try; only the `stat` is guarded, because the original read it
     * after `existsSync` and a file removed in between (a concurrent build wiping
     * `dist/`) threw. A file that cannot be statted is simply not there: 404. */
    if (!target.startsWith(root + path.sep)) {
      res.writeHead(404).end("not found");
      return;
    }
    let stat;
    try {
      stat = fs.statSync(target);
    } catch {
      stat = null;
    }
    if (!stat || stat.isDirectory()) {
      res.writeHead(404).end("not found");
      return;
    }
    const type = target.endsWith(".css")
      ? "text/css"
      : target.endsWith(".html")
        ? "text/html; charset=utf-8"
        : "application/octet-stream";
    let body;
    try {
      body = fs.readFileSync(target);
    } catch (error) {
      // The detail goes to stderr only: this body is reachable over the loopback
      // socket and a server-side path plus a raw OS message is not the response's
      // business.
      process.stderr.write(`palette-preview: cannot read ${path.relative(root, target)}: ${error.message}\n`);
      res.writeHead(500, { "content-type": "text/plain; charset=utf-8" });
      res.end("cannot read that file");
      return;
    }
    res.writeHead(200, { "content-type": type, "cache-control": "no-store" });
    res.end(body);
  });
  server.listen(0, "127.0.0.1", () => {
    const { port } = server.address();
    process.stdout.write(
      `palette-preview: serving ${path.relative(ROOT, outPath)} at http://127.0.0.1:${port}/${urlPath}\n`,
    );
    process.stdout.write("palette-preview: Ctrl-C to stop\n");
  });
};

/**
 * Optional, best-effort, and NOT a dependency: `playwright-core` is resolved through
 * `createRequire` against whatever happens to be installed, and the browser is a
 * SYSTEM Chrome. Neither is present in this repo today (`playwright-core` is not a
 * declared dependency) — so the honest path is one clear line and exit 0.
 *
 * The system Chrome is required rather than Playwright's own headless shell because
 * the bundled shell was observed to hang at `newPage()` on this machine.
 */
const shoot = async (shotDir, outPath) => {
  const skip = (why) => {
    process.stdout.write(`palette-preview: screenshots skipped — ${why}\n`);
    return 0;
  };

  let chromium;
  try {
    const require = createRequire(path.join(ROOT, "package.json"));
    ({ chromium } = require("playwright-core"));
  } catch {
    return skip(
      "playwright-core is not resolvable from this repo (it is deliberately not a dependency); " +
        "install it separately or point NODE_PATH at an existing install",
    );
  }
  const chrome = process.env.CHROME ?? "/usr/bin/google-chrome";
  if (!fs.existsSync(chrome))
    return skip(`no browser at ${chrome} (set CHROME=/path/to/chrome)`);

  fs.mkdirSync(shotDir, { recursive: true });
  process.stdout.write(
    `palette-preview: note — if TMPDIR points at the shared tmpfs, Chrome can die writing its ` +
      `profile; shots go to ${path.relative(ROOT, shotDir)}, not /tmp.\n`,
  );

  let browser;
  const watchdog = new Promise((_, reject) =>
    setTimeout(() => reject(new Error("timed out after 120s")), 120_000).unref(),
  );
  try {
    browser = await Promise.race([
      chromium.launch({
        executablePath: chrome,
        args: [
          "--no-sandbox",
          "--disable-dev-shm-usage",
          "--no-first-run",
          "--disable-gpu",
        ],
      }),
      watchdog,
    ]);
    const page = await browser.newPage({ viewport: { width: 1440, height: 1000 } });
    await page.goto(pathToFileURL(outPath).href, { waitUntil: "load" });
    await page.waitForFunction(() => window.__READY__ === true, null, { timeout: 30_000 });
    const stages = await page.$$(".stage");
    for (let i = 0; i < stages.length; i += 1) {
      const name = await stages[i].getAttribute("data-reading");
      const variant = (await stages[i].getAttribute("class")).split(/\s+/).find(
        (c) => c !== "stage" && !c.startsWith("theme-") && c !== "dark",
      );
      await stages[i].screenshot({ path: path.join(shotDir, `${variant}-${name}.png`) });
    }
    process.stdout.write(`palette-preview: ${stages.length} shots in ${path.relative(ROOT, shotDir)}\n`);
    return 0;
  } catch (e) {
    return skip(`best-effort run failed: ${e.message}`);
  } finally {
    /* CLOSE IT WHEREVER THE FAILURE HAPPENED. A page load, a readiness timeout or a
     * single bad screenshot all leave a launched Chrome behind if the close sits on the
     * success path, and this is a best-effort dev tool people run repeatedly — so the
     * leak compounds. `close()` goes in `finally`, not in the catch, because the catch
     * must not be the only road that reaches it. It is guarded, and the guard is not
     * decoration: a launch that lost the watchdog race leaves `browser` undefined, and
     * a browser that already died mid-shutdown rejects `close()`. Neither may replace
     * the reason the run failed, so nothing here throws and nothing here is logged as
     * though it were the outcome. */
    try {
      await browser?.close();
    } catch {
      /* the browser is already gone, or died while closing — the skip line above
       * already names the reason this run produced no shots */
    }
  }
};

/* -------------------------------------------------------------------------- */
/* main                                                                       */
/* -------------------------------------------------------------------------- */

const main = async () => {
  // (b) Regenerate. `--skip-build` is a SECOND-RUN flag: a fresh worktree has no
  // dist/ at all (it is gitignored, so nothing ships it) and the flag must not be
  // allowed to produce a page about a stylesheet that does not exist.
  if (!opts.skipBuild) {
    runBuild("default — the page grades the compiled sheet, so the sheet is rebuilt");
  } else if (!newestSheet()) {
    runBuild("--skip-build was passed but dist/assets/*.css is missing; nothing to grade");
  } else {
    process.stdout.write("palette-preview: skipping the build (--skip-build)\n");
  }

  const sheet = newestSheet();
  if (!sheet) die("no dist/assets/*.css after the build — nothing to grade");
  const css = fs.readFileSync(sheet, "utf8");

  const readings = readRegistryFromText();
  const note = await crossCheckRegistry(readings);

  // (b) cont. THE HARD GUARD. A sheet that lacks a block the registry declares is
  // stale or half-written (two builds sharing one tree). A warning here would let the
  // page render a reading on `:root` values and look plausible, so it is an exit 1.
  const heads = new Map();
  const headRe = /(?:^|[,\s{}])\.theme-([a-z0-9]+(?:-[a-z0-9]+)?)-(light|dark)\s*\{/g;
  let m;
  while ((m = headRe.exec(css))) {
    const key = `${m[1]}-${m[2]}`;
    if (!heads.has(key)) {
      const open = css.indexOf("{", m.index + m[0].indexOf(".theme"));
      heads.set(key, css.slice(open + 1, css.indexOf("}", open)));
    }
  }
  const missing = readings.filter((r) => !heads.has(`${r.id}-${r.mode}`));
  if (missing.length)
    die(
      `STALE OR HALF-WRITTEN STYLESHEET: ${path.relative(ROOT, sheet)} declares no ` +
        `.${missing.map((r) => `theme-${r.id}-${r.mode}`).join(", .")} block head, and the ` +
        `registry says those readings exist. Rebuild without --skip-build. ` +
        `(Refusing to grade a stylesheet that does not match the registry.)`,
    );
  const orphans = [...heads.keys()].filter(
    (k) => !readings.some((r) => `${r.id}-${r.mode}` === k),
  );
  if (orphans.length)
    die(
      `the sheet declares .theme-* blocks the registry does not know: ${orphans.join(", ")} — ` +
        `either the build is mid-flight in this tree or the registry parse is out of date`,
    );

  // The surface set, filtered through the SAME pattern the ladder gate uses
  // (`SURFACE_TOKEN_PATTERN`, src/lib/paletteSpec.ts:48) so the two lists cannot
  // drift. The candidates are every surface name declared ANYWHERE in the sheet, not
  // only in the reading's own block: the two default readings declare 3 surface tokens
  // each and inherit the rest from `:root,:host` / `.dark`, so a per-block list would
  // show a near-empty table for exactly the palette most people use. The page then
  // drops any candidate that resolves to nothing on its own stage, so a name belonging
  // to another reading's block never prints a phantom row.
  const surfacePattern = readSurfacePattern();
  const surfaceCandidates = [
    ...new Set(
      [...css.matchAll(/--(color-[a-z0-9-]+)\s*:/g)].map((d) => d[1]),
    ),
  ]
    .filter((t) => surfacePattern.test(t))
    .sort();
  if (surfaceCandidates.length === 0)
    die("no surface token in the sheet matches SURFACE_TOKEN_PATTERN — the parse is broken");
  const surfacesByReading = Object.fromEntries(
    readings.map((r) => [`${r.id}-${r.mode}`, surfaceCandidates]),
  );
  const textTokens = readGradedTextTokens();

  /* An --accent for a reading the registry does not have would compile to a selector
   * no stage carries, i.e. a rule that does nothing while the page still prints a
   * confident table. Refuse it by name. */
  if (opts.accents.length) {
    for (const a of opts.accents)
      if (!readings.some((r) => r.id === a.id && r.mode === a.mode))
        die(
          `--accent names "${a.id}" in mode "${a.mode}", which the registry has no such ` +
            `reading for (${readings.map((r) => `${r.id}-${r.mode}`).join(", ")}). The ` +
            `override would have been a silently dead rule.`,
        );
  }

  const outPath = opts.out;
  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  /* Relative, so the file on disk and the served copy are the same document: both
   * resolve the sheet against dist/. */
  const sheetHref = path.relative(path.dirname(outPath), sheet).split(path.sep).join("/");
  const html = buildPage({
    sheetHref,
    readings,
    surfacesByReading,
    textTokens,
  });
  fs.writeFileSync(outPath, html);

  process.stdout.write(
    `palette-preview: ${readings.length} readings from ${path.relative(ROOT, sheet)}; ${note}\n`,
  );
  process.stdout.write(`palette-preview: wrote ${path.relative(ROOT, outPath)}\n`);

  if (opts.serve) return serve(outPath);
  if (opts.shot) process.exit(await shoot(opts.shot, outPath));
};

main().catch((e) => die(e?.stack ?? String(e)));
