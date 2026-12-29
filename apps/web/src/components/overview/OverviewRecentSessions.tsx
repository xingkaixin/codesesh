import { For, Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { DashboardRecentSession } from "@codesesh/contract";
import { t } from "../../i18n/translate";
import { findAgent, type AgentCatalog } from "../../lib/agents";
import { formatInt, formatRelativeTime, formatUsd } from "../../lib/format";
import { Link } from "../../lib/router-link";
import { getSessionHeadReferenceKey, sessionRoutePath } from "../../lib/session-indexes";
import { getSessionDisplayTitle } from "../../lib/session-title";
import { AgentIcon } from "../AgentIcon";
import { SmartTagChips } from "../SmartTagChips";
import { Bot, ChevronRight } from "../ui/icons";
import { Panel } from "../ui/panel";

const RECENT_LIMIT = 5;

function sessionProjectLabel(session: DashboardRecentSession["session"]): string {
  if (session.project_identity?.displayName) return session.project_identity.displayName;
  const trimmed = session.directory.replace(/\/+$/, "");
  const segments = trimmed.split("/").filter(Boolean);
  return segments.at(-1) ?? session.directory;
}

export function OverviewRecentSessions(props: {
  sessions: readonly DashboardRecentSession[];
  agentCatalog: AgentCatalog;
}): JSX.Element {
  const visible = createMemo(() => props.sessions.slice(0, RECENT_LIMIT));

  return (
    <Show when={visible().length > 0}>
      <Panel
        role="region"
        aria-label={t("Recent sessions")}
        data-testid="overview-recent-sessions"
        class="overflow-hidden"
      >
        <div class="flex min-h-11 items-center gap-3 border-b border-[var(--console-border)] px-[18px] py-2">
          <h3 class="text-sm font-semibold text-[var(--console-text)]">{t("Recent sessions")}</h3>
        </div>
        <ul class="[&>li+li]:relative [&>li+li]:before:pointer-events-none [&>li+li]:before:absolute [&>li+li]:before:top-0 [&>li+li]:before:right-0 [&>li+li]:before:left-[46px] [&>li+li]:before:h-px [&>li+li]:before:bg-[var(--console-border)]">
          <For each={visible()} keyed={(entry) => getSessionHeadReferenceKey(entry)}>
            {(entry) => {
              const agentIcon = () => {
                const info = findAgent(props.agentCatalog, entry().reference.agentName);
                return info?.icon ? { icon: info.icon, iconColored: info.iconColored } : null;
              };
              const title = () => getSessionDisplayTitle(entry().session);
              const projectName = () => sessionProjectLabel(entry().session);
              const relativeTime = () =>
                formatRelativeTime(entry().session.time_updated ?? entry().session.time_created);
              const firstTag = () => entry().session.smart_tags?.[0];

              return (
                <li>
                  <Link
                    to={sessionRoutePath(entry().reference)}
                    data-testid="overview-recent-session-row"
                    class="group flex items-center gap-3 px-[18px] py-2.5 motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                  >
                    <Show
                      when={agentIcon()}
                      fallback={
                        <Bot
                          aria-hidden="true"
                          class="size-4 shrink-0 text-[var(--console-muted)]"
                        />
                      }
                    >
                      {(icon) => (
                        <AgentIcon
                          icon={icon().icon}
                          iconColored={icon().iconColored}
                          alt=""
                          class="size-4 shrink-0 object-contain text-[var(--console-text)]"
                        />
                      )}
                    </Show>
                    <div class="min-w-0 flex-1">
                      <p class="truncate text-[13px] font-medium text-[var(--console-text)]">
                        {title()}
                      </p>
                      <p class="mt-0.5 truncate text-[11px] text-[var(--console-muted)] tabular-nums">
                        {projectName() ? `${projectName()} · ${relativeTime()}` : relativeTime()}
                      </p>
                    </div>
                    <Show when={firstTag()}>
                      {(tag) => (
                        <SmartTagChips tags={[tag()]} limit={1} class="hidden shrink-0 sm:flex" />
                      )}
                    </Show>
                    <div class="console-mono flex shrink-0 items-baseline gap-3 text-xs tabular-nums">
                      <span class="hidden text-[11px] text-[var(--console-muted)] md:inline">
                        {t("{0} messages", [formatInt(entry().session.stats.message_count)])}
                      </span>
                      <span class="min-w-14 text-right font-medium text-[var(--console-text)]">
                        {entry().session.stats.total_cost > 0
                          ? formatUsd(entry().session.stats.total_cost)
                          : "—"}
                      </span>
                    </div>
                    <ChevronRight
                      aria-hidden="true"
                      class="size-3.5 shrink-0 text-[var(--console-muted)] transition-transform group-hover:translate-x-0.5 group-hover:text-[var(--console-text)]"
                    />
                  </Link>
                </li>
              );
            }}
          </For>
        </ul>
      </Panel>
    </Show>
  );
}
