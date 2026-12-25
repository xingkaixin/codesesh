import type { ScanStatusEvent, SessionsUpdatedEvent } from "@codesesh/contract";
import type { RemoteAccess } from "./remote-access";

const INITIAL_RETRY_MS = 1_000;
const MAX_RETRY_MS = 30_000;
const DISCONNECT_NOTICE_DELAY_MS = 5_000;
const RECONNECT_CONNECTED_FALLBACK_MS = 2_000;

function jitter(delayMs: number): number {
  const spread = delayMs * 0.2;
  return delayMs + (Math.random() * 2 - 1) * spread;
}

export function createSessionUpdateSubscriber(
  access: RemoteAccess,
  onStreamInterrupted?: () => void,
) {
  return function subscribeSessionUpdates(
    onUpdate: (event: SessionsUpdatedEvent) => void,
    onScanStatus?: (event: ScanStatusEvent) => void,
    onReconnect?: () => void,
    onDisconnect?: () => void,
    onConnected?: (revision?: number) => void,
  ): () => void {
    let disposed = false;
    let retryTimer: ReturnType<typeof setTimeout> | undefined;
    let disconnectTimer: ReturnType<typeof setTimeout> | undefined;
    let reconnectFallbackTimer: ReturnType<typeof setTimeout> | undefined;
    let retryDelayMs = INITIAL_RETRY_MS;
    let hasConnectedOnce = false;
    let disconnectNotified = false;
    let lastConnectedRevision: number | undefined;
    let sawUpdateSinceConnected = false;
    let awaitingReconnectRevision = false;
    let currentSource: EventSource | undefined;

    const clearDisconnectTimer = () => {
      if (disconnectTimer === undefined) return;
      clearTimeout(disconnectTimer);
      disconnectTimer = undefined;
    };

    const clearReconnectFallbackTimer = () => {
      if (reconnectFallbackTimer === undefined) return;
      clearTimeout(reconnectFallbackTimer);
      reconnectFallbackTimer = undefined;
    };

    const notifyDisconnect = () => {
      if (disconnectNotified) return;
      disconnectNotified = true;
      onDisconnect?.();
    };

    const connect = () => {
      const source = new EventSource(access.eventUrl("/api/events"));
      currentSource = source;

      source.addEventListener("connected", (event) => {
        let revision: number | undefined;
        try {
          const payload = JSON.parse(event.data) as { revision?: unknown };
          revision = typeof payload.revision === "number" ? payload.revision : undefined;
        } catch {
          revision = undefined;
        }

        clearReconnectFallbackTimer();
        if (awaitingReconnectRevision) {
          awaitingReconnectRevision = false;
          // Skip full live resync on zero-change reconnect when server snapshot revision matches.
          const unchanged =
            revision !== undefined &&
            revision === lastConnectedRevision &&
            !sawUpdateSinceConnected;
          lastConnectedRevision = revision;
          sawUpdateSinceConnected = false;
          if (!unchanged) {
            onReconnect?.();
          }
          onConnected?.(revision);
          return;
        }

        lastConnectedRevision = revision;
        sawUpdateSinceConnected = false;
        onConnected?.(revision);
      });

      source.addEventListener("sessions-updated", (event) => {
        sawUpdateSinceConnected = true;
        try {
          onUpdate(JSON.parse(event.data) as SessionsUpdatedEvent);
        } catch (error) {
          console.error("Failed to parse session update event:", error);
        }
      });

      source.addEventListener("scan-status", (event) => {
        if (!onScanStatus) return;
        try {
          onScanStatus(JSON.parse(event.data) as ScanStatusEvent);
        } catch (error) {
          console.error("Failed to parse scan status event:", error);
        }
      });

      source.onopen = () => {
        clearDisconnectTimer();
        clearReconnectFallbackTimer();
        retryDelayMs = INITIAL_RETRY_MS;
        const recoveredFromDisconnect = disconnectNotified;
        disconnectNotified = false;
        const isReconnect = hasConnectedOnce || recoveredFromDisconnect;
        hasConnectedOnce = true;

        if (!isReconnect) return;

        // When we already observed a revision from `connected`, wait briefly for the new
        // stream's `connected` frame so zero-change reconnects avoid a full API resync storm.
        if (
          onConnected !== undefined &&
          lastConnectedRevision !== undefined &&
          !sawUpdateSinceConnected
        ) {
          awaitingReconnectRevision = true;
          reconnectFallbackTimer = setTimeout(() => {
            reconnectFallbackTimer = undefined;
            if (disposed || currentSource !== source || !awaitingReconnectRevision) return;
            awaitingReconnectRevision = false;
            onReconnect?.();
          }, RECONNECT_CONNECTED_FALLBACK_MS);
          return;
        }

        onReconnect?.();
      };

      source.onerror = () => {
        clearReconnectFallbackTimer();
        awaitingReconnectRevision = false;
        // Drop any prior server revision floor once an established stream breaks so a
        // fast server restart cannot trigger stale-revision loops before `connected`.
        if (hasConnectedOnce) onStreamInterrupted?.();
        if (source.readyState !== EventSource.CLOSED) {
          disconnectTimer ??= setTimeout(() => {
            disconnectTimer = undefined;
            if (!disposed && currentSource === source) notifyDisconnect();
          }, DISCONNECT_NOTICE_DELAY_MS);
          return;
        }
        clearDisconnectTimer();
        source.close();
        if (disposed) return;
        notifyDisconnect();
        const delay = jitter(retryDelayMs);
        retryDelayMs = Math.min(retryDelayMs * 2, MAX_RETRY_MS);
        retryTimer = setTimeout(connect, delay);
      };
    };

    connect();

    return () => {
      disposed = true;
      if (retryTimer !== undefined) clearTimeout(retryTimer);
      clearDisconnectTimer();
      clearReconnectFallbackTimer();
      currentSource?.close();
    };
  };
}
