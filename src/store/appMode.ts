import { create } from "zustand";

/**
 * THE CLIENT HAS EXACTLY ONE MODE.
 *
 * This type used to be a three-member union (`"spaces" | "chat" | "mail"`) and
 * a store around it that answered "which workspace am I in". The Spaces and
 * Chat modes are gone — the board, the task/stage graph, the workflow canvas
 * and the third session tenant were all cut — so the question the store asked
 * no longer has more than one answer.
 *
 * THE TYPE STAYS, AND IT IS NOT A REMNANT TO BE CLEANED UP. `App`'s view union
 * is `"settings"` and this is `"mail"`: the two are different axes (the mode is
 * WHAT the app is, the view is WHERE you are inside it), and collapsing them
 * would make "Settings is open while Mail is the mode" unspellable. Every
 * `AppMode`-typed prop and every `=== "mail"` guard keeps its shape, so the day
 * a second mode returns the change lands in one union instead of in every call
 * site.
 *
 * `DEFAULT_MODE_ORDER` and `effectiveModeOrder` are GONE with the switcher: a
 * mode order over one mode is not an ordering, and `modeForLaunch` /
 * `modeAfterSettingsChange` — the two rules that decided which segment a launch
 * opened in and what happened when one was switched off — have no question left
 * to answer. `modeChosen` and `applyLaunchMode` went with them for the same
 * reason: both existed to protect a choice the launch effect could otherwise
 * undo, and there is no longer a choice to make.
 */
export type AppMode = "mail";

export interface AppModeState {
  /** Always `"mail"`. Kept because the type is: see above. */
  mode: AppMode;
  mailSidecarOpen: boolean;
  pendingSettingsSection: string | null;
  returnToWorkspaceNonce: number;
  setMode: (mode: AppMode) => void;
  setMailSidecarOpen: (open: boolean) => void;
  toggleMailSidecar: () => void;
  requestSettingsSection: (section: string) => void;
  clearPendingSettingsSection: () => void;
  requestReturnToWorkspace: () => void;
}

export const useAppMode = create<AppModeState>((set) => ({
  mode: "mail",
  mailSidecarOpen: false,
  pendingSettingsSection: null,
  returnToWorkspaceNonce: 0,
  setMode: (mode) => set({ mode }),
  setMailSidecarOpen: (open) => set({ mailSidecarOpen: open }),
  toggleMailSidecar: () =>
    set((state) => ({ mailSidecarOpen: !state.mailSidecarOpen })),
  requestSettingsSection: (section) =>
    set({ pendingSettingsSection: section }),
  clearPendingSettingsSection: () => set({ pendingSettingsSection: null }),
  requestReturnToWorkspace: () =>
    set((state) => ({
      returnToWorkspaceNonce: state.returnToWorkspaceNonce + 1,
    })),
}));
