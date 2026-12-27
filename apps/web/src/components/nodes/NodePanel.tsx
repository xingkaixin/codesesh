import { useRef, useState } from "react";
import { useLocale } from "../../hooks/useLocale";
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
import type { SourceNode } from "@codesesh/contract";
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

export function NodePanel({ onClose }: { onClose: () => void }) {
  useLocale();
  const query = useNodes();
  const now = useNodeClock();
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [action, setAction] = useState<NodeAction | null>(null);
  const [operation, setOperation] = useState<Operation>(IDLE);
  const menuTriggerRef = useRef<HTMLButtonElement>(null);
  const pairing = operation.status === "pairing";
  const working = pairing || operation.status === "ignoring";
  const failed = (failure: unknown): Operation => ({
    status: "failed",
    message: failure instanceof Error ? failure.message : t("Unable to update node."),
  });
  const nodes = query.data?.nodes ?? [];
  const active = nodes.filter((node) => !node.revoked);
  const revoked = nodes.filter((node) => node.revoked);
  const orderedNodes = [...active, ...revoked];
  const selected = orderedNodes.find((node) => node.id === selectedId) ?? orderedNodes[0];
  const recoveryHint = selected ? nodeRecoveryHint(selected) : null;
  const renderNodeItem = (node: SourceNode) => {
    const online = isNodeOnline(node, now) && !query.isError;
    const attention = nodeNeedsAttention(node);
    const isSelected = selected?.id === node.id;
    return (
      <li key={node.id}>
        <button
          aria-pressed={isSelected}
          onClick={() => {
            setSelectedId(node.id);
            setOperation((current) => (current.status === "done" ? IDLE : current));
          }}
          className={`motion-hover w-full rounded-md px-3 py-2 text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)] ${isSelected ? "bg-[var(--console-surface)] shadow-[var(--shadow-raised)]" : "hover:bg-[var(--console-surface)]/60"} ${node.revoked && !isSelected ? "opacity-70 hover:opacity-100" : ""}`}
        >
          <span className="console-mono block truncate text-sm font-medium">{node.name}</span>
          <span className="mt-1 flex items-center gap-1.5 text-xs text-[var(--console-muted)] tabular-nums">
            <span
              aria-hidden="true"
              className={`size-1.5 shrink-0 rounded-full ${attention ? "bg-[var(--console-warning)]" : online ? "bg-[var(--console-success)]" : "bg-[var(--console-muted)]"}`}
            />
            {query.isError
              ? t("Node status unavailable")
              : node.revoked
                ? t("Access revoked")
                : node.error
                  ? t("Needs attention")
                  : online
                    ? node.queue?.batches
                      ? t("Uploading · {0} batches", [node.queue.batches])
                      : t("Synced {0}", [formatRelativeTime(node.lastConfirmedAt ?? node.lastSeen)])
                    : t("Offline · last seen {0}", [formatRelativeTime(node.lastSeen)])}
          </span>
          {!node.error && attention && (
            <span className="mt-1 block text-xs text-[var(--console-warning)] tabular-nums">
              {t("{0} sources need attention", [missingSources(node).length])}
            </span>
          )}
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
    <NodeDialog wide title={t("Source nodes")} onClose={onClose} busy={pairing}>
      {(operation.status === "failed" || query.isError) && (
        <p role="alert" className="mt-4 text-sm text-[var(--console-error)]">
          {operation.status === "failed"
            ? operation.message
            : t("Unable to load nodes. Check the Hub connection.")}
          <button
            className={`${nodeButton} ml-2`}
            onClick={() => {
              setOperation(IDLE);
              void query.refetch();
            }}
          >
            {t("Retry")}
          </button>
        </p>
      )}
      {query.isPending && (
        <div
          role="status"
          className="mt-4 min-h-[320px] space-y-3 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-5"
        >
          <span className="sr-only">{t("Loading...")}</span>
          <div aria-hidden="true" className="skeleton-shimmer h-5 w-40 rounded-sm" />
          <div aria-hidden="true" className="skeleton-shimmer h-3.5 w-64 rounded-sm" />
          <div aria-hidden="true" className="skeleton-shimmer mt-4 h-24 w-full rounded-md" />
          <div aria-hidden="true" className="skeleton-shimmer h-20 w-full rounded-md" />
        </div>
      )}
      {query.isSuccess && nodes.length === 0 && (
        <EmptyState
          illustration={<NodeMapIllustration />}
          title={t("No Workers paired. Create a token to connect your first machine.")}
          className="mt-4"
        />
      )}
      {selected && (
        <div
          className={
            orderedNodes.length > 1 ? "mt-4 grid gap-5 lg:grid-cols-[232px_minmax(0,1fr)]" : "mt-4"
          }
        >
          {orderedNodes.length > 1 && (
            <div className="self-start rounded-lg bg-[var(--console-sidebar-bg)] p-1.5">
              {active.length > 0 && (
                <ul aria-label={t("Source nodes")} className="space-y-1">
                  {active.map(renderNodeItem)}
                </ul>
              )}
              {revoked.length > 0 && (
                <div
                  className={
                    active.length > 0
                      ? "mt-2 border-t border-[var(--console-border)] pt-2"
                      : undefined
                  }
                >
                  <p className="px-3 pb-1 text-[11px] font-medium text-[var(--console-muted)]">
                    {t("Revoked")}
                  </p>
                  <ul aria-label={t("Revoked")} className="space-y-1">
                    {revoked.map(renderNodeItem)}
                  </ul>
                </div>
              )}
            </div>
          )}
          <section key={selected.id} className="min-w-0">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div className="min-w-0">
                <h3 className="console-mono break-words text-lg font-semibold">{selected.name}</h3>
                <p className="console-mono mt-0.5 break-all text-xs text-[var(--console-muted)]">
                  {[
                    selected.health?.host && hostSummary(selected.health.host, selected.name),
                    selected.id === "local" && t("Local source"),
                    `Worker v${selected.version}`,
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </p>
              </div>
              <div className="flex shrink-0 items-center gap-1.5">
                {!selected.revoked && (
                  <button
                    className={nodeButton}
                    disabled={query.isError}
                    onClick={() => setAction({ kind: "rescan", nodes: [selected], all: false })}
                  >
                    {t("Rescan")}
                  </button>
                )}
                <Menu.Root modal={false}>
                  <Menu.Trigger
                    ref={menuTriggerRef}
                    aria-label={t("Node options")}
                    className="inline-flex size-8 items-center justify-center rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] text-[var(--console-muted)] motion-hover hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                  >
                    <MoreHorizontal aria-hidden="true" className="size-4" />
                  </Menu.Trigger>
                  <Menu.Portal>
                    <Menu.Positioner side="bottom" align="end" sideOffset={6} className="z-[75]">
                      <Menu.Popup
                        finalFocus={menuTriggerRef}
                        className="motion-menu w-48 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-1 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
                      >
                        <Menu.Item
                          onClick={() => setAction({ kind: "rename", node: selected })}
                          className="flex w-full items-center rounded-md px-2.5 py-1.5 text-left text-xs text-[var(--console-text)] outline-none data-[highlighted]:bg-[var(--console-surface-muted)]"
                        >
                          {t("Rename")}
                        </Menu.Item>
                        <Menu.Item
                          disabled={query.isError}
                          onClick={() => setAction({ kind: "replace", node: selected })}
                          className="flex w-full items-center rounded-md px-2.5 py-1.5 text-left text-xs text-[var(--console-text)] outline-none data-[highlighted]:bg-[var(--console-surface-muted)] disabled:opacity-50"
                        >
                          {t("Replace Worker")}
                        </Menu.Item>
                        {!selected.revoked ? (
                          <>
                            <div
                              role="separator"
                              className="my-1 h-px bg-[var(--console-border)]"
                            />
                            <Menu.Item
                              disabled={query.isError}
                              onClick={() => setAction({ kind: "revoke", node: selected })}
                              className="flex w-full items-center rounded-md px-2.5 py-1.5 text-left text-xs text-[var(--console-error)] outline-none data-[highlighted]:bg-[var(--console-error-bg)] disabled:opacity-50"
                            >
                              {t("Revoke access")}
                            </Menu.Item>
                          </>
                        ) : canRemoveNode(selected) ? (
                          <>
                            <div
                              role="separator"
                              className="my-1 h-px bg-[var(--console-border)]"
                            />
                            <Menu.Item
                              disabled={query.isError}
                              onClick={() => setAction({ kind: "remove", node: selected })}
                              className="flex w-full items-center rounded-md px-2.5 py-1.5 text-left text-xs text-[var(--console-error)] outline-none data-[highlighted]:bg-[var(--console-error-bg)] disabled:opacity-50"
                            >
                              {t("Remove node")}
                            </Menu.Item>
                          </>
                        ) : null}
                      </Menu.Popup>
                    </Menu.Positioner>
                  </Menu.Portal>
                </Menu.Root>
              </div>
            </div>
            <div className="mt-4 rounded-lg bg-[var(--console-surface-muted)] px-4 py-3">
              <dl className="grid gap-3 sm:grid-cols-3">
                <div>
                  <dt className="text-[11px] text-muted-foreground">{t("Collection status")}</dt>
                  <dd className="mt-0.5 text-sm font-medium">
                    {query.isError ? t("Node status unavailable") : collectionStatus(selected, now)}
                  </dd>
                </div>
                <div>
                  <dt className="text-[11px] text-muted-foreground">{t("Last confirmed sync")}</dt>
                  <dd
                    className="console-mono mt-0.5 text-sm font-medium"
                    title={
                      selected.lastConfirmedAt
                        ? new Date(selected.lastConfirmedAt).toLocaleString()
                        : undefined
                    }
                  >
                    {selected.lastConfirmedAt
                      ? formatRelativeTime(selected.lastConfirmedAt)
                      : t("Not reported yet")}
                  </dd>
                </div>
                <div>
                  <dt className="text-[11px] text-muted-foreground">{t("Pending uploads")}</dt>
                  <dd className="console-mono mt-0.5 text-sm font-medium">
                    {selected.queue
                      ? t("{0} pending batches · {1} MB", [
                          selected.queue.batches,
                          (selected.queue.bytes / 1048576).toFixed(1),
                        ])
                      : t("Queue status unavailable")}
                  </dd>
                </div>
              </dl>
              <p className="mt-2.5 text-xs text-muted-foreground tabular-nums">
                {query.isError ? t("Node status unavailable") : nodeStatus(selected, now)}
                {selected.queue?.oldestAt ? (
                  <>
                    {" · "}
                    {t("Oldest pending: {0}", [new Date(selected.queue.oldestAt).toLocaleString()])}
                  </>
                ) : null}
              </p>
            </div>
            {!query.isError &&
              missingSources(selected).map((agent) => (
                <div
                  key={agent}
                  role="status"
                  className="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-md border border-[var(--console-warning)] bg-[var(--console-warning-bg)] px-3 py-2.5"
                >
                  <div className="min-w-0 text-sm">
                    <p className="font-medium">
                      {t("{0} source no longer found", [agentDisplayName(agent)])}
                    </p>
                    <p className="mt-0.5 text-xs text-[var(--console-text-secondary)]">
                      {t("{0} collected sessions remain. Ignore it if the Agent was removed.", [
                        selected.agents[agent]?.sessions ?? 0,
                      ])}
                    </p>
                  </div>
                  <button
                    className={nodeButton}
                    disabled={working}
                    onClick={() => {
                      void toggleIgnored(selected.id, agent, true);
                    }}
                  >
                    {t("Ignore source")}
                  </button>
                </div>
              ))}
            <section className="mt-5 border-t border-border pt-4" aria-label={t("Agent sources")}>
              <h4 className="mb-1 text-sm font-semibold">{t("Agent sources")}</h4>
              <CollectionSources
                sources={selected.health?.collection.sources}
                stale={
                  query.isError ||
                  !isNodeOnline(selected, now) ||
                  selected.health == null ||
                  now - selected.health.reportedAt > 60000 ||
                  Boolean(selected.error)
                }
                uploading={Boolean(selected.queue?.batches)}
                activity={selected.agents}
                ignored={selected.ignoredSources}
                onStopIgnoring={
                  query.isError || working
                    ? undefined
                    : (agent) => {
                        void toggleIgnored(selected.id, agent, false);
                      }
                }
              />
            </section>
            {recoveryHint && recoveryHint !== nodeStatus(selected, now) && (
              <p role="status" className="mt-3 text-sm text-[var(--console-warning)]">
                {recoveryHint}
              </p>
            )}
            {!selected.health?.collection.sources &&
              selected.health &&
              Object.entries(selected.health.collection.errors).map(([agent, error]) => (
                <details key={agent} className="mt-3 text-xs text-[var(--console-error)]">
                  <summary>{t("Collection failed: {0}", [agent])}</summary>
                  <p className="mt-2 break-words">{error}</p>
                </details>
              ))}
            {selected.error && (
              <details className="mt-3 text-xs text-[var(--console-error)]">
                <summary>{t("Error details")}</summary>
                <p className="mt-2 break-words">{selected.error}</p>
              </details>
            )}
            {selected.incompleteSessions > 0 && (
              <p className="mt-3 text-sm text-[var(--console-error)]">
                {t("{0} sessions need source content or a backup.", [selected.incompleteSessions])}
              </p>
            )}
            <details className="mt-5 border-t border-border pt-4 text-xs text-muted-foreground">
              <summary className="cursor-pointer">{t("Diagnostics")}</summary>
              <dl className="mt-3 grid gap-3 sm:grid-cols-2">
                <div>
                  <dt>{t("Node ID")}</dt>
                  <dd className="console-mono mt-1 break-all">{selected.id}</dd>
                </div>
                <div>
                  <dt>{t("Last heartbeat")}</dt>
                  <dd className="mt-1">
                    {selected.lastSeen
                      ? new Date(selected.lastSeen).toLocaleString()
                      : t("Not connected yet")}
                  </dd>
                </div>
                <div>
                  <dt>{t("Last successful scan")}</dt>
                  <dd className="mt-1">
                    {selected.health?.collection.lastSuccessAt
                      ? new Date(selected.health.collection.lastSuccessAt).toLocaleString()
                      : t("Not reported yet")}
                  </dd>
                </div>
              </dl>
              {selected.health && (
                <p className="mt-3">
                  {t("Status reported: {0}", [
                    new Date(selected.health.reportedAt).toLocaleString(),
                  ])}
                </p>
              )}
            </details>
            <NodeTasks
              key={selected.id}
              node={selected}
              now={now}
              tasks={query.data?.tasks ?? []}
              unavailable={query.isError}
            />
          </section>
        </div>
      )}
      {query.data?.local && (
        <p className="mt-4 text-xs text-[var(--console-muted)]">
          {t("Local collection is disabled. Saved history remains available.")}
        </p>
      )}
      {operation.status === "done" && (
        <p role="status" className="mt-3 text-sm text-[var(--console-success)]">
          {operation.message}
        </p>
      )}
      <footer className="mt-6 flex flex-wrap items-center justify-between gap-3 border-t border-[var(--console-border)] pt-4 text-xs text-[var(--console-muted)]">
        <div className="space-y-0.5 tabular-nums">
          <p>
            {query.isError
              ? t("Node status unavailable")
              : t("{0}/{1} online", [
                  active.filter((node) => isNodeOnline(node, now)).length,
                  active.length,
                ])}
          </p>
          <p>
            {t("Hub v{0} · minimum Worker version: {1}", [
              query.data?.version ?? "…",
              query.data?.minimumWorkerVersion ?? "…",
            ])}
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            className={nodeButton}
            disabled={!active.length || query.isError}
            onClick={() => setAction({ kind: "rescan", nodes: active, all: true })}
          >
            {t("Rescan all Workers")}
          </button>
          <button
            className={nodePrimary}
            disabled={working || query.isError}
            onClick={() => {
              void pair();
            }}
          >
            <BusyButtonLabel busy={pairing} busyLabel={t("Working…")}>
              <Plug aria-hidden="true" className="size-4" />
              {t("Pair a Worker")}
            </BusyButtonLabel>
          </button>
        </div>
      </footer>
      {action && (
        <NodeActions
          action={action}
          onClose={() => setAction(null)}
          onUpdated={() => {
            if (action.kind === "remove") {
              setSelectedId((current) => (current === action.node.id ? null : current));
            }
            setOperation({
              status: "done",
              message:
                action.kind === "rescan"
                  ? t("Rescan requested.")
                  : action.kind === "remove"
                    ? t("Node removed.")
                    : t("Node updated."),
            });
            void query.refetch();
          }}
        />
      )}
    </NodeDialog>
  );
}
