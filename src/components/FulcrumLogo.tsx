import { cn } from "./lib/utils";

/** Vector "f" wordmark from Tenor Sans Regular (SIL OFL 1.1).
 *
 *  THE PATH IS EXTRACTED, NOT DRAWN. It is the actual `f` outline from
 *  `TenorSans-Regular.ttf` — the same face the previous "ar" mark was taken
 *  from — transformed into this 100x100 viewBox with the baseline at y=86 and
 *  the ascender at y=15.65, which are the metrics the "ar" it replaced used. So
 *  the new mark and the old one sit on the same optical line rather than merely
 *  occupying the same box.
 *
 *  One letter rather than two, so it can be larger: the "ar" filled the width at
 *  a size where each letter was small, and at the `h-4 w-4` the chrome bar uses
 *  that read as a smudge. The glyph is centred on x=50 and spans y 15.65..86,
 *  leaving the descender space the old mark used for `r`'s leg unused.
 *
 *  Uses `currentColor` with a transparent background so it renders crisply at
 *  any DPI in both light and dark themes without a baked-in square backdrop. */
export function FulcrumLogo({ className }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 100 100"
      fill="currentColor"
      fillRule="evenodd"
      role="img"
      aria-label="Fulcrum"
      className={cn("select-none pointer-events-none", className)}
    >
      <path d="M33.55 36.6V40.55H42.14V86H50.54V40.55H62.5V36.6H50.54V28.3Q50.54 27.11 50.64 25.48Q50.74 23.85 51.24 22.42Q51.73 20.99 52.77 20Q53.8 19.01 55.68 19.01Q58.05 19.01 59.58 20.99Q61.12 22.96 62.1 25.04L66.45 20.39Q64.08 18.02 61.56 16.84Q59.04 15.65 55.88 15.65Q53.31 15.65 50.84 16.54Q48.37 17.43 46.44 19.26Q44.52 21.08 43.33 23.95Q42.14 26.82 42.14 30.67V36.6Z" />
    </svg>
  );
}
