import {
  AGENT_CATALOG,
  type HostInfo,
  type RescanStatus,
  type SourceNode,
} from "@codesesh/contract";
import { t } from "../../i18n/translate";
import { isNodeOnline } from "../../hooks/useNodes";

export function nodeStatus(node: SourceNode, now: number) {
  if (node.revoked) return t("Access revoked");
  if (node.lastSeen != null && !isNodeOnline(node, now))
    return t("Offline. Saved history remains available.");
  if (node.error?.includes("WORKER_TOO_NEW"))
    return t("Upgrade Hub first. Collection and uploads are paused.");
  if (node.error?.includes("WORKER_TOO_OLD"))
    return t("Upgrade this Worker. Collection and uploads are paused.");
  if (node.error && !node.error.includes("SOURCE_OR_STORAGE_ERROR"))
    return t("Worker reported an error. Check its logs.");
  if (!node.lastSeen) return t("Waiting for first connection");
  if (!node.collectionComplete) return t("Collecting history");
  return node.queue?.batches ? t("Connected, uploading") : t("Connected, up to date");
}

const ACTIVE_TASK: Record<RescanStatus, boolean> = {
  waiting: true,
  dispatched: true,
  running: true,
  paused: true,
  uploading: true,
  completed: false,
  partial: false,
  failed: false,
  cancelled: false,
  superseded: false,
};

export function isActiveTask(status: RescanStatus) {
  return ACTIVE_TASK[status];
}

export function taskLabel(status: RescanStatus) {
  const labels: Record<RescanStatus, string> = {
    waiting: t("Waiting for node"),
    dispatched: t("Dispatched to Worker"),
    cancelled: t("Cancelled"),
    running: t("Scanning"),
    uploading: t("Waiting for upload confirmation"),
    paused: t("Paused"),
    failed: t("Failed"),
    completed: t("Completed"),
    partial: t("Source content is missing"),
    superseded: t("Replaced by recovery"),
  };
  return labels[status];
}

export function taskReason(reason: string) {
  const reasons: Record<string, string> = {
    manual: t("Requested manually"),
    "hub-recovery": t("Triggered by Hub recovery"),
    "worker-replacement": t("Triggered by Worker replacement"),
  };
  return reasons[reason];
}

export function nodeRecoveryHint(node: SourceNode) {
  const error = node.error ?? "";
  if (node.revoked)
    return t("Replace this Worker to restore access while keeping its source identity.");
  if (error.includes("WORKER_TOO_NEW"))
    return t("Upgrade Hub first. Collection and uploads are paused.");
  if (error.includes("WORKER_TOO_OLD"))
    return t("Upgrade this Worker. Collection and uploads are paused.");
  if (error.includes("VERSION") || error.includes("PROTOCOL") || error.includes("PAYLOAD"))
    return t("Install compatible Hub and Worker versions, upgrading Hub first.");
  if (error.includes("INSTANCE"))
    return t("Stop the other Worker using this identity, then wait for its lease to expire.");
  if (error.includes("STREAM") || error.includes("credential") || error.includes("revoked"))
    return t("Check this Worker's Hub binding and credentials. Pair again if access was revoked.");
  if (error.includes("SOURCE_OR_STORAGE_ERROR"))
    return t(
      "Check the affected Agent's source permissions and available disk space on the Worker.",
    );
  if (error)
    return t("Run codesesh worker status on this machine and inspect the reported log paths.");
  return null;
}

export function collectionStatus(node: SourceNode, now: number) {
  const health = node.health;
  if (!health) return t("Collection details unavailable. Upgrade the Worker to report them.");
  if (!isNodeOnline(node, now) || now - health.reportedAt > 60000)
    return t("Last reported state; Worker status may have changed.");
  if (health.collection.activeAgent)
    return t("Scanning {0}", [agentDisplayName(health.collection.activeAgent)]);
  if (Object.keys(health.collection.errors).length)
    return t("Some Agents failed; other Agents continue collecting.");
  if (node.error || node.revoked) return t("Collection paused or needs attention.");
  return node.collectionComplete ? t("Waiting for the next scan") : t("Collecting history");
}

export function agentDisplayName(name: string) {
  return AGENT_CATALOG.find((entry) => entry.name === name)?.displayName ?? name;
}

/** Sources the Worker found before but cannot find now, minus those the user chose to ignore. */
export function missingSources(node: SourceNode) {
  return Object.entries(node.health?.collection.sources ?? {})
    .filter(
      ([agent, status]) => status.presence === "missing" && !node.ignoredSources.includes(agent),
    )
    .map(([agent]) => agent);
}

export function nodeNeedsAttention(node: SourceNode) {
  return !node.revoked && (Boolean(node.error) || missingSources(node).length > 0);
}

export function nodeSessionCount(node: SourceNode) {
  return Object.values(node.agents).reduce((total, entry) => total + entry.sessions, 0);
}

export function canRemoveNode(node: SourceNode) {
  return (
    node.revoked &&
    node.id !== "local" &&
    node.incompleteSessions === 0 &&
    nodeSessionCount(node) === 0
  );
}

export type HubNodesHealth = "healthy" | "degraded" | "offline" | "error" | "loading";

export interface HubNodesSummary {
  health: HubNodesHealth;
  activeCount: number;
  onlineCount: number;
  attentionCount: number;
}

export function summarizeHubNodes(
  nodes: readonly SourceNode[] | undefined,
  now: number,
  isError: boolean,
): HubNodesSummary {
  if (isError) {
    return { health: "error", activeCount: 0, onlineCount: 0, attentionCount: 0 };
  }
  if (!nodes) {
    return { health: "loading", activeCount: 0, onlineCount: 0, attentionCount: 0 };
  }
  const active = nodes.filter((node) => !node.revoked);
  const onlineCount = active.filter((node) => isNodeOnline(node, now)).length;
  const attentionCount = active.filter(nodeNeedsAttention).length;

  let health: HubNodesHealth;
  if (active.length > 0 && onlineCount === 0) {
    health = "offline";
  } else if (attentionCount > 0 || onlineCount < active.length) {
    health = "degraded";
  } else {
    health = "healthy";
  }

  return {
    health,
    activeCount: active.length,
    onlineCount,
    attentionCount,
  };
}

const PLATFORM_NAMES: Record<string, string> = {
  macos: "macOS",
  linux: "Linux",
  windows: "Windows",
};

export function hostSummary(host: HostInfo, nodeName: string) {
  return [
    PLATFORM_NAMES[host.os] ?? host.os,
    host.arch,
    host.hostname !== nodeName && host.hostname,
  ]
    .filter(Boolean)
    .join(" · ");
}
