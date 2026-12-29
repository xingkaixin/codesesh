import { createEffect, createMemo, createSignal, type Accessor } from "solid-js";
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

export function useNodes(enabled: Accessor<boolean> = () => true) {
  const hubEnabled = useHubEnabled();
  return useQuery(() => ({
    queryKey: ["source-nodes"],
    queryFn: ({ signal }) => fetchNodes({ signal }),
    enabled: enabled() && hubEnabled(),
    staleTime: 4000,
    refetchInterval: 5000,
    retry: false,
  }));
}

export function useNodeClock(enabled: Accessor<boolean> = () => true): Accessor<number> {
  const hubEnabled = useHubEnabled();
  const active = createMemo(() => enabled() && hubEnabled());
  const [now, setNow] = createSignal(Date.now());

  createEffect(
    () => active(),
    (isActive) => {
      if (!isActive) return;
      const timer = window.setInterval(() => setNow(Date.now()), 5000);
      return () => window.clearInterval(timer);
    },
  );

  return now;
}

export function isNodeOnline(node: SourceNode, now: number): boolean {
  return !node.revoked && node.lastSeen != null && now - node.lastSeen <= 60000;
}
