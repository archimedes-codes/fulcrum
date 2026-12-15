import type { ReactNode } from "react";
import type { AppView } from "../lib/appView";
import ModeSwitcher, { type ModeIndicator } from "./ModeSwitcher";

/** The left pane's width. `App`'s chrome bar sizes its logo cell to this
 *  constant so the tabs/logo start where the sidebar ends, and this `aside`
 *  sizes itself from the same number — one declaration, no drift. */
export const LEFT_PANE_WIDTH = 260;

export interface LeftSidebarShellProps {
  currentView: AppView | null;
  onToggleSettings: () => void;
  /** Traffic-light dot for the mail segment. */
  mailIndicator?: ModeIndicator | null;
  children: ReactNode;
}

export default function LeftSidebarShell({
  currentView,
  onToggleSettings,
  mailIndicator,
  children,
}: LeftSidebarShellProps) {
  return (
    <aside
      style={{ width: LEFT_PANE_WIDTH }}
      className="relative flex shrink-0 flex-col overflow-hidden bg-frame select-none"
    >
      {/* FIRST child, so the switcher sits directly under the chrome bar (the
          drag region and app icon live in `App`, ABOVE this `aside`). Still a
          SIBLING of the body div and never a child of it, which is what keeps it
          outside every pane's `overflow-y-auto` scroller — ADR 0095's
          no-disappear-on-scroll guarantee, which the switcher's POSITION does not
          affect and this ordering preserves. Pinned by
          `LeftSidebarShell.test.tsx`. */}
      <ModeSwitcher
        currentView={currentView}
        onToggleSettings={onToggleSettings}
        mailIndicator={mailIndicator}
      />
      <div className="flex min-h-0 flex-1 flex-col">{children}</div>
    </aside>
  );
}