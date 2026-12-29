import { createEffect, createMemo, createSignal, type Accessor } from "solid-js";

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
  disabled: Accessor<boolean>,
  routeKey: Accessor<string>,
  shouldSuppressFold?: () => boolean,
): { readonly folded: boolean; unfold: () => void } {
  const [folded, setFolded] = createSignal(false);
  let foldedCurrent = false;
  let lastY = 0;
  let accumDelta = 0;
  let lockedUntil = 0;
  let pendingState: boolean | null = null;
  let unlockTimer: number | null = null;

  const applyFold = (next: boolean) => {
    if (foldedCurrent === next) return;
    foldedCurrent = next;
    setFolded(next);
    accumDelta = 0;
    lockedUntil = performance.now() + SETTLE_LOCK_MS;
    pendingState = null;
    if (unlockTimer !== null) {
      window.clearTimeout(unlockTimer);
      unlockTimer = null;
    }
  };

  const unfold = () => {
    applyFold(false);
  };

  const currentRouteKey = createMemo(() => routeKey());
  createEffect(currentRouteKey, () => {
    applyFold(false);
    lastY = typeof window !== "undefined" ? window.scrollY : 0;
  });

  const isDisabled = createMemo(() => disabled());
  createEffect(isDisabled, (currentlyDisabled) => {
    if (currentlyDisabled) {
      applyFold(false);
      return;
    }
    if (typeof window === "undefined") return;
    const reducedMotion =
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    lastY = window.scrollY;
    accumDelta = 0;

    const schedulePending = (next: boolean) => {
      pendingState = next;
      if (unlockTimer !== null) return;
      const wait = Math.max(0, lockedUntil - performance.now());
      unlockTimer = window.setTimeout(() => {
        unlockTimer = null;
        const latest = pendingState;
        pendingState = null;
        if (latest !== null && latest !== foldedCurrent) {
          applyFold(latest);
        }
      }, wait);
    };

    const requestFold = (next: boolean) => {
      if (foldedCurrent === next) return;
      if (reducedMotion || performance.now() >= lockedUntil) {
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
        lastY = Math.max(0, Math.min(y, maxY));
        return;
      }

      const delta = y - lastY;
      lastY = y;

      if (y <= TOP_UNFOLD_ZONE_PX) {
        accumDelta = 0;
        requestFold(false);
        return;
      }

      // Ignore programmatic jumps larger than a viewport (e.g. anchor jump / restore).
      if (Math.abs(delta) > window.innerHeight) {
        accumDelta = 0;
        return;
      }

      if ((delta > 0 && accumDelta < 0) || (delta < 0 && accumDelta > 0)) {
        accumDelta = delta;
      } else {
        accumDelta += delta;
      }

      if (accumDelta >= FOLD_THRESHOLD_PX) {
        if (!shouldSuppressFold?.()) {
          requestFold(true);
        }
      } else if (accumDelta <= -FOLD_THRESHOLD_PX) {
        requestFold(false);
      }
    };

    window.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      window.removeEventListener("scroll", onScroll);
      if (unlockTimer !== null) {
        window.clearTimeout(unlockTimer);
        unlockTimer = null;
      }
    };
  });

  return {
    get folded() {
      return isDisabled() ? false : folded();
    },
    unfold,
  };
}
