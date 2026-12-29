import { For, Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import {
  AGENT_CATALOG,
  type AgentCollectionStatus,
  type NodeAgentActivity,
} from "@codesesh/contract";
import { t } from "../i18n/translate";
import { formatNumber, formatRelativeTime } from "../lib/format";
import { AgentIcon } from "./AgentIcon";

export function CollectionSources(props: {
  sources: Record<string, AgentCollectionStatus> | undefined;
  stale?: boolean;
  uploading?: boolean;
  activity?: Record<string, NodeAgentActivity>;
  ignored?: string[];
  onStopIgnoring?: (agent: string) => void;
}): JSX.Element {
  const entries = createMemo(() => (props.sources ? Object.entries(props.sources) : []));
  const absent = createMemo(() =>
    entries().filter(([, status]) => status.presence === "not-found" && !status.error),
  );
  const visible = createMemo(() => {
    const lastActivity = (name: string) => props.activity?.[name]?.lastActivity ?? 0;
    return entries()
      .filter(([, status]) => status.presence !== "not-found" || status.error)
      .sort(([left], [right]) => lastActivity(right) - lastActivity(left));
  });

  const renderRow = (entry: [string, AgentCollectionStatus]) => {
    const [name, status] = entry;
    const agent = AGENT_CATALOG.find((item) => item.name === name);
    const isIgnored = () => status.presence === "missing" && (props.ignored ?? []).includes(name);
    const warning = () => Boolean(status.error) || (status.presence === "missing" && !isIgnored());
    const stats = () => props.activity?.[name];
    const pending = status.presence === "pending";
    const isAbsent = status.presence === "not-found" && !status.error;
    const label = () =>
      isIgnored() ? t("Ignored") : sourceLabel(status, props.uploading ?? false);

    return (
      <li class="flex items-start gap-3 py-3">
        <Show when={agent}>
          {(resolvedAgent) => (
            <AgentIcon
              icon={resolvedAgent().icon}
              iconColored={(() => {
                const entry = resolvedAgent();
                return "iconColored" in entry && entry.iconColored;
              })()}
              alt=""
              class="mt-0.5 size-5 shrink-0"
            />
          )}
        </Show>
        <div class="min-w-0 flex-1">
          <div class="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1 text-sm">
            <span class="font-medium">{agent?.displayName ?? name}</span>
            <span
              class={
                props.stale || isAbsent || pending || isIgnored()
                  ? "text-muted-foreground"
                  : warning() || !status.complete || props.uploading
                    ? "text-[var(--console-warning)]"
                    : "text-[var(--console-success)]"
              }
            >
              {label()}
            </span>
          </div>
          <Show when={stats() && stats()!.sessions > 0 ? stats() : undefined}>
            {(s) => (
              <p
                class="mt-0.5 text-xs text-muted-foreground tabular-nums"
                title={(() => {
                  const last = s().lastActivity;
                  return last ? new Date(last).toLocaleString() : undefined;
                })()}
              >
                {t("{0} sessions · last active {1}", [
                  formatNumber(s().sessions),
                  formatRelativeTime(s().lastActivity),
                ])}
              </p>
            )}
          </Show>
          <Show
            when={isIgnored()}
            fallback={
              <Show
                when={status.error}
                fallback={
                  <Show
                    when={status.presence === "missing"}
                    fallback={
                      <Show when={!props.stale && !isAbsent && !pending && !status.complete}>
                        <p class="mt-1 text-xs text-muted-foreground">
                          {t("Older messages may not appear in search yet.")}
                        </p>
                      </Show>
                    }
                  >
                    <p class="mt-1 text-xs text-muted-foreground">
                      {t("Previously discovered. Check the source location and permissions.")}
                    </p>
                  </Show>
                }
              >
                <details class="mt-1 text-xs text-[var(--console-error)]">
                  <summary class="cursor-pointer">{t("Error details")}</summary>
                  <p class="mt-1 break-words">{status.error}</p>
                </details>
              </Show>
            }
          >
            <p class="mt-1 text-xs text-muted-foreground">
              {t("Collected sessions stay available. Collection resumes if the source returns.")}
              <Show when={props.onStopIgnoring}>
                {(stop) => (
                  <button
                    type="button"
                    class="ml-2 underline underline-offset-2 hover:text-[var(--console-text)]"
                    onClick={() => stop()(name)}
                  >
                    {t("Stop ignoring")}
                  </button>
                )}
              </Show>
            </p>
          </Show>
        </div>
      </li>
    );
  };

  return (
    <Show
      when={props.sources}
      fallback={
        <p class="text-xs text-muted-foreground">
          {t("Agent source details unavailable. Upgrade the collector to report them.")}
        </p>
      }
    >
      <div>
        <Show when={props.stale}>
          <p class="mb-2 text-xs text-muted-foreground">
            {t("Last reported state; Worker status may have changed.")}
          </p>
        </Show>
        <Show when={visible().length > 0}>
          <ul class="[&>li+li]:relative [&>li+li]:before:pointer-events-none [&>li+li]:before:absolute [&>li+li]:before:top-0 [&>li+li]:before:right-0 [&>li+li]:before:left-8 [&>li+li]:before:h-px [&>li+li]:before:bg-[var(--console-border)]">
            <For each={visible()}>{(entry) => renderRow(entry)}</For>
          </ul>
        </Show>
        <Show when={absent().length > 0}>
          <details class="mt-2 border-t border-border pt-3 text-xs text-muted-foreground">
            <summary class="cursor-pointer tabular-nums">
              {t("Not discovered · {0}", [absent().length])}
            </summary>
            <p class="mt-2">{t("No records found in the configured source locations.")}</p>
            <ul class="mt-1 [&>li+li]:relative [&>li+li]:before:pointer-events-none [&>li+li]:before:absolute [&>li+li]:before:top-0 [&>li+li]:before:right-0 [&>li+li]:before:left-8 [&>li+li]:before:h-px [&>li+li]:before:bg-[var(--console-border)]">
              <For each={absent()}>{(entry) => renderRow(entry)}</For>
            </ul>
          </details>
        </Show>
        <Show when={entries().length === 0}>
          <p class="text-xs text-muted-foreground">{t("No collection sources enabled.")}</p>
        </Show>
      </div>
    </Show>
  );
}

function sourceLabel(status: AgentCollectionStatus, uploading: boolean) {
  if (status.error) return t("Collection failed");
  switch (status.presence) {
    case "missing":
      return t("Source no longer found");
    case "not-found":
      return t("Not discovered");
    case "pending":
      return t("Not checked yet");
    case "available":
      if (!status.complete) return t("Collecting history");
      return uploading ? t("Collected; uploads pending") : t("Up to date");
  }
}
