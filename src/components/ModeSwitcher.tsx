import { useSyncExternalStore, type ReactNode } from "react";
import { InboxIcon, SettingsIcon } from "lucide-react";
import type { AppView } from "../lib/appView";
import {
  getUpdatePending,
  subscribe as subscribeUpdateStore,
} from "../lib/updateStore";
import { cn } from "./lib/utils";
import {
  TRAFFIC_LIGHT_BG_CLASS,
  type TrafficLightIndicator,
} from "../hooks/trafficLight";

/** Traffic-light status dot for a segment:
 *  - `"working"` (green): a session in this mode is actively running
 *  - `"attention"` (blue): a person is needed (question, permission, update) OR
 *    something happened (a session finished while away)
 *
 *  Two states, not three: the old orange `"action"` was redundant (see
 *  `trafficLight.ts`'s docblock) and merged into `"attention"`. */
export type ModeIndicator = TrafficLightIndicator;

function ModeStatusDot({
  indicator,
  testId,
  ariaLabel,
}: {
  indicator: ModeIndicator | null | undefined;
  testId?: string;
  ariaLabel?: string;
}) {
  if (!indicator) return null;
  return (
    <span
      data-testid={testId}
      data-indicator={indicator}
      role={ariaLabel ? "img" : undefined}
      aria-label={ariaLabel}
      aria-hidden={ariaLabel ? undefined : true}
      className={cn(
        "pointer-events-none absolute -right-0.5 -top-0.5 size-2 rounded-full",
        TRAFFIC_LIGHT_BG_CLASS[indicator],
      )}
    />
  );
}

export interface ModeSwitcherProps {
  /** `null` is the mail pane: `App` keeps it as the absence of a view rather
   *   than a union member, so the switcher takes the same shape it is given. */
  currentView: AppView | null;
  onToggleSettings: () => void;
  /** Traffic-light dot for the mail segment. */
  mailIndicator?: ModeIndicator | null;
}

const SEGMENT_BASE =
  "m3-morph-pill flex h-8 w-full items-center justify-center rounded-full transition-colors";
const SEGMENT_ACTIVE =
  "bg-selected text-foreground shadow-xs [&_svg]:stroke-[2.25]";
const SEGMENT_INACTIVE =
  "text-foreground-subtle hover:bg-surface-hover hover:text-foreground";

/** One rendered segment. `key` doubles as the accessible name so the label, the
 *  title and the test id can never drift apart from each other. */
type Segment = {
  key: "mail" | "settings";
  label: string;
  active: boolean;
  onClick: () => void;
  icon: ReactNode;
};

/**
 * THE MODE SWITCHER, reduced from three segments to two.
 *
 * This is Archimedes' `ModeSwitcher` with the Spaces and Chat segments gone —
 * the styling, the DOM shape, the segment vocabulary and the dot rules are
 * UNCHANGED, and that fidelity is the point: three earlier attempts at this
 * re-invented the control from screenshots and got the placement, the
 * background owner, and the pressed-state rule wrong each time. The source was
 * in `../archimedes` the whole while.
 *
 * ## What changed and why it is only a subtraction
 *
 * - TWO segments, not three. `AppMode` is `"mail"` and Settings is not a mode,
 *   so there is exactly one workspace segment plus the door.
 * - `effectiveModeOrder` / `primaryMode` / `modeOrder` are GONE with the modes:
 *   an ordering over one workspace segment is not an ordering, and `Settings`
 *   is last in every configuration anyway. The column count is therefore a
 *   literal `grid-cols-2` rather than a count-derived expression — but it is
 *   still derived from `segments.length` below, so adding a segment back cannot
 *   silently produce a wrapped row with an empty cell (the defect the original's
 *   comment records).
 * - The `chatEnabled` prop went with Chat. A DISABLED mode is ABSENT rather than
 *   disabled-looking, and with one mode there is no disable case left.
 *
 * ## The rules that are preserved verbatim
 *
 * - THE TRACK OWNS THE BACKGROUND: `bg-surface p-1 rounded-full` on the wrapper,
 *   and each segment `w-full` inside a grid. The active segment paints
 *   `bg-selected`; that is how Archimedes read and it is not a per-button pill.
 * - THE DOT FOLLOWS THE ICON, not the segment box: `-right-0.5 -top-0.5` off the
 *   icon's own relative span, which is why it sits on the glyph.
 * - Settings' dot is the UPDATE indicator and is labelled; the workspace dot has
 *   no accessible name because the sidebar already reports it.
 */
export default function ModeSwitcher({
  currentView,
  onToggleSettings,
  mailIndicator = null,
}: ModeSwitcherProps) {
  const updatePending = useSyncExternalStore(
    subscribeUpdateStore,
    getUpdatePending,
  );
  const mailActive = currentView !== "settings";
  const settingsActive = currentView === "settings";
  // The mode you are IN needs no dot: its own sidebar / tabs already show what
  // is happening there. Dots exist to report on the OTHER modes.
  const shownMailIndicator = mailActive ? null : mailIndicator;

  const mail: Segment = {
    key: "mail",
    label: "Mail",
    active: mailActive,
    onClick: onToggleSettings,
    icon: (
      <span className="relative flex size-4 shrink-0 items-center justify-center">
        <InboxIcon className="size-4" />
        <ModeStatusDot
          indicator={shownMailIndicator}
          testId="mail-mode-dot"
        />
      </span>
    ),
  };
  const settings: Segment = {
    key: "settings",
    label: "Settings",
    active: settingsActive,
    onClick: onToggleSettings,
    icon: (
      <span className="relative flex size-4 shrink-0 items-center justify-center">
        <SettingsIcon className="size-4" />
        <ModeStatusDot
          indicator={updatePending ? "attention" : null}
          testId="settings-mode-dot"
          ariaLabel="Update available"
        />
      </span>
    ),
  };

  const segments: Segment[] = [mail, settings];

  return (
    <div
      data-testid="mode-switcher"
      className="flex shrink-0 items-center justify-center border-t border-transparent px-3 py-2"
    >
      <div
        className={cn(
          "grid w-full gap-0.5 rounded-full bg-surface p-1",
          // The column count follows the segments ACTUALLY RENDERED, for the
          // reason the original recorded: a fixed count leaves an empty cell (or
          // a wrapped row) the moment a segment is added or removed.
          segments.length === 2
            ? "grid-cols-2"
            : segments.length === 3
              ? "grid-cols-3"
              : "grid-cols-4",
        )}
      >
        {segments.map((segment) => (
          <button
            key={segment.key}
            type="button"
            aria-label={segment.label}
            title={segment.label}
            aria-pressed={segment.active}
            onClick={segment.onClick}
            className={cn(
              SEGMENT_BASE,
              segment.active ? SEGMENT_ACTIVE : SEGMENT_INACTIVE,
            )}
          >
            {segment.icon}
          </button>
        ))}
      </div>
    </div>
  );
}