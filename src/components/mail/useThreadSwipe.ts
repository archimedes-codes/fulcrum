import { useCallback, useEffect, useRef, useState } from "react";
import {
  animate,
  useMotionValue,
  useMotionValueEvent,
  type MotionValue,
} from "motion/react";

const DEADZONE_PX = 6;
const LOCK_RATIO = 1.5;
const STAGE1_SINGLE_PX = 84;
const STAGE1_DOUBLE_PX = 162;
const WHEEL_RELEASE_MS = 100;
const COAST_LOCKOUT_MS = 500;
const VELOCITY_PROJECTION_SECS = 0.15;
const SETTLE_DURATION_S = 0.35;
const SLIDE_OUT_DURATION_S = 0.2;
const COLLAPSE_DURATION_MS = 200;

export type SwipeSide = "left" | "right" | null;

export interface UseThreadSwipeOptions {
  enabled: boolean;
  mouseEnabled: boolean;
  /** Number of action pills revealed on the left side when swiping right (0 or 1). */
  rightSwipePillCount: number;
  /** Number of action pills revealed on the right side when swiping left (0, 1, or 2). */
  leftSwipePillCount: number;
  canFullSwipeRight: boolean;
  canFullSwipeLeft: boolean;
  isRowRemovingRight: boolean;
  isRowRemovingLeft: boolean;
  onFullSwipeRight?: () => void;
  onFullSwipeLeft?: () => void;
}

export interface UseThreadSwipeReturn {
  containerRef: React.RefObject<HTMLDivElement | null>;
  x: MotionValue<number>;
  activeSide: SwipeSide;
  openSide: SwipeSide;
  fullSwipeSide: SwipeSide;
  isAnimating: boolean;
  collapsing: boolean;
  close: () => void;
  consumeSuppressedClick: () => boolean;
  pointerHandlers: {
    onPointerDown: (e: React.PointerEvent<HTMLDivElement>) => void;
    onPointerMove: (e: React.PointerEvent<HTMLDivElement>) => void;
    onPointerUp: (e: React.PointerEvent<HTMLDivElement>) => void;
    onPointerCancel: (e: React.PointerEvent<HTMLDivElement>) => void;
  };
}

function prefersReducedMotion(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

function stage1Width(count: number): number {
  if (count <= 0) return 0;
  return count >= 2 ? STAGE1_DOUBLE_PX : STAGE1_SINGLE_PX;
}

function stage2Threshold(rowWidth: number, openWidth: number): number {
  const base = Math.max(openWidth + 48, rowWidth * 0.6);
  return Math.min(300, base);
}

function isInteractiveChild(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return Boolean(
    target.closest("button, a, input, select, textarea, [role='menuitem']"),
  );
}

export function useThreadSwipe(
  options: UseThreadSwipeOptions,
): UseThreadSwipeReturn {
  const {
    enabled,
    mouseEnabled,
    rightSwipePillCount,
    leftSwipePillCount,
  } = options;

  const containerRef = useRef<HTMLDivElement | null>(null);
  const x = useMotionValue(0);

  const [activeSide, setActiveSide] = useState<SwipeSide>(null);
  const [openSide, setOpenSide] = useState<SwipeSide>(null);
  const [fullSwipeSide, setFullSwipeSide] = useState<SwipeSide>(null);
  const [isAnimating, setIsAnimating] = useState(false);
  const [collapsing, setCollapsing] = useState(false);

  const activeSideRef = useRef<SwipeSide>(null);
  useMotionValueEvent(x, "change", (latest) => {
    const next: SwipeSide =
      latest > 0.5 ? "right" : latest < -0.5 ? "left" : null;
    if (next !== activeSideRef.current) {
      activeSideRef.current = next;
      setActiveSide(next);
    }
  });

  const optsRef = useRef(options);
  optsRef.current = options;

  const animStopRef = useRef<(() => void) | null>(null);
  const collapseTimerRef = useRef<number | null>(null);
  const suppressClickRef = useRef(false);
  const openSideRef = useRef<SwipeSide>(null);
  openSideRef.current = openSide;

  const stopActiveAnimation = useCallback(() => {
    animStopRef.current?.();
    animStopRef.current = null;
    if (collapseTimerRef.current !== null) {
      window.clearTimeout(collapseTimerRef.current);
      collapseTimerRef.current = null;
    }
  }, []);

  useEffect(() => () => stopActiveAnimation(), [stopActiveAnimation]);

  const settleTo = useCallback(
    (targetX: number, nextOpen: SwipeSide) => {
      stopActiveAnimation();
      setFullSwipeSide(null);
      setOpenSide(nextOpen);
      const reduced = prefersReducedMotion();
      if (reduced || Math.abs(x.get() - targetX) < 0.5) {
        x.set(targetX);
        setIsAnimating(false);
        return;
      }
      setIsAnimating(true);
      const controls = animate(x, targetX, {
        type: "tween",
        duration: SETTLE_DURATION_S,
        ease: [0.22, 1, 0.36, 1],
        onComplete: () => {
          setIsAnimating(false);
        },
      });
      animStopRef.current = () => controls.stop();
    },
    [stopActiveAnimation, x],
  );

  const close = useCallback(() => {
    settleTo(0, null);
  }, [settleTo]);

  const triggerFullSwipe = useCallback(
    (side: "left" | "right") => {
      stopActiveAnimation();
      const opts = optsRef.current;
      const removesRow =
        side === "right" ? opts.isRowRemovingRight : opts.isRowRemovingLeft;
      const callback =
        side === "right" ? opts.onFullSwipeRight : opts.onFullSwipeLeft;

      if (!removesRow) {
        setFullSwipeSide(null);
        callback?.();
        settleTo(0, null);
        return;
      }

      const reduced = prefersReducedMotion();
      if (reduced) {
        setFullSwipeSide(null);
        setOpenSide(null);
        setIsAnimating(false);
        x.set(0);
        callback?.();
        return;
      }

      const rowWidth = containerRef.current?.offsetWidth || 360;
      const slideTarget = side === "right" ? rowWidth : -rowWidth;
      setIsAnimating(true);
      setOpenSide(null);
      const controls = animate(x, slideTarget, {
        type: "tween",
        duration: SLIDE_OUT_DURATION_S,
        ease: [0.22, 1, 0.36, 1],
        onComplete: () => {
          setCollapsing(true);
          collapseTimerRef.current = window.setTimeout(() => {
            collapseTimerRef.current = null;
            setCollapsing(false);
            setIsAnimating(false);
            setFullSwipeSide(null);
            x.set(0);
            callback?.();
          }, COLLAPSE_DURATION_MS);
        },
      });
      animStopRef.current = () => controls.stop();
    },
    [settleTo, stopActiveAnimation, x],
  );

  const evaluateRelease = useCallback(
    (currentX: number, velocityPxPerSec: number) => {
      const opts = optsRef.current;
      const rowWidth = containerRef.current?.offsetWidth || 360;
      const rightOpen = stage1Width(opts.rightSwipePillCount);
      const leftOpen = stage1Width(opts.leftSwipePillCount);
      const rightFull = stage2Threshold(rowWidth, rightOpen);
      const leftFull = stage2Threshold(rowWidth, leftOpen);
      const projected = currentX + velocityPxPerSec * VELOCITY_PROJECTION_SECS;

      if (currentX > 0 && rightOpen > 0) {
        if (opts.canFullSwipeRight && currentX >= rightFull) {
          triggerFullSwipe("right");
          return;
        }
        if (projected >= rightOpen * 0.5) {
          settleTo(rightOpen, "right");
          return;
        }
        settleTo(0, null);
        return;
      }

      if (currentX < 0 && leftOpen > 0) {
        if (opts.canFullSwipeLeft && -currentX >= leftFull) {
          triggerFullSwipe("left");
          return;
        }
        if (-projected >= leftOpen * 0.5) {
          settleTo(-leftOpen, "left");
          return;
        }
        settleTo(0, null);
        return;
      }

      settleTo(0, null);
    },
    [settleTo, triggerFullSwipe],
  );

  const updateFullSwipeIndicator = useCallback((nextX: number) => {
    const opts = optsRef.current;
    const rowWidth = containerRef.current?.offsetWidth || 360;
    const rightOpen = stage1Width(opts.rightSwipePillCount);
    const leftOpen = stage1Width(opts.leftSwipePillCount);
    if (
      opts.canFullSwipeRight &&
      rightOpen > 0 &&
      nextX >= stage2Threshold(rowWidth, rightOpen)
    ) {
      setFullSwipeSide("right");
    } else if (
      opts.canFullSwipeLeft &&
      leftOpen > 0 &&
      -nextX >= stage2Threshold(rowWidth, leftOpen)
    ) {
      setFullSwipeSide("left");
    } else {
      setFullSwipeSide(null);
    }
  }, []);

  const hasActions = rightSwipePillCount > 0 || leftSwipePillCount > 0;

  // Non-passive wheel gesture handler for trackpad horizontal swiping.
  useEffect(() => {
    const el = containerRef.current;
    if (!el || !enabled || !hasActions) return;

    let locked: "none" | "horizontal" | "vertical" = "none";
    let accumDx = 0;
    let accumDy = 0;
    let releaseTimer: ReturnType<typeof setTimeout> | null = null;
    let coastUntil = 0;
    let coastDir = 0;
    let lastCoastAbsDelta = 0;
    let lastEventTime = 0;
    let velocity = 0;

    const clearReleaseTimer = () => {
      if (releaseTimer !== null) {
        clearTimeout(releaseTimer);
        releaseTimer = null;
      }
    };

    const onWheel = (e: WheelEvent) => {
      if (e.deltaMode !== 0) return;

      const now = performance.now();
      const opts = optsRef.current;
      const rightOpen = stage1Width(opts.rightSwipePillCount);
      const leftOpen = stage1Width(opts.leftSwipePillCount);
      if (rightOpen === 0 && leftOpen === 0) return;

      // Trackpad inertia coasting lockout after synthetic release.
      if (now < coastUntil) {
        const curDir = Math.sign(e.deltaX);
        const absDx = Math.abs(e.deltaX);
        const reversed = curDir !== 0 && coastDir !== 0 && curDir !== coastDir;
        const spiked = absDx > lastCoastAbsDelta * 1.5 && absDx > 8;
        if (!reversed && !spiked) {
          lastCoastAbsDelta = absDx;
          if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) {
            e.preventDefault();
          }
          return;
        }
        coastUntil = 0;
      }

      if (locked === "none") {
        accumDx += e.deltaX;
        accumDy += e.deltaY;
        const absX = Math.abs(accumDx);
        const absY = Math.abs(accumDy);
        if (absX < DEADZONE_PX && absY < DEADZONE_PX) return;
        if (absX > absY * LOCK_RATIO) {
          locked = "horizontal";
          stopActiveAnimation();
          setIsAnimating(true);
        } else {
          locked = "vertical";
          clearReleaseTimer();
          releaseTimer = setTimeout(() => {
            locked = "none";
            accumDx = 0;
            accumDy = 0;
          }, WHEEL_RELEASE_MS);
          return;
        }
      }

      if (locked === "vertical") {
        clearReleaseTimer();
        releaseTimer = setTimeout(() => {
          locked = "none";
          accumDx = 0;
          accumDy = 0;
        }, WHEEL_RELEASE_MS);
        return;
      }

      // Horizontally locked: prevent browser back/forward navigation.
      e.preventDefault();
      const dx = -e.deltaX;
      const dt = Math.max(8, now - lastEventTime);
      if (lastEventTime > 0) {
        velocity = (dx / dt) * 1000;
      }
      lastEventTime = now;

      const rowWidth = el.offsetWidth || 360;
      const maxRight =
        rightOpen > 0
          ? opts.canFullSwipeRight
            ? rowWidth
            : rightOpen * 1.25
          : 0;
      const maxLeft =
        leftOpen > 0
          ? opts.canFullSwipeLeft
            ? rowWidth
            : leftOpen * 1.25
          : 0;

      const rawNext = x.get() + dx;
      const clamped = Math.max(-maxLeft, Math.min(maxRight, rawNext));
      x.set(clamped);
      updateFullSwipeIndicator(clamped);

      const currentDeltaDir = Math.sign(e.deltaX);
      const currentAbsDelta = Math.abs(e.deltaX);

      clearReleaseTimer();
      releaseTimer = setTimeout(() => {
        const finalX = x.get();
        locked = "none";
        accumDx = 0;
        accumDy = 0;
        lastEventTime = 0;
        coastUntil = performance.now() + COAST_LOCKOUT_MS;
        coastDir = currentDeltaDir;
        lastCoastAbsDelta = currentAbsDelta;
        evaluateRelease(finalX, velocity);
        velocity = 0;
      }, WHEEL_RELEASE_MS);
    };

    el.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      el.removeEventListener("wheel", onWheel);
      clearReleaseTimer();
    };
  }, [
    enabled,
    hasActions,
    evaluateRelease,
    stopActiveAnimation,
    updateFullSwipeIndicator,
    x,
  ]);

  // Optional mouse / pointer drag state.
  const pointerStateRef = useRef<{
    active: boolean;
    pointerId: number;
    startX: number;
    startY: number;
    baseX: number;
    locked: "none" | "horizontal" | "vertical";
    lastX: number;
    lastTime: number;
    velocity: number;
  } | null>(null);

  const onPointerDown = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (!enabled || !mouseEnabled) return;
      if (e.button !== 0) return;
      if (isInteractiveChild(e.target)) return;
      const rightOpen = stage1Width(rightSwipePillCount);
      const leftOpen = stage1Width(leftSwipePillCount);
      if (rightOpen === 0 && leftOpen === 0) return;

      pointerStateRef.current = {
        active: true,
        pointerId: e.pointerId,
        startX: e.clientX,
        startY: e.clientY,
        baseX: x.get(),
        locked: "none",
        lastX: e.clientX,
        lastTime: performance.now(),
        velocity: 0,
      };
    },
    [enabled, leftSwipePillCount, mouseEnabled, rightSwipePillCount, x],
  );

  const onPointerMove = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      const ps = pointerStateRef.current;
      if (!ps || !ps.active || ps.pointerId !== e.pointerId) return;

      const dx = e.clientX - ps.startX;
      const dy = e.clientY - ps.startY;

      if (ps.locked === "none") {
        if (Math.abs(dx) < DEADZONE_PX && Math.abs(dy) < DEADZONE_PX) return;
        if (Math.abs(dx) > Math.abs(dy) * LOCK_RATIO) {
          ps.locked = "horizontal";
          stopActiveAnimation();
          setIsAnimating(true);
          try {
            e.currentTarget.setPointerCapture(e.pointerId);
          } catch {
            // Synthetic pointer events in jsdom may not support capture.
          }
        } else {
          ps.locked = "vertical";
          return;
        }
      }

      if (ps.locked !== "horizontal") return;

      const now = performance.now();
      const dt = Math.max(8, now - ps.lastTime);
      ps.velocity = ((e.clientX - ps.lastX) / dt) * 1000;
      ps.lastX = e.clientX;
      ps.lastTime = now;

      const opts = optsRef.current;
      const rowWidth = containerRef.current?.offsetWidth || 360;
      const rightOpen = stage1Width(opts.rightSwipePillCount);
      const leftOpen = stage1Width(opts.leftSwipePillCount);
      const maxRight =
        rightOpen > 0
          ? opts.canFullSwipeRight
            ? rowWidth
            : rightOpen * 1.25
          : 0;
      const maxLeft =
        leftOpen > 0
          ? opts.canFullSwipeLeft
            ? rowWidth
            : leftOpen * 1.25
          : 0;

      const clamped = Math.max(-maxLeft, Math.min(maxRight, ps.baseX + dx));
      x.set(clamped);
      updateFullSwipeIndicator(clamped);
    },
    [stopActiveAnimation, updateFullSwipeIndicator, x],
  );

  const finishPointer = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      const ps = pointerStateRef.current;
      if (!ps || !ps.active || ps.pointerId !== e.pointerId) return;
      pointerStateRef.current = null;
      if (ps.locked === "horizontal") {
        suppressClickRef.current = true;
        try {
          e.currentTarget.releasePointerCapture(e.pointerId);
        } catch {
          // Ignore if capture was not held.
        }
        evaluateRelease(x.get(), ps.velocity);
      }
    },
    [evaluateRelease, x],
  );

  const consumeSuppressedClick = useCallback(() => {
    if (suppressClickRef.current) {
      suppressClickRef.current = false;
      return true;
    }
    if (openSideRef.current !== null) {
      close();
      return true;
    }
    return false;
  }, [close]);

  return {
    containerRef,
    x,
    activeSide,
    openSide,
    fullSwipeSide,
    isAnimating,
    collapsing,
    close,
    consumeSuppressedClick,
    pointerHandlers: {
      onPointerDown,
      onPointerMove,
      onPointerUp: finishPointer,
      onPointerCancel: finishPointer,
    },
  };
}
