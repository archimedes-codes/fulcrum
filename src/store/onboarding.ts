import { create } from "zustand";
import { ONBOARDING_STEPS } from "../lib/onboarding";

const COMPLETED_STORAGE_KEY = "fulcrum:onboarding:completed:v1";
const INTRODUCED_SPACES_KEY = "fulcrum:onboarding:space-intro:v1";

const STEP_STORAGE_KEY = "fulcrum:onboarding:step:v1";

function savedProgress() {
  try {
    const [id, mode] = (
      window.localStorage.getItem(STEP_STORAGE_KEY) ?? ""
    ).split(":");
    const index = ONBOARDING_STEPS.findIndex((step) => step.id === id);
    return index < 0
      ? undefined
      : { step: index, skipAI: mode === "mail-only" };
  } catch {
    return undefined;
  }
}

function saveStep(step: number, skipAI: boolean): void {
  try {
    window.localStorage.setItem(
      STEP_STORAGE_KEY,
      ONBOARDING_STEPS[step].id + (skipAI ? ":mail-only" : ""),
    );
  } catch {
    // Storage is optional; navigation still works in memory.
  }
}

function readCompleted(): boolean {
  if (typeof window === "undefined" || !window.localStorage) return false;
  try {
    return window.localStorage.getItem(COMPLETED_STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

function writeCompleted(completed: boolean): void {
  if (typeof window === "undefined" || !window.localStorage) return;
  try {
    if (completed) {
      window.localStorage.removeItem(STEP_STORAGE_KEY);
      window.localStorage.setItem(COMPLETED_STORAGE_KEY, "1");
    } else {
      window.localStorage.removeItem(COMPLETED_STORAGE_KEY);
    }
  } catch {
    // Private mode / quota — keep in-memory state working.
  }
}

function readIntroducedSpaces(): string[] {
  if (typeof window === "undefined" || !window.localStorage) return [];
  try {
    const raw = window.localStorage.getItem(INTRODUCED_SPACES_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter((v): v is string => typeof v === "string" && v !== "");
  } catch {
    return [];
  }
}

function writeIntroducedSpaces(paths: string[]): void {
  if (typeof window === "undefined" || !window.localStorage) return;
  try {
    window.localStorage.setItem(INTRODUCED_SPACES_KEY, JSON.stringify(paths));
  } catch {
    // Private mode / quota — keep in-memory state working.
  }
}

function clampStep(step: number): number {
  return Math.max(0, Math.min(ONBOARDING_STEPS.length - 1, Math.trunc(step)));
}

interface OnboardingState {
  /** Whether the onboarding wizard is currently visible. */
  open: boolean;
  /** Whether first-run auto-open is armed (set by `main.tsx` on real app boot). */
  autoOpenArmed: boolean;
  /** Zero-based step index into `ONBOARDING_STEPS`. */
  step: number;
  skipAI: boolean;
  /** Whether onboarding has already completed (or been auto-marked for an existing install). */
  completed: boolean;
  /** Whether Step 5 should apply the Default workflow to the opened Space. */
  applyDefaultWorkflow: boolean;
  /** Canonical Space paths that have already run the one-time Space intro skill. */
  introducedSpaces: string[];

  armAutoOpen: () => void;
  autoStart: (hasProviders: boolean) => void;
  start: (initialStep?: number) => void;
  setStep: (step: number, skipAI?: boolean) => void;
  setApplyDefaultWorkflow: (apply: boolean) => void;
  dismiss: () => void;
  markCompleted: () => void;
  hasIntroducedSpace: (spacePath: string) => boolean;
  markSpaceIntroduced: (spacePath: string) => void;
}

export const useOnboarding = create<OnboardingState>((set, get) => ({
  open: false,
  autoOpenArmed: false,
  step: 0,
  skipAI: false,
  completed: readCompleted(),
  applyDefaultWorkflow: true,
  introducedSpaces: readIntroducedSpaces(),

  armAutoOpen: () => {
    set({ autoOpenArmed: true });
  },

  autoStart: (hasProviders) => {
    const state = get();
    if (!state.autoOpenArmed || state.completed || state.open) return;
    const resume = savedProgress();
    if (resume === undefined && hasProviders) {
      state.markCompleted();
      return;
    }
    state.start();
  },

  start: (initialStep) => {
    const resume = initialStep === undefined ? savedProgress() : undefined;
    const step = clampStep(initialStep ?? resume?.step ?? 0);
    const skipAI = resume?.skipAI ?? false;
    if (!get().completed) saveStep(step, skipAI);
    set({
      open: true,
      step,
      skipAI,
      applyDefaultWorkflow: true,
    });
  },

  setStep: (step, skipAI = get().skipAI) => {
    const next = clampStep(step);
    if (get().open && !get().completed) saveStep(next, skipAI);
    set({ step: next, skipAI });
  },

  setApplyDefaultWorkflow: (apply) => {
    set({ applyDefaultWorkflow: apply });
  },

  dismiss: () => {
    writeCompleted(true);
    set({
      open: false,
      completed: true,
    });
  },

  markCompleted: () => {
    writeCompleted(true);
    set({ completed: true });
  },

  hasIntroducedSpace: (spacePath) => {
    return get().introducedSpaces.includes(spacePath);
  },

  markSpaceIntroduced: (spacePath) => {
    const trimmed = spacePath.trim();
    if (!trimmed) return;
    const current = get().introducedSpaces;
    if (current.includes(trimmed)) return;
    const next = [...current, trimmed];
    writeIntroducedSpaces(next);
    set({ introducedSpaces: next });
  },
}));
