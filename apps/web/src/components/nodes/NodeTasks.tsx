import { useState } from "react";
import { useInfiniteQuery, useQueryClient } from "@tanstack/react-query";
import type { NodeTask, SourceNode } from "@codesesh/contract";
import { cancelRescan, fetchRescanHistory } from "../../lib/api";
import { isNodeOnline } from "../../hooks/useNodes";
import { t } from "../../i18n/translate";
import { Collapsible } from "../ui/collapsible";
import { StableSwapLabel } from "../ui/stable-button-label";
import { nodeButton } from "./NodeDialog";
import { isActiveTask, taskLabel, taskReason } from "./node-status";

export function NodeTasks({
  node,
  now,
  tasks,
  unavailable,
}: {
  node: SourceNode;
  now: number;
  tasks: NodeTask[];
  unavailable: boolean;
}) {
  const nodeId = node.id;
  const client = useQueryClient();
  const [showHistory, setShowHistory] = useState(false);
  const [cancelling, setCancelling] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const history = useInfiniteQuery({
    queryKey: ["rescan-history", nodeId],
    queryFn: ({ pageParam }) => fetchRescanHistory(nodeId, pageParam),
    initialPageParam: undefined as string | undefined,
    getNextPageParam: (page) => page.nextCursor ?? undefined,
    enabled: showHistory,
  });
  const nodeTasks = tasks.filter((task) => task.nodeId === nodeId);
  const active = nodeTasks
    .filter((task) => isActiveTask(task.status))
    .sort(
      (a, b) =>
        Number(a.status === "waiting") - Number(b.status === "waiting") ||
        a.request.createdAt - b.request.createdAt,
    );
  const latest = nodeTasks.find((task) => !isActiveTask(task.status));
  const visible = active.length || showHistory ? active : latest ? [latest] : [];
  const cancel = async (task: NodeTask) => {
    setCancelling(task.request.id);
    setError(null);
    try {
      await cancelRescan(nodeId, task.request.id);
    } catch {
      setError(t("Unable to cancel. The task may have already ended; check its updated status."));
    } finally {
      await Promise.all([
        client.invalidateQueries({ queryKey: ["source-nodes"] }),
        client.invalidateQueries({ queryKey: ["rescan-history", nodeId] }),
      ]);
      setCancelling(null);
    }
  };
  const row = (task: NodeTask) => {
    const reason = taskReason(task.request.reason);
    const scan = node.health?.collection.rescan;
    const showScan =
      task.status === "running" &&
      scan?.id === task.request.id &&
      task.progress?.pendingAgents.includes(scan.agent) &&
      !unavailable &&
      isNodeOnline(node, now) &&
      node.health != null &&
      now - node.health.reportedAt <= 60000;
    const scanRatio =
      showScan && scan && scan.total > 0
        ? Math.min(100, Math.max(0, (scan.completed / scan.total) * 100))
        : 0;
    const scanLabel =
      showScan && scan
        ? t("{0}: {1} / {2} source items scanned", [
            scan.agent,
            scan.completed.toLocaleString(),
            scan.total.toLocaleString(),
          ])
        : undefined;
    const activeTask = isActiveTask(task.status);
    return (
      <li key={task.request.id} className="space-y-1.5 py-2.5">
        <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
          <p className="min-w-0 text-sm font-medium text-[var(--console-text)]">
            {taskLabel(task.status)} ·{" "}
            <span className="font-normal text-[var(--console-text-secondary)]">
              {task.request.agents.length ? task.request.agents.join(", ") : t("All agents")}
            </span>
          </p>
          {activeTask ? (
            <button
              className="rounded-sm px-2 py-0.5 text-xs font-medium text-[var(--console-muted)] motion-hover hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:opacity-50"
              disabled={unavailable || cancelling !== null}
              onClick={() => {
                void cancel(task);
              }}
            >
              {t("Cancel task")}
            </button>
          ) : (
            <span className="console-mono shrink-0 text-[11px] text-[var(--console-muted)]">
              {new Date(task.request.createdAt).toLocaleString()}
            </span>
          )}
        </div>
        {showScan && scan && (
          <div className="flex items-center gap-2.5">
            <span className="console-mono shrink-0 text-[11px] text-[var(--console-muted)]">
              {scan.agent}
            </span>
            <div
              role="progressbar"
              aria-label={scanLabel}
              aria-valuemin={0}
              aria-valuemax={scan.total}
              aria-valuenow={scan.completed}
              className="h-1.5 min-w-0 flex-1 overflow-hidden rounded-full bg-[var(--console-surface-muted)]"
            >
              <div
                className="h-full rounded-full bg-[var(--brand)] transition-[width] duration-200"
                style={{ width: `${scanRatio}%` }}
              />
            </div>
            <span className="console-mono shrink-0 text-[11px] text-[var(--console-text-secondary)]">
              {scan.completed.toLocaleString()} / {scan.total.toLocaleString()}
            </span>
          </div>
        )}
        <div className="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-0.5 text-xs text-[var(--console-muted)]">
          <span>
            {[
              reason,
              task.progress?.pendingAgents.length
                ? t("Pending Agents: {0}", [task.progress.pendingAgents.join(", ")])
                : null,
            ]
              .filter(Boolean)
              .join(" · ")}
          </span>
          {activeTask ? (
            <span className="console-mono shrink-0 text-[11px]">
              {new Date(task.request.createdAt).toLocaleString()}
            </span>
          ) : null}
        </div>
        {task.progress?.error && (
          <p className="break-words text-xs text-[var(--console-error)]">{task.progress.error}</p>
        )}
      </li>
    );
  };
  return (
    <section
      className="mt-4 border-t border-[var(--console-border)] pt-4"
      aria-label={t("Rescan tasks")}
    >
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <h4 className="text-sm font-semibold">{t("Rescan tasks")}</h4>
        <button
          className="rounded-sm px-1.5 py-0.5 text-xs font-medium text-[var(--brand-ink)] motion-hover hover:bg-[var(--brand-soft)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          aria-expanded={showHistory}
          onClick={() => setShowHistory(!showHistory)}
        >
          <StableSwapLabel
            active={showHistory}
            activeLabel={t("Hide task history")}
            inactiveLabel={t("Task history")}
          />
        </button>
      </div>
      {active.some((task) => task.status === "waiting") && (
        <p className="mt-2 text-xs text-[var(--console-muted)] tabular-nums">
          {t("Queued tasks: {0}", [active.filter((task) => task.status === "waiting").length])}
        </p>
      )}
      {visible.length > 0 && (
        <ul className="mt-1 divide-y divide-[var(--console-border)]">{visible.map(row)}</ul>
      )}
      {error && (
        <p role="alert" className="mt-2 text-sm text-[var(--console-error)]">
          {error}
        </p>
      )}
      <Collapsible open={showHistory}>
        {() => (
          <div className="mt-3">
            {history.isPending && (
              <p role="status" className="text-sm">
                {t("Loading...")}
              </p>
            )}
            {history.isError && (
              <p role="alert" className="text-sm">
                {t("Unable to load task history.")}{" "}
                <button
                  className={nodeButton}
                  onClick={() => {
                    void history.refetch();
                  }}
                >
                  {t("Retry")}
                </button>
              </p>
            )}
            <ul className="divide-y divide-[var(--console-border)]">
              {history.data?.pages.flatMap((page) => page.tasks).map(row)}
            </ul>
            {history.data?.pages[0]?.tasks.length === 0 && (
              <p className="text-sm text-[var(--console-muted)]">{t("No completed tasks yet.")}</p>
            )}
            {history.hasNextPage && (
              <button
                className={nodeButton}
                disabled={history.isFetchingNextPage}
                onClick={() => {
                  void history.fetchNextPage();
                }}
              >
                {t("Load older tasks")}
              </button>
            )}
          </div>
        )}
      </Collapsible>
    </section>
  );
}
