import { useRef, useSyncExternalStore, type KeyboardEvent, type ReactElement } from "react";
import { CheckIcon } from "lucide-react";

import { cn } from "@/components/lib/utils";
import { Badge } from "@/components/ui/badge";
import {
  DEFAULT_PALETTE_ID,
  PALETTES,
  paletteClass,
  paletteFor,
  paletteModeFor,
  type PaletteId,
  type PaletteMode,
} from "@/lib/palettes";
import { modeOf, subscribeOsAppearance, type SettingsTheme } from "@/lib/theme";

/** A stable no-op subscription, so a pinned Theme subscribes to nothing. */
function noSubscription(): () => void {
  return () => {};
}

/**
 * The class list a Palette's preview frame carries, so the frame paints the
 * READING the app would paint for that Palette in that mode.
 *
 * Three parts, in this order: the `dark` token (dark mode only — it is what
 * switches the `.dark` token set on), the default mode class (`theme-default-*`),
 * and the Palette's own class (`theme-<id>-<mode>`). The palette class is applied
 * after the default one in the stylesheet, so it wins the tokens it shares with
 * the default reading — the same layering `<html>` gets. A light preview NEVER
 * carries a bare `dark` token: that is the one thing that would paint the dark
 * reading inside a light card.
 *
 * Exported for tests. The output is exact, not a superset: the duplicate-token
 * collapse is part of the contract, so a repeated class is never emitted.
 */
export function previewClassNames(paletteId: string, mode: PaletteMode): string {
  const parts = [
    ...(mode === "dark" ? ["dark"] : []),
    `theme-default-${mode}`,
    paletteClass(paletteId, mode),
  ];
  return [...new Set(parts)].join(" ");
}

/** The Palette picker's props. The picker owns NO state — the parent saves. */
interface PalettePickerProps {
  /** The Theme setting (the MODE axis). Resolved through `modeOf`, so `system`
   *  reads the OS query, the same way the rest of the app does. */
  theme: SettingsTheme;
  /** The stored `palette` (`null` = the Default palette). An off-list value
   *  resolves to Default via `paletteFor`, so the card the user reads as active
   *  is the one the app actually paints. */
  palette: PaletteId | null;
  /** Called with the chosen Palette's id, or `null` for the Default palette.
   *  Never called for the card that is already selected. */
  onChange: (palette: PaletteId | null) => void;
  /** The radiogroup's accessible name. */
  ariaLabel?: string;
}

/**
 * The Palette picker: a radiogroup of live-previewed palette cards, replacing the
 * Palette `<Select>` (ADR 0027).
 *
 * Each card's preview is a miniature of the app's own chrome — a session-list
 * sliver, the chat island, and the composer — painted by the SAME class list the
 * app applies to `<html>`, so the preview is the real reading and not a drawing of
 * it. The preview is decorative (`aria-hidden`) and carries no text and no `dark:`
 * utilities: a `dark:` utility inside the preview would resolve against the APP's
 * `.dark` class, not the palette's, and the preview would lie about its reading.
 *
 * A Palette that ships ONE reading (Dracula) pins its mode whatever the Theme
 * setting says. The card says so ("Dark only") and is described by that note, so
 * the pin is stated on the control rather than only in the row's prose.
 */
export default function PalettePicker({
  theme,
  palette,
  onChange,
  ariaLabel,
}: PalettePickerProps): ReactElement {
  // Under Theme = System the OS appearance can change while the picker is open,
  // so the previews re-read it on that change. A pinned Theme needs no listener.
  const mode = useSyncExternalStore(
    theme === "system" ? subscribeOsAppearance : noSubscription,
    () => modeOf(theme),
  );
  const selectedId = paletteFor(palette).id;
  const cardRefs = useRef<Array<HTMLButtonElement | null>>([]);

  /** WAI-ARIA radio group: arrows move focus AND select (the radio-group rule),
   *  wrapping at the ends. Only the selected card is in the tab order, so Tab
   *  enters and leaves the group once instead of stopping on every card. */
  function onArrow(event: KeyboardEvent<HTMLButtonElement>, index: number): void {
    const step =
      event.key === "ArrowRight" || event.key === "ArrowDown"
        ? 1
        : event.key === "ArrowLeft" || event.key === "ArrowUp"
          ? -1
          : 0;
    if (step === 0) return;
    event.preventDefault();
    const next = (index + step + PALETTES.length) % PALETTES.length;
    cardRefs.current[next]?.focus();
    const def = PALETTES[next];
    if (def.id === selectedId) return;
    onChange(def.id === DEFAULT_PALETTE_ID ? null : (def.id as PaletteId));
  }

  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel ?? "Palette"}
      className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4"
    >
      {PALETTES.map((def, index) => {
        const previewMode = paletteModeFor(def, mode);
        const displayLabel =
          previewMode === "light" && def.lightLabel ? def.lightLabel : def.label;
        const selected = def.id === selectedId;
        const darkOnly = def.modes.length === 1;
        const noteId = `palette-${def.id}-note`;
        return (
          <button
            key={def.id}
            ref={(el) => {
              cardRefs.current[index] = el;
            }}
            type="button"
            role="radio"
            aria-checked={selected}
            tabIndex={selected ? 0 : -1}
            aria-label={displayLabel}
            aria-describedby={darkOnly ? noteId : undefined}
            data-palette={def.id}
            onKeyDown={(event) => onArrow(event, index)}
            onClick={() => {
              if (selected) return;
              onChange(
                def.id === DEFAULT_PALETTE_ID ? null : (def.id as PaletteId),
              );
            }}
            className={cn(
              "relative flex flex-col gap-2.5 rounded-2xl border p-2.5 text-left transition-[background-color,border-color,transform] duration-150 active:scale-[0.99]",
              selected
                ? "border-primary bg-m3-primary-container/25 after:pointer-events-none after:absolute after:inset-0 after:rounded-2xl after:border-2 after:border-primary"
                : "border-m3-outline-variant hover:bg-hover",
            )}
          >
            {/* Optically nested preview frame: 16px card - 10px pad -> 10px inner radius */}
            <div
              aria-hidden="true"
              data-palette-preview={def.id}
              data-preview-mode={previewMode}
              className={cn(
                "flex h-24 overflow-hidden rounded-[10px] border border-border bg-frame",
                previewClassNames(def.id, previewMode),
              )}
            >
              {/* The navigation rail sliver: Compose FAB + active pill over quiet items. */}
              <div className="flex w-[28%] shrink-0 flex-col gap-1.5 p-1.5">
                <div className="h-3 w-full rounded-[5px] bg-primary" />
                <div className="h-2 rounded-full bg-selected" />
                <div className="h-1.5 w-4/5 rounded-full bg-foreground-subtle/70" />
                <div className="h-1.5 w-3/4 rounded-full bg-foreground-subtle/50" />
              </div>
              {/* The island preview: emphasized headline, card lines, and expressive pill composer. */}
              <div className="m-1 flex min-w-0 flex-1 flex-col gap-1.5 rounded-[8px] bg-chat p-1.5">
                <div className="h-2 w-3/5 rounded-full bg-foreground/85" />
                <div className="h-1.5 w-4/5 rounded-full bg-foreground-subtle/70" />
                <div className="mt-auto flex items-center gap-1 rounded-full bg-composer p-1">
                  <div className="h-1 w-full rounded-full bg-foreground-subtle/70" />
                  <div className="h-2.5 w-6 shrink-0 rounded-full bg-primary" />
                </div>
              </div>
            </div>
            <div className="flex items-center justify-between gap-2 px-0.5">
              <span className="truncate m3-title-small-emph text-foreground">
                {displayLabel}
              </span>
              <span className="flex shrink-0 items-center gap-1.5">
                {darkOnly ? (
                  <Badge
                    variant="outline"
                    title="Always dark — overrides the Theme setting"
                    id={noteId}
                  >
                    Dark only
                  </Badge>
                ) : null}
                {selected ? (
                  <span className="inline-flex size-5 items-center justify-center rounded-full bg-primary text-primary-foreground">
                    <CheckIcon
                      aria-hidden="true"
                      data-palette-check=""
                      className="size-3"
                    />
                  </span>
                ) : null}
              </span>
            </div>
          </button>
        );
      })}
    </div>
  );
}
