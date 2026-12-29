import { createEffect, createMemo, createSignal, onSettled } from "solid-js";
import { t } from "../i18n/translate";
import {
  mergeSessionsUpdatedEvents,
  type ScanStatusEvent,
  type SessionsUpdatedEvent,
} from "@codesesh/contract";
import {
  reconcileLiveSnapshotRevision,
  resetLiveSnapshotRevision,
  subscribeSessionUpdates,
} from "../lib/api";
import type { LiveSessionApplyResult } from "./useSessionStore";

export interface LiveSyncDeps {
  readonly applyLiveEvent: (event: SessionsUpdatedEvent) => Promise<LiveSessionApplyResult | null>;
  readonly resyncLiveState: () => Promise<void>;
  readonly setScanStatus: (event: ScanStatusEvent) => void;
  readonly enabled?: boolean;
}

const LIVE_UPDATE_WINDOW_MS = 500;
const LIVE_RECOVERY_RETRY_MS = 5_000;
const MAX_HIDDEN_PENDING_EVENTS = 20;
const MAX_HIDDEN_PENDING_SESSIONS = 100;

export function useLiveSync(deps: LiveSyncDeps): { readonly liveNotice: string | null } {
  const [newSessionCount, setNewSessionCount] = createSignal<number | null>(null);
  const [connectionState, setConnectionState] = createSignal<
    "connected" | "disconnected" | "recovering"
  >("connected");

  let pendingEvent: SessionsUpdatedEvent | null = null;
  let pendingTimer: number | null = null;
  let hiddenEventCount = 0;
  let needsResyncOnVisible = false;
  let inFlightUpdate: Promise<void> | null = null;
  let startRecoveryRef = () => {};

  const syncLiveUpdate = async (event: SessionsUpdatedEvent) => {
    try {
      const result = await deps.applyLiveEvent(event);
      if (result && result.visibleNewSessions > 0) {
        setNewSessionCount(result.visibleNewSessions);
      }
    } catch (error) {
      console.error("Failed to sync live session update:", error);
      startRecoveryRef();
    }
  };

  // Events that arrive while an update runs stay merged in pendingEvent.
  const scheduleFlush = () => {
    // A hidden tab only merges events; each applied event refreshes server-side aggregates.
    if (!pendingEvent || document.visibilityState === "hidden") return;
    pendingTimer ??= window.setTimeout(() => {
      pendingTimer = null;
      const event = pendingEvent;
      if (!event || inFlightUpdate) return;
      pendingEvent = null;
      inFlightUpdate = syncLiveUpdate(event).finally(() => {
        inFlightUpdate = null;
        scheduleFlush();
      });
    }, LIVE_UPDATE_WINDOW_MS);
  };

  const clearPendingLiveUpdate = () => {
    pendingEvent = null;
    hiddenEventCount = 0;
    needsResyncOnVisible = false;
    if (pendingTimer === null) return;
    window.clearTimeout(pendingTimer);
    pendingTimer = null;
  };

  const resync = async () => {
    if (inFlightUpdate) {
      await inFlightUpdate;
    }
    await deps.resyncLiveState();
  };

  const isEnabled = createMemo(() => deps.enabled ?? true);

  createEffect(
    () => ({ enabled: isEnabled(), setScanStatus: deps.setScanStatus }),
    ({ enabled, setScanStatus }) => {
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

      startRecoveryRef = startRecovery;

      const onVisibilityChange = () => {
        if (document.visibilityState === "hidden") return;
        hiddenEventCount = 0;
        if (needsResyncOnVisible) {
          needsResyncOnVisible = false;
          startRecoveryRef();
          return;
        }
        scheduleFlush();
      };

      document.addEventListener("visibilitychange", onVisibilityChange);

      const unsubscribe = subscribeSessionUpdates(
        (event) => {
          if (document.visibilityState === "hidden") {
            if (needsResyncOnVisible) return;
            hiddenEventCount += 1;
            const pendingChanged =
              (pendingEvent?.changedSessionHeads.length ?? 0) + event.changedSessionHeads.length;
            const pendingRemoved =
              (pendingEvent?.removedSessionRefs.length ?? 0) + event.removedSessionRefs.length;
            // Bound hidden-tab delta accumulation to avoid O(B^2) Map cloning across long idle periods.
            if (
              hiddenEventCount > MAX_HIDDEN_PENDING_EVENTS ||
              pendingChanged > MAX_HIDDEN_PENDING_SESSIONS ||
              pendingRemoved > MAX_HIDDEN_PENDING_SESSIONS
            ) {
              pendingEvent = null;
              needsResyncOnVisible = true;
              return;
            }
          }
          pendingEvent = pendingEvent ? mergeSessionsUpdatedEvents(pendingEvent, event) : event;
          scheduleFlush();
        },
        setScanStatus,
        () => {
          clearRevisionFloor();
          startRecoveryRef = startRecovery;
          startRecovery();
        },
        () => {
          startRecoveryRef = () => {};
          cancelRecovery();
          clearRevisionFloor();
          setConnectionState("disconnected");
        },
        (serverRevision) => {
          startRecoveryRef = startRecovery;
          setConnectionState((current) => (current === "disconnected" ? "connected" : current));
          if (serverRevision === undefined) return;
          cancelRevisionWatch();
          cancelRevisionWatch =
            reconcileLiveSnapshotRevision?.(
              serverRevision,
              () => {
                startRecoveryRef();
              },
              true,
            ) ?? (() => {});
        },
      );

      return () => {
        startRecoveryRef = () => {};
        cancelRecovery();
        cancelRevisionWatch();
        document.removeEventListener("visibilitychange", onVisibilityChange);
        unsubscribe();
      };
    },
  );

  onSettled(() => () => clearPendingLiveUpdate());

  createEffect(newSessionCount, (count) => {
    if (!count) return;
    const timer = window.setTimeout(() => setNewSessionCount(null), 3500);
    return () => window.clearTimeout(timer);
  });

  const liveNotice = createMemo(() => {
    const state = connectionState();
    if (state === "disconnected") return t("Live updates disconnected; reconnecting…");
    if (state === "recovering") return t("Live data may be out of date; synchronizing…");
    const count = newSessionCount();
    return count == null
      ? null
      : t("{0} new sessions found; the list refreshed automatically", [count]);
  });

  return {
    get liveNotice() {
      return liveNotice();
    },
  };
}
