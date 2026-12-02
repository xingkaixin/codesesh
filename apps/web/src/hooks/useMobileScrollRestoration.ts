import { useCallback, useEffect, useLayoutEffect, useRef } from "react";
import { useLocation, useNavigationType } from "react-router-dom";

const MAX_SAVED_ENTRIES = 64;
const DESKTOP_MEDIA_QUERY = "(min-width: 1025px)";
const RESTORE_SETTLE_TIMEOUT_MS = 1500;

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
    // jsdom does not implement window.scrollTo.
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
export function useMobileScrollRestoration(ready: boolean): () => boolean {
  const location = useLocation();
  const navigationType = useNavigationType();
  const savedPositionsRef = useRef<Map<string, number>>(new Map());
  const prevRef = useRef<{ key: string; pathname: string } | null>(null);
  const pendingRestoreRef = useRef<{ key: string; top: number } | null>(null);
  const restoredKeyRef = useRef<string | null>(null);
  const readyRef = useRef(ready);
  const locationKeyRef = useRef(location.key);

  useLayoutEffect(() => {
    readyRef.current = ready;
    locationKeyRef.current = location.key;
  }, [ready, location.key]);

  useEffect(() => {
    if (typeof window === "undefined" || !("scrollRestoration" in window.history)) return;
    const previous = window.history.scrollRestoration;
    window.history.scrollRestoration = "manual";
    return () => {
      window.history.scrollRestoration = previous;
    };
  }, []);

  const rememberPosition = useCallback((key: string, top: number) => {
    const map = savedPositionsRef.current;
    map.delete(key);
    map.set(key, top);
    while (map.size > MAX_SAVED_ENTRIES) {
      const oldest = map.keys().next().value;
      if (oldest === undefined) break;
      map.delete(oldest);
    }
  }, []);

  const tryApplyPendingRestore = useCallback(() => {
    const pending = pendingRestoreRef.current;
    if (!pending || pending.key !== locationKeyRef.current || !readyRef.current) return;
    if (isDesktopViewport()) {
      pendingRestoreRef.current = null;
      return;
    }
    if (pending.top <= 0) {
      scrollWindowTo(0);
      pendingRestoreRef.current = null;
      return;
    }
    const maxScroll = Math.max(0, document.documentElement.scrollHeight - window.innerHeight);
    if (maxScroll >= pending.top) {
      scrollWindowTo(pending.top);
      pendingRestoreRef.current = null;
    } else if (maxScroll > 0) {
      scrollWindowTo(maxScroll);
    }
  }, []);

  useEffect(() => {
    if (typeof window === "undefined") return;
    const onScroll = () => {
      if (isDesktopViewport() || !readyRef.current || pendingRestoreRef.current) return;
      const top = window.scrollY;
      if (top === 0 && !savedPositionsRef.current.has(locationKeyRef.current)) return;
      rememberPosition(locationKeyRef.current, top);
    };
    const cancelPending = () => {
      pendingRestoreRef.current = null;
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("wheel", cancelPending, { passive: true });
    window.addEventListener("touchstart", cancelPending, { passive: true });
    return () => {
      window.removeEventListener("scroll", onScroll);
      window.removeEventListener("wheel", cancelPending);
      window.removeEventListener("touchstart", cancelPending);
    };
  }, [rememberPosition]);

  useLayoutEffect(() => {
    const prev = prevRef.current;
    prevRef.current = { key: location.key, pathname: location.pathname };
    if (!prev || prev.key === location.key) return;

    if (isDesktopViewport()) {
      pendingRestoreRef.current = null;
      restoredKeyRef.current = null;
      return;
    }

    if (navigationType === "POP") {
      if (savedPositionsRef.current.has(location.key)) {
        const saved = savedPositionsRef.current.get(location.key)!;
        pendingRestoreRef.current = { key: location.key, top: saved };
        restoredKeyRef.current = location.key;
        tryApplyPendingRestore();
      } else {
        pendingRestoreRef.current = null;
        restoredKeyRef.current = null;
        scrollWindowTo(0);
      }
      return;
    }

    if (navigationType === "REPLACE" && prev.pathname === location.pathname) {
      if (restoredKeyRef.current === prev.key) {
        restoredKeyRef.current = location.key;
      }
      if (pendingRestoreRef.current && pendingRestoreRef.current.key === prev.key) {
        const migratedTop = pendingRestoreRef.current.top;
        pendingRestoreRef.current = { key: location.key, top: migratedTop };
        rememberPosition(location.key, migratedTop);
        tryApplyPendingRestore();
      } else {
        pendingRestoreRef.current = null;
        if (readyRef.current && (savedPositionsRef.current.has(prev.key) || window.scrollY > 0)) {
          rememberPosition(location.key, window.scrollY);
        }
      }
      return;
    }

    pendingRestoreRef.current = null;
    restoredKeyRef.current = null;
    if (prev.pathname !== location.pathname) {
      scrollWindowTo(0);
    }
  }, [location.key, location.pathname, navigationType, rememberPosition, tryApplyPendingRestore]);

  useEffect(() => {
    if (!ready || !pendingRestoreRef.current) return;
    tryApplyPendingRestore();
    if (!pendingRestoreRef.current) return;

    const timer = window.setTimeout(() => {
      pendingRestoreRef.current = null;
    }, RESTORE_SETTLE_TIMEOUT_MS);

    if (typeof ResizeObserver === "undefined") {
      return () => window.clearTimeout(timer);
    }
    const observer = new ResizeObserver(() => {
      tryApplyPendingRestore();
      if (!pendingRestoreRef.current) {
        window.clearTimeout(timer);
        observer.disconnect();
      }
    });
    observer.observe(document.body);
    return () => {
      window.clearTimeout(timer);
      observer.disconnect();
    };
  }, [ready, location.key, tryApplyPendingRestore]);

  return useCallback(
    () => !isDesktopViewport() && restoredKeyRef.current === locationKeyRef.current,
    [],
  );
}
