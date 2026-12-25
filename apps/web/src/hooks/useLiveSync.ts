import { t } from "../i18n/translate";
import {
  mergeSessionsUpdatedEvents,
  type ScanStatusEvent,
  type SessionsUpdatedEvent,
} from "@codesesh/contract";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import {
  reconcileLiveSnapshotRevision,
  resetLiveSnapshotRevision,
  subscribeSessionUpdates,
} from "../lib/api";
import type { LiveSessionApplyResult } from "./useSessionStore";

interface LiveSyncDeps {
  applyLiveEvent: (event: SessionsUpdatedEvent) => Promise<LiveSessionApplyResult | null>;
  resyncLiveState: () => Promise<void>;
  setScanStatus: (event: ScanStatusEvent) => void;
  enabled?: boolean;
}

const LIVE_UPDATE_WINDOW_MS = 500;
const LIVE_RECOVERY_RETRY_MS = 5_000;
const MAX_HIDDEN_PENDING_EVENTS = 20;
const MAX_HIDDEN_PENDING_SESSIONS = 100;

export function useLiveSync({
  applyLiveEvent,
  resyncLiveState,
  setScanStatus,
  enabled = true,
}: LiveSyncDeps) {
  const [newSessionCount, setNewSessionCount] = useState<number | null>(null);
  const [connectionState, setConnectionState] = useState<
    "connected" | "disconnected" | "recovering"
  >("connected");
  const pendingEventRef = useRef<SessionsUpdatedEvent | null>(null);
  const pendingTimerRef = useRef<number | null>(null);
  const hiddenEventCountRef = useRef(0);
  const needsResyncOnVisibleRef = useRef(false);
  const inFlightUpdateRef = useRef<Promise<void> | null>(null);
  const startRecoveryRef = useRef(() => {});

  const syncLiveUpdate = useEffectEvent(async (event: SessionsUpdatedEvent) => {
    try {
      const result = await applyLiveEvent(event);
      if (result && result.visibleNewSessions > 0) {
        setNewSessionCount(result.visibleNewSessions);
      }
    } catch (error) {
      console.error("Failed to sync live session update:", error);
      startRecoveryRef.current();
    }
  });

  // Events that arrive while an update runs stay merged in pendingEventRef.
  const scheduleFlush = useEffectEvent(function schedule() {
    // A hidden tab only merges events; each applied event refreshes server-side aggregates.
    if (!pendingEventRef.current || document.visibilityState === "hidden") return;
    pendingTimerRef.current ??= window.setTimeout(() => {
      pendingTimerRef.current = null;
      const event = pendingEventRef.current;
      if (!event || inFlightUpdateRef.current) return;
      pendingEventRef.current = null;
      inFlightUpdateRef.current = syncLiveUpdate(event).finally(() => {
        inFlightUpdateRef.current = null;
        schedule();
      });
    }, LIVE_UPDATE_WINDOW_MS);
  });

  const clearPendingLiveUpdate = useEffectEvent(() => {
    pendingEventRef.current = null;
    hiddenEventCountRef.current = 0;
    needsResyncOnVisibleRef.current = false;
    if (pendingTimerRef.current === null) return;
    window.clearTimeout(pendingTimerRef.current);
    pendingTimerRef.current = null;
  });

  const resync = useEffectEvent(async () => {
    if (inFlightUpdateRef.current) {
      await inFlightUpdateRef.current;
    }
    await resyncLiveState();
  });

  useEffect(() => {
    if (!enabled) return;
    let cancelRecovery = () => {};
    let cancelRevisionWatch = () => {};
    const clearRevisionFloor = () => {
      cancelRevisionWatch();
      cancelRevisionWatch = () => {};
      resetLiveSnapshotRevision?.();
    };
    const startRecovery = () => {
      cancelRecovery();
      clearPendingLiveUpdate();
      setConnectionState("recovering");
      let cancelled = false;
      let retryTimer: ReturnType<typeof setTimeout> | undefined;
      cancelRecovery = () => {
        cancelled = true;
        clearTimeout(retryTimer);
      };
      const recover = async () => {
        try {
          await resync();
          if (!cancelled) setConnectionState("connected");
        } catch (error) {
          if (cancelled) return;
          console.error("Failed to resync live session state:", error);
          retryTimer = setTimeout(() => void recover(), LIVE_RECOVERY_RETRY_MS);
        }
      };
      void recover();
    };
    startRecoveryRef.current = startRecovery;
    const onVisibilityChange = () => {
      if (document.visibilityState === "hidden") return;
      hiddenEventCountRef.current = 0;
      if (needsResyncOnVisibleRef.current) {
        needsResyncOnVisibleRef.current = false;
        startRecoveryRef.current();
        return;
      }
      scheduleFlush();
    };
    document.addEventListener("visibilitychange", onVisibilityChange);
    const unsubscribe = subscribeSessionUpdates(
      (event) => {
        if (document.visibilityState === "hidden") {
          if (needsResyncOnVisibleRef.current) return;
          hiddenEventCountRef.current += 1;
          const pendingChanged =
            (pendingEventRef.current?.changedSessionHeads.length ?? 0) +
            event.changedSessionHeads.length;
          const pendingRemoved =
            (pendingEventRef.current?.removedSessionRefs.length ?? 0) +
            event.removedSessionRefs.length;
          // Bound hidden-tab delta accumulation to avoid O(B^2) Map cloning across long idle periods.
          if (
            hiddenEventCountRef.current > MAX_HIDDEN_PENDING_EVENTS ||
            pendingChanged > MAX_HIDDEN_PENDING_SESSIONS ||
            pendingRemoved > MAX_HIDDEN_PENDING_SESSIONS
          ) {
            pendingEventRef.current = null;
            needsResyncOnVisibleRef.current = true;
            return;
          }
        }
        pendingEventRef.current = pendingEventRef.current
          ? mergeSessionsUpdatedEvents(pendingEventRef.current, event)
          : event;
        scheduleFlush();
      },
      setScanStatus,
      () => {
        clearRevisionFloor();
        startRecoveryRef.current = startRecovery;
        startRecovery();
      },
      () => {
        startRecoveryRef.current = () => {};
        cancelRecovery();
        clearRevisionFloor();
        setConnectionState("disconnected");
      },
      (serverRevision) => {
        startRecoveryRef.current = startRecovery;
        setConnectionState((current) => (current === "disconnected" ? "connected" : current));
        if (serverRevision === undefined) return;
        cancelRevisionWatch();
        cancelRevisionWatch =
          reconcileLiveSnapshotRevision?.(
            serverRevision,
            () => {
              startRecoveryRef.current();
            },
            true,
          ) ?? (() => {});
      },
    );
    return () => {
      startRecoveryRef.current = () => {};
      cancelRecovery();
      cancelRevisionWatch();
      document.removeEventListener("visibilitychange", onVisibilityChange);
      unsubscribe();
    };
  }, [enabled, setScanStatus]);

  useEffect(() => () => clearPendingLiveUpdate(), []);

  useEffect(() => {
    if (!newSessionCount) return;
    const timer = window.setTimeout(() => setNewSessionCount(null), 3500);
    return () => window.clearTimeout(timer);
  }, [newSessionCount]);

  return {
    liveNotice:
      connectionState === "disconnected"
        ? t("Live updates disconnected; reconnecting…")
        : connectionState === "recovering"
          ? t("Live data may be out of date; synchronizing…")
          : newSessionCount == null
            ? null
            : t("{0} new sessions found; the list refreshed automatically", [newSessionCount]),
  };
}
