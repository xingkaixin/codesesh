import { For, Show, createMemo, createSignal, type Accessor } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { SourceNode } from "@codesesh/contract";
import { isNodeOnline, useNodeClock, useNodes } from "../../hooks/useNodes";
import { t } from "../../i18n/translate";
import { createPairingToken, setSourceIgnored } from "../../lib/api";
import { formatRelativeTime } from "../../lib/format";
import { MoreHorizontal, Plug } from "../ui/icons";
import { EmptyState } from "../ui/empty-state";
import { Menu } from "../ui/popup-menu";
import { BusyButtonLabel } from "../ui/stable-button-label";
import { NodeMapIllustration } from "../ui/tactile-icons";
import { NodeDialog, nodeButton, nodePrimary } from "./NodeDialog";
import { NodeActions, type NodeAction } from "./NodeActions";
import { CollectionSources } from "../CollectionStatus";
import { NodeTasks } from "./NodeTasks";
import {
  agentDisplayName,
  canRemoveNode,
  collectionStatus,
  hostSummary,
  missingSources,
  nodeNeedsAttention,
  nodeRecoveryHint,
  nodeStatus,
} from "./node-status";

type Operation =
  | { status: "idle" }
  | { status: "pairing" }
  | { status: "ignoring" }
  | { status: "failed"; message: string }
  | { status: "done"; message: string };

const IDLE: Operation = { status: "idle" };

export function NodePanel(props: { onClose: () => void }): JSX.Element {
  const query = useNodes();
  const now = useNodeClock();
  const [selectedId, setSelectedId] = createSignal<string | null>(null);
  const [action, setAction] = createSignal<NodeAction | null>(null);
  const [operation, setOperation] = createSignal<Operation>(IDLE);

  const pairing = createMemo(() => operation().status === "pairing");
  const working = createMemo(() => {
    const status = operation().status;
    return status === "pairing" || status === "ignoring";
  });
  const failedMessage = createMemo(() => {
    const current = operation();
    return current.status === "failed" ? current.message : null;
  });
  const doneMessage = createMemo(() => {
    const current = operation();
    return current.status === "done" ? current.message : null;
  });

  const failed = (failure: unknown): Operation => ({
    status: "failed",
    message: failure instanceof Error ? failure.message : t("Unable to update node."),
  });

  const nodes = createMemo(() => query.data?.nodes ?? []);
  const active = createMemo(() => nodes().filter((node) => !node.revoked));
  const revoked = createMemo(() => nodes().filter((node) => node.revoked));
  const orderedNodes = createMemo(() => [...active(), ...revoked()]);
  const selected = createMemo(() => {
    const list = orderedNodes();
    const id = selectedId();
    return list.find((node) => node.id === id) ?? list[0];
  });
  // Keyed on the primitive ID so 5s poll refetches update in place while switching
  // nodes resets details disclosures, menu state, and NodeTasks history.
  const selectedNodeId = createMemo(() => selected()?.id ?? null);
  const recoveryHint = createMemo(() => {
    const current = selected();
    return current ? nodeRecoveryHint(current) : null;
  });

  const renderNodeItem = (node: Accessor<SourceNode>) => {
    const online = createMemo(() => isNodeOnline(node(), now()) && !query.isError);
    const attention = createMemo(() => nodeNeedsAttention(node()));
    const isSelected = createMemo(() => selected()?.id === node().id);
    const statusText = createMemo(() => {
      const current = node();
      if (query.isError) return t("Node status unavailable");
      if (current.revoked) return t("Access revoked");
      if (current.error) return t("Needs attention");
      if (online()) {
        return current.queue?.batches
          ? t("Uploading · {0} batches", [current.queue.batches])
          : t("Synced {0}", [formatRelativeTime(current.lastConfirmedAt ?? current.lastSeen)]);
      }
      return t("Offline · last seen {0}", [formatRelativeTime(current.lastSeen)]);
    });

    return (
      <li>
        <button
          type="button"
          aria-pressed={isSelected() ? "true" : "false"}
          onClick={() => {
            setSelectedId(node().id);
            setOperation((current) => (current.status === "done" ? IDLE : current));
          }}
          class={`motion-hover w-full rounded-md px-3 py-2 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)] ${isSelected() ? "bg-[var(--console-surface)] shadow-[var(--shadow-raised)]" : "hover:bg-[var(--console-surface)]/60"} ${node().revoked && !isSelected() ? "opacity-70 hover:opacity-100" : ""}`}
        >
          <span class="console-mono block truncate text-sm font-medium">{node().name}</span>
          <span class="mt-1 flex items-center gap-1.5 text-xs text-[var(--console-muted)] tabular-nums">
            <span
              aria-hidden="true"
              class={`size-1.5 shrink-0 rounded-full ${attention() ? "bg-[var(--console-warning)]" : online() ? "bg-[var(--console-success)]" : "bg-[var(--console-muted)]"}`}
            />
            {statusText()}
          </span>
          <Show when={!node().error && attention()}>
            <span class="mt-1 block text-xs text-[var(--console-warning)] tabular-nums">
              {t("{0} sources need attention", [missingSources(node()).length])}
            </span>
          </Show>
        </button>
      </li>
    );
  };

  const toggleIgnored = async (nodeId: string, agent: string, ignored: boolean) => {
    setOperation({ status: "ignoring" });
    try {
      await setSourceIgnored(nodeId, agent, ignored);
      await query.refetch();
      setOperation(IDLE);
    } catch (failure) {
      setOperation(failed(failure));
    }
  };

  const pair = async () => {
    setOperation({ status: "pairing" });
    try {
      const value = await createPairingToken();
      setAction({
        kind: "pair",
        token: value.token,
        expires: Date.now() + value.expiresInSeconds * 1000,
      });
      setOperation(IDLE);
    } catch (failure) {
      setOperation(failed(failure));
    }
  };

  return (
    <NodeDialog wide title={t("Source nodes")} onClose={() => props.onClose()} busy={pairing()}>
      <Show when={failedMessage() !== null || query.isError}>
        <p role="alert" class="mt-4 text-sm text-[var(--console-error)]">
          {failedMessage() ?? t("Unable to load nodes. Check the Hub connection.")}
          <button
            type="button"
            class={`${nodeButton} ml-2`}
            onClick={() => {
              setOperation(IDLE);
              void query.refetch();
            }}
          >
            {t("Retry")}
          </button>
        </p>
      </Show>
      <Show when={query.isPending}>
        <div
          role="status"
          class="mt-4 min-h-[320px] space-y-3 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-5"
        >
          <span class="sr-only">{t("Loading...")}</span>
          <div aria-hidden="true" class="skeleton-shimmer h-5 w-40 rounded-sm" />
          <div aria-hidden="true" class="skeleton-shimmer h-3.5 w-64 rounded-sm" />
          <div aria-hidden="true" class="skeleton-shimmer mt-4 h-24 w-full rounded-md" />
          <div aria-hidden="true" class="skeleton-shimmer h-20 w-full rounded-md" />
        </div>
      </Show>
      <Show when={query.isSuccess && nodes().length === 0}>
        <EmptyState
          illustration={<NodeMapIllustration />}
          title={t("No Workers paired. Create a token to connect your first machine.")}
          class="mt-4"
        />
      </Show>
      <Show when={selected()}>
        <div
          class={
            orderedNodes().length > 1
              ? "mt-4 grid gap-5 lg:grid-cols-[232px_minmax(0,1fr)]"
              : "mt-4"
          }
        >
          <Show when={orderedNodes().length > 1}>
            <div class="self-start rounded-lg bg-[var(--console-sidebar-bg)] p-1.5">
              <Show when={active().length > 0}>
                <ul aria-label={t("Source nodes")} class="space-y-1">
                  <For each={active()} keyed={(node) => node.id}>
                    {(node) => renderNodeItem(node)}
                  </For>
                </ul>
              </Show>
              <Show when={revoked().length > 0}>
                <div
                  class={
                    active().length > 0
                      ? "mt-2 border-t border-[var(--console-border)] pt-2"
                      : undefined
                  }
                >
                  <p class="px-3 pb-1 text-[11px] font-medium text-[var(--console-muted)]">
                    {t("Revoked")}
                  </p>
                  <ul aria-label={t("Revoked")} class="space-y-1">
                    <For each={revoked()} keyed={(node) => node.id}>
                      {(node) => renderNodeItem(node)}
                    </For>
                  </ul>
                </div>
              </Show>
            </div>
          </Show>
          <Show when={selectedNodeId()} keyed>
            <Show when={selected()}>
              {(current) => {
                let menuTriggerEl: HTMLButtonElement | null = null;
                const subtitle = createMemo(() => {
                  const node = current();
                  return [
                    node.health?.host && hostSummary(node.health.host, node.name),
                    node.id === "local" && t("Local source"),
                    `Worker v${node.version}`,
                  ]
                    .filter(Boolean)
                    .join(" · ");
                });
                const pendingUploadsText = createMemo(() => {
                  const queue = current().queue;
                  return queue
                    ? t("{0} pending batches · {1} MB", [
                        queue.batches,
                        (queue.bytes / 1048576).toFixed(1),
                      ])
                    : t("Queue status unavailable");
                });
                const collectionStale = createMemo(() => {
                  const node = current();
                  return (
                    query.isError ||
                    !isNodeOnline(node, now()) ||
                    node.health == null ||
                    now() - node.health.reportedAt > 60000 ||
                    Boolean(node.error)
                  );
                });
                const fallbackCollectionErrors = createMemo(() => {
                  const health = current().health;
                  if (!health || health.collection.sources) return [];
                  return Object.entries(health.collection.errors);
                });

                return (
                  <section class="min-w-0">
                    <div class="flex flex-wrap items-start justify-between gap-3">
                      <div class="min-w-0">
                        <h3 class="console-mono break-words text-lg font-semibold">
                          {current().name}
                        </h3>
                        <p class="console-mono mt-0.5 break-all text-xs text-[var(--console-muted)]">
                          {subtitle()}
                        </p>
                      </div>
                      <div class="flex shrink-0 items-center gap-1.5">
                        <Show when={!current().revoked}>
                          <button
                            type="button"
                            class={nodeButton}
                            disabled={query.isError}
                            onClick={() =>
                              setAction({ kind: "rescan", nodes: [current()], all: false })
                            }
                          >
                            {t("Rescan")}
                          </button>
                        </Show>
                        <Menu.Root modal={false}>
                          <Menu.Trigger
                            ref={(el) => {
                              menuTriggerEl = el;
                            }}
                            aria-label={t("Node options")}
                            class="inline-flex size-8 items-center justify-center rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] text-[var(--console-muted)] motion-hover hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                          >
                            <MoreHorizontal aria-hidden="true" class="size-4" />
                          </Menu.Trigger>
                          <Menu.Portal>
                            <Menu.Positioner
                              side="bottom"
                              align="end"
                              sideOffset={6}
                              class="z-[75]"
                            >
                              <Menu.Popup
                                finalFocus={() => menuTriggerEl}
                                class="motion-menu w-48 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-1 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
                              >
                                <Menu.Item
                                  onClick={() => setAction({ kind: "rename", node: current() })}
                                  class="flex w-full items-center rounded-md px-2.5 py-1.5 text-left text-xs text-[var(--console-text)] outline-none data-[highlighted]:bg-[var(--console-surface-muted)]"
                                >
                                  {t("Rename")}
                                </Menu.Item>
                                <Menu.Item
                                  disabled={query.isError}
                                  onClick={() => setAction({ kind: "replace", node: current() })}
                                  class="flex w-full items-center rounded-md px-2.5 py-1.5 text-left text-xs text-[var(--console-text)] outline-none data-[highlighted]:bg-[var(--console-surface-muted)] disabled:opacity-50"
                                >
                                  {t("Replace Worker")}
                                </Menu.Item>
                                <Show
                                  when={!current().revoked}
                                  fallback={
                                    <Show when={canRemoveNode(current())}>
                                      <div
                                        role="separator"
                                        class="my-1 h-px bg-[var(--console-border)]"
                                      />
                                      <Menu.Item
                                        disabled={query.isError}
                                        onClick={() =>
                                          setAction({ kind: "remove", node: current() })
                                        }
                                        class="flex w-full items-center rounded-md px-2.5 py-1.5 text-left text-xs text-[var(--console-error)] outline-none data-[highlighted]:bg-[var(--console-error-bg)] disabled:opacity-50"
                                      >
                                        {t("Remove node")}
                                      </Menu.Item>
                                    </Show>
                                  }
                                >
                                  <div
                                    role="separator"
                                    class="my-1 h-px bg-[var(--console-border)]"
                                  />
                                  <Menu.Item
                                    disabled={query.isError}
                                    onClick={() => setAction({ kind: "revoke", node: current() })}
                                    class="flex w-full items-center rounded-md px-2.5 py-1.5 text-left text-xs text-[var(--console-error)] outline-none data-[highlighted]:bg-[var(--console-error-bg)] disabled:opacity-50"
                                  >
                                    {t("Revoke access")}
                                  </Menu.Item>
                                </Show>
                              </Menu.Popup>
                            </Menu.Positioner>
                          </Menu.Portal>
                        </Menu.Root>
                      </div>
                    </div>
                    <div class="mt-4 rounded-lg bg-[var(--console-surface-muted)] px-4 py-3">
                      <dl class="grid gap-3 sm:grid-cols-3">
                        <div>
                          <dt class="text-[11px] text-muted-foreground">
                            {t("Collection status")}
                          </dt>
                          <dd class="mt-0.5 text-sm font-medium">
                            {query.isError
                              ? t("Node status unavailable")
                              : collectionStatus(current(), now())}
                          </dd>
                        </div>
                        <div>
                          <dt class="text-[11px] text-muted-foreground">
                            {t("Last confirmed sync")}
                          </dt>
                          <dd
                            class="console-mono mt-0.5 text-sm font-medium"
                            title={
                              current().lastConfirmedAt
                                ? new Date(current().lastConfirmedAt!).toLocaleString()
                                : undefined
                            }
                          >
                            {current().lastConfirmedAt
                              ? formatRelativeTime(current().lastConfirmedAt)
                              : t("Not reported yet")}
                          </dd>
                        </div>
                        <div>
                          <dt class="text-[11px] text-muted-foreground">{t("Pending uploads")}</dt>
                          <dd class="console-mono mt-0.5 text-sm font-medium">
                            {pendingUploadsText()}
                          </dd>
                        </div>
                      </dl>
                      <p class="mt-2.5 text-xs text-muted-foreground tabular-nums">
                        {query.isError
                          ? t("Node status unavailable")
                          : nodeStatus(current(), now())}
                        <Show when={current().queue?.oldestAt}>
                          {(oldestAt) => (
                            <>
                              {" · "}
                              {t("Oldest pending: {0}", [new Date(oldestAt()).toLocaleString()])}
                            </>
                          )}
                        </Show>
                      </p>
                    </div>
                    <Show when={!query.isError}>
                      <For each={missingSources(current())}>
                        {(agent) => (
                          <div
                            role="status"
                            class="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-md border border-[var(--console-warning)] bg-[var(--console-warning-bg)] px-3 py-2.5"
                          >
                            <div class="min-w-0 text-sm">
                              <p class="font-medium">
                                {t("{0} source no longer found", [agentDisplayName(agent)])}
                              </p>
                              <p class="mt-0.5 text-xs text-[var(--console-text-secondary)]">
                                {t(
                                  "{0} collected sessions remain. Ignore it if the Agent was removed.",
                                  [current().agents[agent]?.sessions ?? 0],
                                )}
                              </p>
                            </div>
                            <button
                              type="button"
                              class={nodeButton}
                              disabled={working()}
                              onClick={() => {
                                void toggleIgnored(current().id, agent, true);
                              }}
                            >
                              {t("Ignore source")}
                            </button>
                          </div>
                        )}
                      </For>
                    </Show>
                    <section
                      class="mt-5 border-t border-border pt-4"
                      aria-label={t("Agent sources")}
                    >
                      <h4 class="mb-1 text-sm font-semibold">{t("Agent sources")}</h4>
                      <CollectionSources
                        sources={current().health?.collection.sources}
                        stale={collectionStale()}
                        uploading={Boolean(current().queue?.batches)}
                        activity={current().agents}
                        ignored={current().ignoredSources}
                        onStopIgnoring={
                          query.isError || working()
                            ? undefined
                            : (agent) => {
                                void toggleIgnored(current().id, agent, false);
                              }
                        }
                      />
                    </section>
                    <Show
                      when={
                        recoveryHint() && recoveryHint() !== nodeStatus(current(), now())
                          ? recoveryHint()
                          : undefined
                      }
                    >
                      {(hint) => (
                        <p role="status" class="mt-3 text-sm text-[var(--console-warning)]">
                          {hint()}
                        </p>
                      )}
                    </Show>
                    <For each={fallbackCollectionErrors()} keyed={([agent]) => agent}>
                      {(entry) => (
                        <details class="mt-3 text-xs text-[var(--console-error)]">
                          <summary>{t("Collection failed: {0}", [entry()[0]])}</summary>
                          <p class="mt-2 break-words">{entry()[1]}</p>
                        </details>
                      )}
                    </For>
                    <Show when={current().error}>
                      {(nodeError) => (
                        <details class="mt-3 text-xs text-[var(--console-error)]">
                          <summary>{t("Error details")}</summary>
                          <p class="mt-2 break-words">{nodeError()}</p>
                        </details>
                      )}
                    </Show>
                    <Show when={current().incompleteSessions > 0}>
                      <p class="mt-3 text-sm text-[var(--console-error)]">
                        {t("{0} sessions need source content or a backup.", [
                          current().incompleteSessions,
                        ])}
                      </p>
                    </Show>
                    <details class="mt-5 border-t border-border pt-4 text-xs text-muted-foreground">
                      <summary class="cursor-pointer">{t("Diagnostics")}</summary>
                      <dl class="mt-3 grid gap-3 sm:grid-cols-2">
                        <div>
                          <dt>{t("Node ID")}</dt>
                          <dd class="console-mono mt-1 break-all">{current().id}</dd>
                        </div>
                        <div>
                          <dt>{t("Last heartbeat")}</dt>
                          <dd class="mt-1">
                            {current().lastSeen
                              ? new Date(current().lastSeen!).toLocaleString()
                              : t("Not connected yet")}
                          </dd>
                        </div>
                        <div>
                          <dt>{t("Last successful scan")}</dt>
                          <dd class="mt-1">
                            {current().health?.collection.lastSuccessAt
                              ? new Date(
                                  current().health!.collection.lastSuccessAt!,
                                ).toLocaleString()
                              : t("Not reported yet")}
                          </dd>
                        </div>
                      </dl>
                      <Show when={current().health}>
                        {(health) => (
                          <p class="mt-3">
                            {t("Status reported: {0}", [
                              new Date(health().reportedAt).toLocaleString(),
                            ])}
                          </p>
                        )}
                      </Show>
                    </details>
                    <NodeTasks
                      node={current()}
                      now={now()}
                      tasks={query.data?.tasks ?? []}
                      unavailable={query.isError}
                    />
                  </section>
                );
              }}
            </Show>
          </Show>
        </div>
      </Show>
      <Show when={query.data?.local}>
        <p class="mt-4 text-xs text-[var(--console-muted)]">
          {t("Local collection is disabled. Saved history remains available.")}
        </p>
      </Show>
      <Show when={doneMessage()}>
        {(message) => (
          <p role="status" class="mt-3 text-sm text-[var(--console-success)]">
            {message()}
          </p>
        )}
      </Show>
      <footer class="mt-6 flex flex-wrap items-center justify-between gap-3 border-t border-[var(--console-border)] pt-4 text-xs text-[var(--console-muted)]">
        <div class="space-y-0.5 tabular-nums">
          <p>
            {query.isError
              ? t("Node status unavailable")
              : t("{0}/{1} online", [
                  active().filter((node) => isNodeOnline(node, now())).length,
                  active().length,
                ])}
          </p>
          <p>
            {t("Hub v{0} · minimum Worker version: {1}", [
              query.data?.version ?? "…",
              query.data?.minimumWorkerVersion ?? "…",
            ])}
          </p>
        </div>
        <div class="flex flex-wrap items-center gap-2">
          <button
            type="button"
            class={nodeButton}
            disabled={!active().length || query.isError}
            onClick={() => setAction({ kind: "rescan", nodes: active(), all: true })}
          >
            {t("Rescan all Workers")}
          </button>
          <button
            type="button"
            class={nodePrimary}
            disabled={working() || query.isError}
            onClick={() => {
              void pair();
            }}
          >
            <BusyButtonLabel busy={pairing()} busyLabel={t("Working…")}>
              <Plug aria-hidden="true" class="size-4" />
              {t("Pair a Worker")}
            </BusyButtonLabel>
          </button>
        </div>
      </footer>
      <Show when={action()}>
        {(currentAction) => (
          <NodeActions
            action={currentAction()}
            onClose={() => setAction(null)}
            onUpdated={() => {
              const completed = currentAction();
              if (completed.kind === "remove") {
                setSelectedId((current) => (current === completed.node.id ? null : current));
              }
              setOperation({
                status: "done",
                message:
                  completed.kind === "rescan"
                    ? t("Rescan requested.")
                    : completed.kind === "remove"
                      ? t("Node removed.")
                      : t("Node updated."),
              });
              void query.refetch();
            }}
          />
        )}
      </Show>
    </NodeDialog>
  );
}
