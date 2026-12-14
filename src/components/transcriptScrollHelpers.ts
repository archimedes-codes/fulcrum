import type { RenderUnit } from "../lib/toolGroups";

/**
 * Pure DOM scroll-container predicates and helpers for `MessageList`.
 */

export function tailSignatureOf(lastUnit: RenderUnit | undefined): string {
  if (!lastUnit) return "";
  if (lastUnit.kind === "changes-group" || lastUnit.kind === "tool-group") {
    return `${lastUnit.kind}:${lastUnit.messages.length}`;
  }
  const m = lastUnit.message;
  if (m.kind === "agent-text" || m.kind === "agent-thought") {
    return `${m.kind}:${m.text.length}`;
  }
  if (m.kind === "tool-call") {
    return `tool:${m.id}:${m.status}`;
  }
  return m.kind;
}

export function scrollElementToBottom(scroller: HTMLElement | null): void {
  if (!scroller || scroller.clientHeight <= 0) return;
  if (scroller.scrollHeight <= scroller.clientHeight) return;
  const distance =
    scroller.scrollHeight - (scroller.scrollTop + scroller.clientHeight);
  if (distance <= 1) return;
  if (typeof scroller.scrollTo === "function") {
    scroller.scrollTo({ top: scroller.scrollHeight });
  } else {
    try {
      scroller.scrollTop = scroller.scrollHeight;
    } catch {
      // Read-only mock property in jsdom tests.
    }
  }
}

/**
 * Checks if an event occurred inside a nested scrollable element (e.g. code
 * block, diff viewer, or tool call output) that absorbs the scroll, rather
 * than the main transcript scroller.
 */
export function isInsideNestedScrollable(
  target: EventTarget | null,
  scroller: HTMLElement | null,
  deltaY?: number,
  deltaX?: number,
): boolean {
  let curr: Element | null =
    target instanceof Element ? target : ((target as Node)?.parentElement ?? null);
  if (!scroller || !curr || !scroller.contains(curr)) return false;

  while (curr && curr !== scroller && curr !== document.body) {
    const isClassScrollable =
      typeof curr.className === "string" &&
      /\boverflow-(y-)?(auto|scroll)\b/.test(curr.className);
    const style = window.getComputedStyle(curr);
    const isStyleScrollableY =
      style.overflowY === "auto" ||
      style.overflowY === "scroll" ||
      style.overflow === "auto" ||
      style.overflow === "scroll";
    const isStyleScrollableX =
      style.overflowX === "auto" || style.overflowX === "scroll";

    if (isClassScrollable || isStyleScrollableY) {
      if (curr.clientHeight > 0 && curr.scrollHeight > curr.clientHeight) {
        return true;
      }
      if (
        curr.clientHeight === 0 &&
        (isClassScrollable ||
          (curr instanceof HTMLElement &&
            (curr.style.overflowY === "auto" || curr.style.overflowY === "scroll")))
      ) {
        return true;
      }
    }

    if (
      (isStyleScrollableX ||
        (typeof curr.className === "string" &&
          /\boverflow-x-(auto|scroll)\b/.test(curr.className))) &&
      deltaX !== undefined &&
      Math.abs(deltaX) > Math.abs(deltaY ?? 0)
    ) {
      return true;
    }
    curr = curr.parentElement;
  }
  return false;
}

export function nowMs(): number {
  return typeof performance !== "undefined" ? performance.now() : Date.now();
}

export function isPreLandingStartReached(
  el: HTMLElement | null,
  hasLanded: boolean,
  isBottomLocked: boolean,
  userDetached: boolean,
): boolean {
  return Boolean(
    el &&
      el.clientHeight > 0 &&
      el.scrollHeight > el.clientHeight &&
      !hasLanded &&
      isBottomLocked &&
      !userDetached,
  );
}

/**
 * Checks if the transcript is shorter than the viewport (all content fits,
 * so the scroller cannot physically scroll).
 */
export function isTranscriptShort(scroller: HTMLElement | null): boolean {
  if (!scroller) return false;
  return scroller.clientHeight > 0 && scroller.scrollHeight <= scroller.clientHeight;
}
