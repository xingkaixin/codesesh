import { Link } from "react-router-dom";
import type { DashboardRecentSession } from "@codesesh/contract";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { findAgent, type AgentCatalog } from "../../lib/agents";
import { formatInt, formatRelativeTime, formatUsd } from "../../lib/format";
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

export function OverviewRecentSessions({
  sessions,
  agentCatalog,
}: {
  sessions: readonly DashboardRecentSession[];
  agentCatalog: AgentCatalog;
}) {
  useLocale();

  const visible = sessions.slice(0, RECENT_LIMIT);
  if (visible.length === 0) return null;

  return (
    <Panel
      role="region"
      aria-label={t("Recent sessions")}
      data-testid="overview-recent-sessions"
      className="overflow-hidden"
    >
      <div className="flex min-h-11 items-center gap-3 border-b border-[var(--console-border)] px-[18px] py-2">
        <h3 className="text-sm font-semibold text-[var(--console-text)]">{t("Recent sessions")}</h3>
      </div>
      <ul className="[&>li+li]:relative [&>li+li]:before:pointer-events-none [&>li+li]:before:absolute [&>li+li]:before:top-0 [&>li+li]:before:right-0 [&>li+li]:before:left-[46px] [&>li+li]:before:h-px [&>li+li]:before:bg-[var(--console-border)]">
        {visible.map((entry) => {
          const { session, reference } = entry;
          const agent = findAgent(agentCatalog, reference.agentName);
          const title = getSessionDisplayTitle(session);
          const projectName = sessionProjectLabel(session);
          const relativeTime = formatRelativeTime(session.time_updated ?? session.time_created);
          const firstTag = session.smart_tags?.[0];

          return (
            <li key={getSessionHeadReferenceKey(entry)}>
              <Link
                to={sessionRoutePath(reference)}
                data-testid="overview-recent-session-row"
                className="group flex items-center gap-3 px-[18px] py-2.5 motion-hover hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--brand)] focus-visible:outline-none"
              >
                {agent?.icon ? (
                  <AgentIcon
                    icon={agent.icon}
                    iconColored={agent.iconColored}
                    alt=""
                    className="size-4 shrink-0 object-contain text-[var(--console-text)]"
                  />
                ) : (
                  <Bot aria-hidden="true" className="size-4 shrink-0 text-[var(--console-muted)]" />
                )}
                <div className="min-w-0 flex-1">
                  <p className="truncate text-[13px] font-medium text-[var(--console-text)]">
                    {title}
                  </p>
                  <p className="mt-0.5 truncate text-[11px] text-[var(--console-muted)] tabular-nums">
                    {projectName ? `${projectName} · ${relativeTime}` : relativeTime}
                  </p>
                </div>
                {firstTag || session.custom_tags?.length ? (
                  <SmartTagChips
                    tags={firstTag ? [firstTag] : undefined}
                    customTags={session.custom_tags}
                    limit={2}
                    className="hidden shrink-0 sm:flex"
                  />
                ) : null}
                <div className="console-mono flex shrink-0 items-baseline gap-3 text-xs tabular-nums">
                  <span className="hidden text-[11px] text-[var(--console-muted)] md:inline">
                    {t("{0} messages", [formatInt(session.stats.message_count)])}
                  </span>
                  <span className="min-w-14 text-right font-medium text-[var(--console-text)]">
                    {session.stats.total_cost > 0 ? formatUsd(session.stats.total_cost) : "—"}
                  </span>
                </div>
                <ChevronRight
                  aria-hidden="true"
                  className="size-3.5 shrink-0 text-[var(--console-muted)] transition-transform group-hover:translate-x-0.5 group-hover:text-[var(--console-text)]"
                />
              </Link>
            </li>
          );
        })}
      </ul>
    </Panel>
  );
}
