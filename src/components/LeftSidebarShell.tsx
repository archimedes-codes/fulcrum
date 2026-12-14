import type { ReactNode } from "react";
import { useSyncExternalStore } from "react";
import { SettingsIcon } from "lucide-react";
import {
  getUpdatePending,
  subscribe as subscribeUpdateStore,
} from "../lib/updateStore";
import { cn } from "./lib/utils";
import { TRAFFIC_LIGHT_BG_CLASS } from "../hooks/trafficLight";

/** The left pane's width. `App`'s chrome bar sizes its logo cell to this
 *  constant so the tabs/logo start where the sidebar ends, and this `aside`
 *  sizes itself from the same number — one declaration, no drift. */
export const LEFT_PANE_WIDTH = 260;

export interface LeftSidebarShellProps {
  /**
   * Whether the Settings page is the view up — which is what makes this strip
   * PRESSED. It is a BOOLEAN rather than `AppView` because `AppView` has one
   * member and `App`'s state is `AppView | null` (`null` = the mail pane), so
   * passing the union straight through would put a comparison in this component
   * of a value whose only other member is `null`.
   */
  settingsOpen: boolean;
  onToggleSettings: () => void;
  children: ReactNode;
}

/**
 * The permanent left pane: a settings toggle strip and whatever body the caller
 * hands it (`App` renders `SettingsSidebar` or `MailSidebar` here).
 *
 * The MODE SWITCHER that used to sit above the body is gone with the Spaces and
 * Chat modes — there is one client mode, so a switcher between one thing and
 * itself is not a switcher. The SETTINGS DOOR SURVIVES: it was a segment of that
 * switcher, it is the app's only way into the Settings page, and it keeps its
 * update badge here.
 */
export default function LeftSidebarShell({
  settingsOpen,
  onToggleSettings,
  children,
}: LeftSidebarShellProps) {
  const updatePending = useSyncExternalStore(
    subscribeUpdateStore,
    getUpdatePending,
  );
  return (
    <aside
      style={{ width: LEFT_PANE_WIDTH }}
      className="relative flex shrink-0 flex-col overflow-hidden bg-frame select-none"
    >
      {/* FIRST child, so the strip sits directly under the chrome bar (the drag
          region and app icon live in `App`, ABOVE this `aside`). Still a SIBLING
          of the body div and never a child of it, which is what keeps it outside
          the body's `overflow-y-auto` scroller — ADR 0095's
          no-disappear-on-scroll guarantee. */}
      <div
        data-testid="left-pane-strip"
        className="flex shrink-0 items-center justify-center border-t border-transparent px-3 py-2"
      >
        <button
          type="button"
          aria-label="Settings"
          title="Settings"
          aria-pressed={settingsOpen}
          onClick={onToggleSettings}
          className={cn(
            "flex h-7 w-full items-center justify-center rounded-full transition-colors",
            settingsOpen
              ? "bg-selected text-foreground"
              : "text-foreground-subtle hover:bg-surface-hover hover:text-foreground",
          )}
        >
          <span className="relative flex size-4 shrink-0 items-center justify-center">
            <SettingsIcon className="size-4" />
            {updatePending && (
              <span
                data-testid="settings-mode-dot"
                data-indicator="attention"
                role="img"
                aria-label="Update available"
                className={cn(
                  "pointer-events-none absolute -right-0.5 -top-0.5 size-2 rounded-full",
                  TRAFFIC_LIGHT_BG_CLASS.attention,
                )}
              />
            )}
          </span>
        </button>
      </div>
      <div className="flex min-h-0 flex-1 flex-col">{children}</div>
    </aside>
  );
}
