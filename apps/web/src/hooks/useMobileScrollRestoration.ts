import { createEffect, createMemo, onSettled, untrack, type Accessor } from "solid-js";
import { useBeforeLeave, useLocation } from "@solidjs/router";

const MAX_SAVED_ENTRIES = 64;
const DESKTOP_MEDIA_QUERY = "(min-width: 1025px)";
const RESTORE_SETTLE_TIMEOUT_MS = 1500;

type NavigationKind = "POP" | "PUSH" | "REPLACE";

interface PendingNavigation {
  type: NavigationKind;
  targetUrl?: string;
  delta?: number;
}

function isDesktopViewport(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia(DESKTOP_MEDIA_QUERY).matches
  );
}

function scrollWindowTo(top: number) {
  if (typeof window === "undefined" || typeof window.scrollTo !== "function") return;
  try {
    window.scrollTo({ top, left: 0, behavior: "auto" });
  } catch {
    // happy-dom / jsdom environments may not implement window.scrollTo.
  }
}

function readBrowserDepth(): number | null {
  if (typeof window === "undefined") return null;
  const state: unknown = window.history.state;
  if (typeof state === "object" && state !== null && "_depth" in state) {
    return typeof state._depth === "number" ? state._depth : null;
  }
  return null;
}

function normalizeTargetUrl(to: string): string {
  try {
    const parsed = new URL(to.startsWith("/") ? `http://localhost${to}` : to, "http://localhost");
    return `${parsed.pathname}${parsed.search}${parsed.hash}`;
  } catch {
    return to;
  }
}

/**
 * Restores document scroll position on mobile viewports (< 1025px), where window
 * is the scroll container: new routes open at top, same-route replace keeps or
 * migrates its offset, and browser Back/Forward waits until async route content
 * is scrollable before restoring the saved offset. Returns a getter indicating
 * whether the active entry is restoring a saved POP reading position so route
 * hash anchors do not override it.
 */
export function useMobileScrollRestoration(ready: Accessor<boolean>): () => boolean {
  const location = useLocation();
  const savedPositions = new Map<string, number>();

  // @solidjs/router@2 returns "" for location.key and has no useNavigationType(),
  // so track per-entry keys via a local history mirror plus beforeLeave / popstate.
  let nextEntryId = 1;
  const createEntryKey = () => `entry-${nextEntryId++}`;

  let currentKey = createEntryKey();
  const entryStack: Array<{ key: string; url: string }> = [];
  let entryIndex = 0;
  let lastBrowserDepth = readBrowserDepth();
  let pendingNav: PendingNavigation | null = null;
  let prev: { key: string; pathname: string; url: string; state: unknown } | null = null;
  let pendingRestore: { key: string; top: number } | null = null;
  let restoredKey: string | null = null;

  useBeforeLeave((event) => {
    if (event.defaultPrevented) return;
    if (typeof event.to === "number") {
      pendingNav = { type: "POP", delta: event.to };
      return;
    }
    pendingNav = {
      type: event.options?.replace ? "REPLACE" : "PUSH",
      targetUrl: normalizeTargetUrl(event.to),
    };
  });

  onSettled(() => {
    if (typeof window === "undefined" || !("scrollRestoration" in window.history)) return;
    const previous = window.history.scrollRestoration;
    window.history.scrollRestoration = "manual";
    return () => {
      window.history.scrollRestoration = previous;
    };
  });

  const rememberPosition = (key: string, top: number) => {
    savedPositions.delete(key);
    savedPositions.set(key, top);
    while (savedPositions.size > MAX_SAVED_ENTRIES) {
      const oldest = savedPositions.keys().next().value;
      if (oldest === undefined) break;
      savedPositions.delete(oldest);
    }
  };

  const tryApplyPendingRestore = () => {
    if (!pendingRestore || pendingRestore.key !== currentKey || !untrack(ready)) return;
    if (isDesktopViewport()) {
      pendingRestore = null;
      return;
    }
    if (pendingRestore.top <= 0) {
      scrollWindowTo(0);
      pendingRestore = null;
      return;
    }
    const maxScroll = Math.max(0, document.documentElement.scrollHeight - window.innerHeight);
    if (maxScroll >= pendingRestore.top) {
      scrollWindowTo(pendingRestore.top);
      pendingRestore = null;
    } else if (maxScroll > 0) {
      scrollWindowTo(maxScroll);
    }
  };

  onSettled(() => {
    if (typeof window === "undefined") return;

    const onScroll = () => {
      if (isDesktopViewport() || !ready() || pendingRestore) return;
      const top = window.scrollY;
      if (top === 0 && !savedPositions.has(currentKey)) return;
      rememberPosition(currentKey, top);
    };

    const cancelPending = () => {
      pendingRestore = null;
    };

    const onPopState = () => {
      pendingNav =
        pendingNav?.type === "POP" && pendingNav.delta !== undefined ? pendingNav : { type: "POP" };
    };

    window.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("wheel", cancelPending, { passive: true });
    window.addEventListener("touchstart", cancelPending, { passive: true });
    window.addEventListener("popstate", onPopState);
    return () => {
      window.removeEventListener("scroll", onScroll);
      window.removeEventListener("wheel", cancelPending);
      window.removeEventListener("touchstart", cancelPending);
      window.removeEventListener("popstate", onPopState);
    };
  });

  const locationSnapshot = createMemo(() => ({
    pathname: location.pathname,
    search: location.search,
    hash: location.hash,
    state: location.state,
  }));

  const resolvePopEntry = (url: string, delta: number | null): string => {
    if (delta !== null && delta !== 0) {
      const candidateIndex = entryIndex + delta;
      const candidate = entryStack[candidateIndex];
      if (candidate && candidate.url === url) {
        entryIndex = candidateIndex;
        return candidate.key;
      }
    }

    for (let offset = 1; offset < entryStack.length; offset += 1) {
      const backward = entryStack[entryIndex - offset];
      if (backward && backward.url === url) {
        entryIndex -= offset;
        return backward.key;
      }
      const forward = entryStack[entryIndex + offset];
      if (forward && forward.url === url) {
        entryIndex += offset;
        return forward.key;
      }
    }

    const nextKey = createEntryKey();
    if (delta !== null && delta < 0) {
      entryStack.unshift({ key: nextKey, url });
      entryIndex = 0;
    } else {
      entryStack.push({ key: nextKey, url });
      entryIndex = entryStack.length - 1;
    }
    return nextKey;
  };

  createEffect(locationSnapshot, (snapshot) => {
    const url = `${snapshot.pathname}${snapshot.search}${snapshot.hash}`;
    const currentBrowserDepth = readBrowserDepth();
    const depthDelta =
      currentBrowserDepth !== null && lastBrowserDepth !== null
        ? currentBrowserDepth - lastBrowserDepth
        : null;
    lastBrowserDepth = currentBrowserDepth;

    if (!prev) {
      entryStack.push({ key: currentKey, url });
      entryIndex = 0;
      prev = { key: currentKey, pathname: snapshot.pathname, url, state: snapshot.state };
      pendingNav = null;
      return;
    }

    if (prev.url === url && Object.is(prev.state, snapshot.state)) {
      pendingNav = null;
      return;
    }

    const nav = pendingNav;
    pendingNav = null;

    let navigationType: NavigationKind;
    if (nav?.type === "POP") {
      navigationType = "POP";
    } else if (nav?.type === "REPLACE" && (nav.targetUrl === undefined || nav.targetUrl === url)) {
      navigationType = "REPLACE";
    } else if (nav?.type === "PUSH" && (nav.targetUrl === undefined || nav.targetUrl === url)) {
      navigationType = "PUSH";
    } else {
      navigationType = "POP";
    }

    const prevEntry = prev;
    let nextKey: string;
    if (navigationType === "PUSH") {
      entryStack.splice(entryIndex + 1);
      nextKey = createEntryKey();
      entryStack.push({ key: nextKey, url });
      entryIndex = entryStack.length - 1;
    } else if (navigationType === "REPLACE") {
      nextKey = createEntryKey();
      entryStack[entryIndex] = { key: nextKey, url };
    } else {
      nextKey = resolvePopEntry(url, nav?.delta ?? depthDelta);
    }

    currentKey = nextKey;
    prev = { key: nextKey, pathname: snapshot.pathname, url, state: snapshot.state };

    if (isDesktopViewport()) {
      pendingRestore = null;
      restoredKey = null;
      return;
    }

    if (navigationType === "POP") {
      if (savedPositions.has(nextKey)) {
        const saved = savedPositions.get(nextKey)!;
        pendingRestore = { key: nextKey, top: saved };
        restoredKey = nextKey;
        tryApplyPendingRestore();
      } else {
        pendingRestore = null;
        restoredKey = null;
        scrollWindowTo(0);
      }
      return;
    }

    if (navigationType === "REPLACE" && prevEntry.pathname === snapshot.pathname) {
      if (restoredKey === prevEntry.key) {
        restoredKey = nextKey;
      }
      if (pendingRestore && pendingRestore.key === prevEntry.key) {
        const migratedTop = pendingRestore.top;
        pendingRestore = { key: nextKey, top: migratedTop };
        rememberPosition(nextKey, migratedTop);
        tryApplyPendingRestore();
      } else {
        pendingRestore = null;
        if (untrack(ready) && (savedPositions.has(prevEntry.key) || window.scrollY > 0)) {
          rememberPosition(nextKey, window.scrollY);
        }
      }
      return;
    }

    pendingRestore = null;
    restoredKey = null;
    if (prevEntry.pathname !== snapshot.pathname) {
      scrollWindowTo(0);
    }
  });

  createEffect(
    () => ({ ready: ready(), location: locationSnapshot() }),
    ({ ready: isReady }) => {
      if (!isReady || !pendingRestore) return;
      tryApplyPendingRestore();
      if (!pendingRestore) return;

      const timer = window.setTimeout(() => {
        pendingRestore = null;
      }, RESTORE_SETTLE_TIMEOUT_MS);

      if (typeof ResizeObserver === "undefined") {
        return () => window.clearTimeout(timer);
      }

      const observer = new ResizeObserver(() => {
        tryApplyPendingRestore();
        if (!pendingRestore) {
          window.clearTimeout(timer);
          observer.disconnect();
        }
      });
      observer.observe(document.body);
      return () => {
        window.clearTimeout(timer);
        observer.disconnect();
      };
    },
  );

  return () => !isDesktopViewport() && restoredKey === currentKey;
}
