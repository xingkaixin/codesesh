import { createEffect, createMemo, createSignal, onCleanup, type Accessor } from "solid-js";
import type { SourceNode } from "@codesesh/contract";
import { fetchConfig, fetchNodes } from "../lib/api";
import { useQuery } from "../lib/solid-query";

function useHubEnabled(): Accessor<boolean> {
  const configQuery = useQuery(() => ({
    queryKey: ["config"],
    queryFn: () => fetchConfig(),
    enabled: false,
  }));
  return createMemo(() => configQuery.data?.hubEnabled === true);
}

function usePageVisible(): Accessor<boolean> {
  const [visible, setVisible] = createSignal(
    typeof document === "undefined" || document.visibilityState !== "hidden",
  );
  if (typeof document !== "undefined") {
    const onVisibilityChange = () => {
      setVisible(document.visibilityState !== "hidden");
    };
    document.addEventListener("visibilitychange", onVisibilityChange);
    onCleanup(() => document.removeEventListener("visibilitychange", onVisibilityChange));
  }
  return visible;
}

export function useNodes(enabled: Accessor<boolean> = () => true) {
  const hubEnabled = useHubEnabled();
  const visible = usePageVisible();
  const active = createMemo(() => enabled() && hubEnabled() && visible());
  return useQuery(() => ({
    queryKey: ["source-nodes"],
    queryFn: ({ signal }) => fetchNodes({ signal }),
    enabled: active(),
    staleTime: 4000,
    refetchInterval: active() ? 5000 : false,
    refetchIntervalInBackground: false,
    retry: false,
  }));
}

export function useNodeClock(enabled: Accessor<boolean> = () => true): Accessor<number> {
  const hubEnabled = useHubEnabled();
  const visible = usePageVisible();
  const active = createMemo(() => enabled() && hubEnabled() && visible());
  const [now, setNow] = createSignal(Date.now());

  createEffect(
    () => active(),
    (isActive) => {
      if (!isActive) return;
      setNow(Date.now());
      const timer = window.setInterval(() => setNow(Date.now()), 5000);
      return () => window.clearInterval(timer);
    },
  );

  return now;
}

export function isNodeOnline(node: SourceNode, now: number): boolean {
  return !node.revoked && node.lastSeen != null && now - node.lastSeen <= 60000;
}
