import { For, Show, createMemo, createSignal, type Accessor } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { NodeTask, SourceNode } from "@codesesh/contract";
import { useInfiniteQuery, useQueryClient } from "../../lib/solid-query";
import { cancelRescan, fetchRescanHistory } from "../../lib/api";
import { isNodeOnline } from "../../hooks/useNodes";
import { t } from "../../i18n/translate";
import { Collapsible } from "../ui/collapsible";
import { StableSwapLabel } from "../ui/stable-button-label";
import { nodeButton } from "./NodeDialog";
import { isActiveTask, taskLabel, taskReason } from "./node-status";

export function NodeTasks(props: {
  node: SourceNode;
  now: number;
  tasks: NodeTask[];
  unavailable: boolean;
}): JSX.Element {
  const client = useQueryClient();
  const [showHistory, setShowHistory] = createSignal(false);
  const [cancelling, setCancelling] = createSignal<string | null>(null);
  const [error, setError] = createSignal<string | null>(null);

  const nodeId = createMemo(() => props.node.id);
  const history = useInfiniteQuery(() => {
    const id = nodeId();
    return {
      queryKey: ["rescan-history", id],
      queryFn: ({ pageParam }) => fetchRescanHistory(id, pageParam),
      initialPageParam: undefined as string | undefined,
      getNextPageParam: (page) => page.nextCursor ?? undefined,
      enabled: showHistory(),
    };
  });

  const nodeTasks = createMemo(() => props.tasks.filter((task) => task.nodeId === nodeId()));
  const active = createMemo(() =>
    nodeTasks()
      .filter((task) => isActiveTask(task.status))
      .sort(
        (a, b) =>
          Number(a.status === "waiting") - Number(b.status === "waiting") ||
          a.request.createdAt - b.request.createdAt,
      ),
  );
  const latest = createMemo(() => nodeTasks().find((task) => !isActiveTask(task.status)));
  const visible = createMemo(() => {
    const currentActive = active();
    if (currentActive.length || showHistory()) return currentActive;
    const currentLatest = latest();
    return currentLatest ? [currentLatest] : [];
  });
  const waitingCount = createMemo(
    () => active().filter((task) => task.status === "waiting").length,
  );
  const historyTasks = createMemo(() => history.data?.pages.flatMap((page) => page.tasks) ?? []);

  const cancel = async (task: NodeTask) => {
    const id = props.node.id;
    setCancelling(task.request.id);
    setError(null);
    try {
      await cancelRescan(id, task.request.id);
    } catch {
      setError(t("Unable to cancel. The task may have already ended; check its updated status."));
    } finally {
      await Promise.all([
        client.invalidateQueries({ queryKey: ["source-nodes"] }),
        client.invalidateQueries({ queryKey: ["rescan-history", id] }),
      ]);
      setCancelling(null);
    }
  };

  const renderRow = (task: Accessor<NodeTask>) => {
    const activeTask = createMemo(() => isActiveTask(task().status));
    const scanState = createMemo(() => {
      const currentTask = task();
      const scan = props.node.health?.collection.rescan;
      const showScan =
        currentTask.status === "running" &&
        scan != null &&
        scan.id === currentTask.request.id &&
        Boolean(currentTask.progress?.pendingAgents.includes(scan.agent)) &&
        !props.unavailable &&
        isNodeOnline(props.node, props.now) &&
        props.node.health != null &&
        props.now - props.node.health.reportedAt <= 60000;
      if (!showScan || !scan) return null;
      const ratio =
        scan.total > 0 ? Math.min(100, Math.max(0, (scan.completed / scan.total) * 100)) : 0;
      const label = t("{0}: {1} / {2} source items scanned", [
        scan.agent,
        scan.completed.toLocaleString(),
        scan.total.toLocaleString(),
      ]);
      return { scan, ratio, label };
    });
    const metaLine = createMemo(() => {
      const currentTask = task();
      return [
        taskReason(currentTask.request.reason),
        currentTask.progress?.pendingAgents.length
          ? t("Pending Agents: {0}", [currentTask.progress.pendingAgents.join(", ")])
          : null,
      ]
        .filter(Boolean)
        .join(" · ");
    });

    return (
      <li class="space-y-1.5 py-2.5">
        <div class="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
          <p class="min-w-0 text-sm font-medium text-[var(--console-text)]">
            {taskLabel(task().status)} ·{" "}
            <span class="font-normal text-[var(--console-text-secondary)]">
              {task().request.agents.length ? task().request.agents.join(", ") : t("All agents")}
            </span>
          </p>
          <Show
            when={activeTask()}
            fallback={
              <span class="console-mono shrink-0 text-[11px] text-[var(--console-muted)]">
                {new Date(task().request.createdAt).toLocaleString()}
              </span>
            }
          >
            <button
              type="button"
              class="rounded-sm px-2 py-0.5 text-xs font-medium text-[var(--console-muted)] motion-hover hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:opacity-50"
              disabled={props.unavailable || cancelling() !== null}
              onClick={() => {
                void cancel(task());
              }}
            >
              {t("Cancel task")}
            </button>
          </Show>
        </div>
        <Show when={scanState()}>
          {(state) => (
            <div class="flex items-center gap-2.5">
              <span class="console-mono shrink-0 text-[11px] text-[var(--console-muted)]">
                {state().scan.agent}
              </span>
              <div
                role="progressbar"
                aria-label={state().label}
                aria-valuemin={0}
                aria-valuemax={state().scan.total}
                aria-valuenow={state().scan.completed}
                class="h-1.5 min-w-0 flex-1 overflow-hidden rounded-full bg-[var(--console-surface-muted)]"
              >
                <div
                  class="h-full rounded-full bg-[var(--brand)] transition-[width] duration-200"
                  style={{ width: `${state().ratio}%` }}
                />
              </div>
              <span class="console-mono shrink-0 text-[11px] text-[var(--console-text-secondary)]">
                {state().scan.completed.toLocaleString()} / {state().scan.total.toLocaleString()}
              </span>
            </div>
          )}
        </Show>
        <div class="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-0.5 text-xs text-[var(--console-muted)]">
          <span>{metaLine()}</span>
          <Show when={activeTask()}>
            <span class="console-mono shrink-0 text-[11px]">
              {new Date(task().request.createdAt).toLocaleString()}
            </span>
          </Show>
        </div>
        <Show when={task().progress?.error}>
          {(taskError) => (
            <p class="break-words text-xs text-[var(--console-error)]">{taskError()}</p>
          )}
        </Show>
      </li>
    );
  };

  return (
    <section
      class="mt-4 border-t border-[var(--console-border)] pt-4"
      aria-label={t("Rescan tasks")}
    >
      <div class="flex flex-wrap items-baseline justify-between gap-2">
        <h4 class="text-sm font-semibold">{t("Rescan tasks")}</h4>
        <button
          type="button"
          class="rounded-sm px-1.5 py-0.5 text-xs font-medium text-[var(--brand-ink)] motion-hover hover:bg-[var(--brand-soft)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          aria-expanded={showHistory() ? "true" : "false"}
          onClick={() => setShowHistory((current) => !current)}
        >
          <StableSwapLabel
            active={showHistory()}
            activeLabel={t("Hide task history")}
            inactiveLabel={t("Task history")}
          />
        </button>
      </div>
      <Show when={waitingCount() > 0}>
        <p class="mt-2 text-xs text-[var(--console-muted)] tabular-nums">
          {t("Queued tasks: {0}", [waitingCount()])}
        </p>
      </Show>
      <Show when={visible().length > 0}>
        <ul class="mt-1 divide-y divide-[var(--console-border)]">
          <For each={visible()} keyed={(task) => task.request.id}>
            {(task) => renderRow(task)}
          </For>
        </ul>
      </Show>
      <Show when={error()}>
        {(message) => (
          <p role="alert" class="mt-2 text-sm text-[var(--console-error)]">
            {message()}
          </p>
        )}
      </Show>
      <Collapsible open={showHistory()}>
        {() => (
          <div class="mt-3">
            <Show when={history.isPending}>
              <p role="status" class="text-sm">
                {t("Loading...")}
              </p>
            </Show>
            <Show when={history.isError}>
              <p role="alert" class="text-sm">
                {t("Unable to load task history.")}{" "}
                <button
                  type="button"
                  class={nodeButton}
                  onClick={() => {
                    void history.refetch();
                  }}
                >
                  {t("Retry")}
                </button>
              </p>
            </Show>
            <ul class="divide-y divide-[var(--console-border)]">
              <For each={historyTasks()} keyed={(task) => task.request.id}>
                {(task) => renderRow(task)}
              </For>
            </ul>
            <Show when={history.data?.pages[0]?.tasks.length === 0}>
              <p class="text-sm text-[var(--console-muted)]">{t("No completed tasks yet.")}</p>
            </Show>
            <Show when={history.hasNextPage}>
              <button
                type="button"
                class={nodeButton}
                disabled={history.isFetchingNextPage}
                onClick={() => {
                  void history.fetchNextPage();
                }}
              >
                {t("Load older tasks")}
              </button>
            </Show>
          </div>
        )}
      </Collapsible>
    </section>
  );
}
