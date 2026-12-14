import { useEffect } from "react";
import { isTranscriptShort } from "../components/transcriptScrollHelpers";

const SCROLL_DURATION_MS = 180;

function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

function easeOutCubic(t: number): number {
  return 1 - (1 - t) ** 3;
}

export interface UseTranscriptPageKeysOptions {
  getScroller: () => HTMLElement | null;
  onUnlockBottom: () => void;
}

/**
 * Lets PageUp / PageDown smoothly scroll the active chat transcript from
 * anywhere in the workspace (including while focus is in the composer textarea),
 * unless focus is inside a modal dialog, menu, or listbox.
 *
 * Uses a custom rAF ease-out animation (rather than CSS/native `behavior:
 * "smooth"`) so rapid taps accumulate cleanly and behave identically across
 * Linux WebKitGTK, macOS WKWebView, and Windows WebView2.
 */
export function useTranscriptPageKeys({
  getScroller,
  onUnlockBottom,
}: UseTranscriptPageKeysOptions): void {
  useEffect(() => {
    let rafId: number | null = null;
    let activeTarget: number | null = null;
    let activeScroller: HTMLElement | null = null;

    const cancelAnim = () => {
      if (rafId !== null) {
        cancelAnimationFrame(rafId);
        rafId = null;
      }
      activeTarget = null;
      activeScroller = null;
    };

    const animateScrollBy = (scroller: HTMLElement, delta: number) => {
      const maxTop = Math.max(0, scroller.scrollHeight - scroller.clientHeight);
      const base =
        activeScroller === scroller && activeTarget !== null
          ? activeTarget
          : scroller.scrollTop;
      const target = Math.max(0, Math.min(maxTop, base + delta));

      if (prefersReducedMotion() || typeof requestAnimationFrame !== "function") {
        cancelAnim();
        scroller.scrollTop = target;
        return;
      }

      const startTop = scroller.scrollTop;
      const distance = target - startTop;
      if (Math.abs(distance) < 1) {
        cancelAnim();
        return;
      }

      if (rafId !== null) {
        cancelAnimationFrame(rafId);
        rafId = null;
      }
      activeScroller = scroller;
      activeTarget = target;
      const startTime =
        typeof performance !== "undefined" ? performance.now() : Date.now();

      const step = (now: number) => {
        const elapsed = Math.max(0, now - startTime);
        const progress = Math.min(1, elapsed / SCROLL_DURATION_MS);
        scroller.scrollTop = startTop + distance * easeOutCubic(progress);
        if (progress < 1) {
          rafId = requestAnimationFrame(step);
        } else {
          rafId = null;
          activeTarget = null;
          activeScroller = null;
        }
      };

      rafId = requestAnimationFrame(step);
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) {
        return;
      }
      const isPageUp = e.key === "PageUp" || e.code === "PageUp";
      const isPageDown = e.key === "PageDown" || e.code === "PageDown";
      if (!isPageUp && !isPageDown) return;

      const target = e.target instanceof Element ? e.target : null;
      if (
        target?.closest(
          '[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]',
        )
      ) {
        return;
      }

      const scroller = getScroller();
      if (!scroller || isTranscriptShort(scroller)) return;

      const pageStep = Math.max(120, Math.round(scroller.clientHeight * 0.85));
      const delta = isPageUp ? -pageStep : pageStep;

      if (isPageUp) {
        onUnlockBottom();
      }

      e.preventDefault();
      e.stopPropagation();
      animateScrollBy(scroller, delta);
    };

    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("wheel", cancelAnim, { passive: true });
    window.addEventListener("pointerdown", cancelAnim, { passive: true });
    return () => {
      cancelAnim();
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("wheel", cancelAnim);
      window.removeEventListener("pointerdown", cancelAnim);
    };
  }, [getScroller, onUnlockBottom]);
}
