import { useCallback, useEffect, useRef, useState } from "react";

const FOLD_THRESHOLD_PX = 8;
const TOP_UNFOLD_ZONE_PX = 48;
const SETTLE_LOCK_MS = 320;

/**
 * Tracks window scroll on mobile widths to fold the floating bottom dock into a
 * compact centered pill while reading down, and unfold on upward scroll, top-of-page,
 * route changes, or direct tap. Ignores huge jumps (restored positions / anchors)
 * and elastic overscroll bounce.
 */
export function useMobileDockFold(
  disabled: boolean,
  routeKey: string,
  shouldSuppressFold?: () => boolean,
) {
  const [folded, setFolded] = useState(false);
  const foldedRef = useRef(false);
  const lastYRef = useRef(0);
  const accumDeltaRef = useRef(0);
  const lockedUntilRef = useRef(0);
  const pendingStateRef = useRef<boolean | null>(null);
  const unlockTimerRef = useRef<number | null>(null);
  const shouldSuppressFoldRef = useRef(shouldSuppressFold);

  useEffect(() => {
    shouldSuppressFoldRef.current = shouldSuppressFold;
  }, [shouldSuppressFold]);

  const applyFold = useCallback((next: boolean) => {
    if (foldedRef.current === next) return;
    foldedRef.current = next;
    setFolded(next);
    accumDeltaRef.current = 0;
    lockedUntilRef.current = performance.now() + SETTLE_LOCK_MS;
    pendingStateRef.current = null;
    if (unlockTimerRef.current !== null) {
      window.clearTimeout(unlockTimerRef.current);
      unlockTimerRef.current = null;
    }
  }, []);

  const unfold = useCallback(() => {
    applyFold(false);
  }, [applyFold]);

  useEffect(() => {
    applyFold(false);
    lastYRef.current = typeof window !== "undefined" ? window.scrollY : 0;
  }, [routeKey, applyFold]);

  useEffect(() => {
    if (disabled) {
      applyFold(false);
      return;
    }
    if (typeof window === "undefined") return;
    const reducedMotion =
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    lastYRef.current = window.scrollY;
    accumDeltaRef.current = 0;

    const schedulePending = (next: boolean) => {
      pendingStateRef.current = next;
      if (unlockTimerRef.current !== null) return;
      const wait = Math.max(0, lockedUntilRef.current - performance.now());
      unlockTimerRef.current = window.setTimeout(() => {
        unlockTimerRef.current = null;
        const latest = pendingStateRef.current;
        pendingStateRef.current = null;
        if (latest !== null && latest !== foldedRef.current) {
          applyFold(latest);
        }
      }, wait);
    };

    const requestFold = (next: boolean) => {
      if (foldedRef.current === next) return;
      if (reducedMotion || performance.now() >= lockedUntilRef.current) {
        applyFold(next);
      } else {
        schedulePending(next);
      }
    };

    const onScroll = () => {
      const y = window.scrollY;
      const maxY = Math.max(0, document.documentElement.scrollHeight - window.innerHeight);
      // Ignore elastic overscroll past top or bottom edges.
      if (y < 0 || (maxY > 0 && y > maxY)) {
        lastYRef.current = Math.max(0, Math.min(y, maxY));
        return;
      }

      const delta = y - lastYRef.current;
      lastYRef.current = y;

      if (y <= TOP_UNFOLD_ZONE_PX) {
        accumDeltaRef.current = 0;
        requestFold(false);
        return;
      }

      // Ignore programmatic jumps larger than a viewport (e.g. anchor jump / restore).
      if (Math.abs(delta) > window.innerHeight) {
        accumDeltaRef.current = 0;
        return;
      }

      if ((delta > 0 && accumDeltaRef.current < 0) || (delta < 0 && accumDeltaRef.current > 0)) {
        accumDeltaRef.current = delta;
      } else {
        accumDeltaRef.current += delta;
      }

      if (accumDeltaRef.current >= FOLD_THRESHOLD_PX) {
        if (!shouldSuppressFoldRef.current?.()) {
          requestFold(true);
        }
      } else if (accumDeltaRef.current <= -FOLD_THRESHOLD_PX) {
        requestFold(false);
      }
    };

    window.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      window.removeEventListener("scroll", onScroll);
      if (unlockTimerRef.current !== null) {
        window.clearTimeout(unlockTimerRef.current);
        unlockTimerRef.current = null;
      }
    };
  }, [disabled, applyFold]);

  return { folded: disabled ? false : folded, unfold };
}
