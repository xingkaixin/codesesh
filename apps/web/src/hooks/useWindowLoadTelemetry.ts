import { createEffect, createMemo } from "solid-js";
import type { AppConfig } from "@codesesh/contract";
import { logClientEvent } from "../lib/api";

export interface WindowLoadTelemetry {
  readonly window: AppConfig["window"] | null;
  readonly pending: boolean;
  readonly error: string | null;
  readonly agentCount: number;
  readonly sessionCount: number;
}

export function useWindowLoadTelemetry(telemetry: WindowLoadTelemetry): void {
  let startedAt: number | null = null;
  const currentWindow = createMemo(() => telemetry.window);

  createEffect(currentWindow, (window) => {
    startedAt = window ? performance.now() : null;
    if (window) logClientEvent("app.load.start");
  });

  createEffect(
    () => ({
      window: currentWindow(),
      pending: telemetry.pending,
      error: telemetry.error,
      agentCount: telemetry.agentCount,
      sessionCount: telemetry.sessionCount,
    }),
    ({ pending, error, agentCount, sessionCount }) => {
      if (startedAt === null || pending) return;
      const duration_ms = Math.round(performance.now() - startedAt);
      startedAt = null;
      if (error) {
        console.error("Failed to load data:", error);
        logClientEvent("app.load.error", { duration_ms });
        return;
      }
      logClientEvent("app.load.done", {
        duration_ms,
        agents: agentCount,
        sessions: sessionCount,
      });
    },
  );
}
