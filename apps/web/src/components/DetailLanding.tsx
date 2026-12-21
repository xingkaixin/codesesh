import { getLocale } from "../i18n/language";
import { useLocale } from "../hooks/useLocale";
import { t } from "../i18n/translate";
import { memo, useMemo, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { Link } from "react-router-dom";
import { formatSessionReference, type SessionHead } from "@codesesh/contract";
import { findAgent, type AgentCatalog } from "../lib/agents";
import { formatCostSource, formatMoney, formatNumber, formatRelativeTime } from "../lib/format";
import { agentRoutePath, sessionRoutePath, type IndexedSession } from "../lib/session-indexes";
import { getSessionDisplayTitle } from "../lib/session-title";
import { AgentIcon } from "./AgentIcon";
import { BookmarkButton } from "./BookmarkButton";
import { SmartTagChips } from "./SmartTagChips";
import { BUTTON_OUTLINE_CLASS } from "./ui/dialog-styles";
import { Panel, PanelHeader } from "./ui/panel";

export interface LandingAgentItem {
  key: string;
  name: string;
  icon?: string;
  iconColored?: boolean;
  count: number;
}

interface DetailLandingProps {
  type: "global" | "agent" | "missing-agent" | "missing-session" | "load-failed";
  agentCatalog: AgentCatalog;
  sessions: IndexedSession[];
  agentItems: LandingAgentItem[];
  activeAgentKey?: string;
  attemptedAgentKey?: string;
  attemptedSessionId?: string | null;
  loadFailureMessage?: string;
  isBookmarked: (agentKey: string, sessionId: string, sourceNodeId?: string) => boolean;
  onToggleBookmark: (session: IndexedSession) => void;
  onRetry?: () => void;
}

function getSessionTotalTokens(stats: SessionHead["stats"]) {
  return stats.total_tokens ?? stats.total_input_tokens + stats.total_output_tokens;
}

function LandingCard({ label, value, hint }: { label: string; value: string; hint?: string }) {
  useLocale();

  return (
    <Panel className="p-4">
      <p className="console-eyebrow">{label}</p>
      <p className="console-mono mt-2 text-xl font-semibold text-[var(--console-text)]">{value}</p>
      {hint ? <p className="mt-1 text-xs text-[var(--console-muted)]">{hint}</p> : null}
    </Panel>
  );
}

function DiagnosticItem({ label, value }: { label: string; value: string }) {
  useLocale();

  return (
    <div className="rounded-md border border-[var(--console-border)] bg-[var(--console-surface-muted)] p-3">
      <p className="console-eyebrow">{label}</p>
      <p className="console-mono mt-2 break-all text-sm leading-6 text-[var(--console-text)]">
        {value}
      </p>
    </div>
  );
}

function MissingStateHero({
  title,
  description,
  iconSrc,
  iconColored,
  iconAlt,
}: {
  title: string;
  description: string;
  iconSrc?: string;
  iconColored?: boolean;
  iconAlt?: string;
}) {
  useLocale();

  return (
    <Panel className="flex flex-col gap-3 px-6 py-7 md:px-8">
      <div className="flex items-center gap-3">
        {iconSrc ? (
          <AgentIcon
            icon={iconSrc}
            iconColored={iconColored}
            alt={iconAlt || ""}
            className="size-6 shrink-0 object-contain"
          />
        ) : null}
        <h2 className="text-2xl leading-tight font-semibold text-[var(--console-text)]">{title}</h2>
      </div>
      <p className="max-w-[42rem] text-[13px] leading-[1.6] text-[var(--console-muted)]">
        {description}
      </p>
    </Panel>
  );
}

function AgentsPanel({ agentItems }: { agentItems: LandingAgentItem[] }) {
  useLocale();

  return (
    <Panel className="p-4">
      <PanelHeader title={t("Agents")} meta={t("{0} items", [agentItems.length])} />
      <ul className="mt-3 grid gap-2 sm:grid-cols-2">
        {agentItems.map((agent) => (
          <li key={agent.key}>
            <Link
              to={agentRoutePath(agent.key)}
              className="flex min-h-11 items-center gap-2 rounded-sm border border-transparent px-3 py-2 motion-hover hover:border-[var(--console-border)] hover:bg-[var(--console-surface-muted)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-bg)]"
            >
              {agent.icon ? (
                <AgentIcon
                  icon={agent.icon}
                  iconColored={agent.iconColored}
                  alt={agent.name}
                  className="size-4 object-contain"
                />
              ) : null}
              <span className="console-mono flex-1 text-xs text-[var(--console-text)]">
                {agent.name}
              </span>
              <span className="console-mono text-[11px] text-[var(--console-muted)]">
                {agent.count}
              </span>
            </Link>
          </li>
        ))}
      </ul>
    </Panel>
  );
}

const AGENT_SESSION_PAGE_SIZE = 25;

function SessionListPanel({
  title,
  sessions,
  totalCount = sessions.length,
  onShowMore,
  isBookmarked,
  onToggleBookmark,
}: {
  title: string;
  sessions: IndexedSession[];
  totalCount?: number;
  onShowMore?: () => void;
  isBookmarked: (agentKey: string, sessionId: string, sourceNodeId?: string) => boolean;
  onToggleBookmark: (session: IndexedSession) => void;
}) {
  useLocale();

  const list = useRef<HTMLUListElement>(null);

  if (totalCount === 0) {
    return (
      <Panel className="p-4 text-sm text-[var(--console-muted)]">{t("No sessions yet")}</Panel>
    );
  }

  const remaining = totalCount - sessions.length;

  return (
    <Panel className="p-4">
      <PanelHeader title={title} meta={t("{0} items", [totalCount])} />
      <ul ref={list} className="mt-3 space-y-2">
        {sessions.map((session) => {
          const bookmarked = isBookmarked(
            session.reference.agentName,
            session.reference.sessionId,
            session.reference.sourceNodeId,
          );
          return (
            <li key={formatSessionReference(session.reference)}>
              <div className="flex items-start gap-2 rounded-sm border border-transparent px-2 py-1.5 motion-hover hover:border-[var(--console-border)] hover:bg-[var(--console-surface-muted)]">
                <Link to={sessionRoutePath(session.reference)} className="min-w-0 flex-1">
                  <p className="line-clamp-1 text-sm text-[var(--console-text)]">
                    {getSessionDisplayTitle(session)}
                  </p>
                  <p className="console-mono mt-0.5 text-[11px] text-[var(--console-muted)]">
                    /{formatSessionReference(session.reference)} ·{" "}
                    {formatRelativeTime(session.time_updated || session.time_created)}
                  </p>
                  <SmartTagChips
                    tags={session.smart_tags}
                    customTags={session.custom_tags}
                    className="mt-1.5"
                  />
                </Link>
                <BookmarkButton active={bookmarked} onToggle={() => onToggleBookmark(session)} />
              </div>
            </li>
          );
        })}
      </ul>
      {remaining > 0 && onShowMore ? (
        <div className="mt-3 flex justify-center border-t border-[var(--console-border)] pt-3">
          <button
            type="button"
            onClick={(event) => {
              if (event.detail !== 0) return onShowMore();
              flushSync(onShowMore);
              list.current?.children[sessions.length]?.querySelector("a")?.focus();
            }}
            className={BUTTON_OUTLINE_CLASS}
          >
            {t("Show more ({0} remaining)", [remaining])}
          </button>
        </div>
      ) : null}
    </Panel>
  );
}

function RecentSessions({
  sessions,
  isBookmarked,
  onToggleBookmark,
}: {
  sessions: IndexedSession[];
  isBookmarked: (agentKey: string, sessionId: string, sourceNodeId?: string) => boolean;
  onToggleBookmark: (session: IndexedSession) => void;
}) {
  useLocale();

  return (
    <SessionListPanel
      title={t("Recent Sessions")}
      sessions={sessions}
      isBookmarked={isBookmarked}
      onToggleBookmark={onToggleBookmark}
    />
  );
}

export const DetailLanding = memo(function DetailLanding({
  type,
  agentCatalog,
  sessions,
  agentItems,
  activeAgentKey,
  attemptedAgentKey,
  attemptedSessionId,
  loadFailureMessage,
  isBookmarked,
  onToggleBookmark,
  onRetry,
}: DetailLandingProps) {
  useLocale();

  const [agentPage, setAgentPage] = useState<{ agentKey?: string; count: number }>({
    agentKey: activeAgentKey,
    count: AGENT_SESSION_PAGE_SIZE,
  });
  const visibleAgentSessionCount =
    agentPage.agentKey === activeAgentKey ? agentPage.count : AGENT_SESSION_PAGE_SIZE;

  const {
    sortedSessions,
    recentSessions,
    totalMessages,
    totalTokens,
    totalCost,
    costSource,
    latestUpdatedAt,
  } = useMemo(() => {
    const sortedSessions = sessions.toSorted(
      (a, b) => (b.time_updated || b.time_created || 0) - (a.time_updated || a.time_created || 0),
    );
    let totalMessages = 0;
    let totalTokens = 0;
    let totalCost = 0;
    let hasEstimatedCost = false;
    for (const session of sessions) {
      totalMessages += session.stats.message_count;
      totalTokens += getSessionTotalTokens(session.stats);
      totalCost += session.stats.total_cost;
      hasEstimatedCost ||= session.stats.cost_source === "estimated";
    }
    return {
      sortedSessions,
      recentSessions: sortedSessions.slice(0, 5),
      totalMessages,
      totalTokens,
      totalCost,
      costSource:
        totalCost > 0
          ? hasEstimatedCost
            ? ("estimated" as const)
            : ("recorded" as const)
          : undefined,
      latestUpdatedAt: sortedSessions[0]?.time_updated || sortedSessions[0]?.time_created,
    };
  }, [sessions]);

  if (type === "missing-agent") {
    const requestedPath = `/${attemptedAgentKey || "unknown"}${attemptedSessionId ? `/${attemptedSessionId}` : ""}`;

    return (
      <div className="mx-auto max-w-4xl space-y-4">
        <MissingStateHero
          title={t("This agent isn't on the roster.")}
          description={t(
            "The path you requested is valid in shape, but there is no matching agent in the current registry. It may not be connected yet, or its name may not match what the system recognizes.",
          )}
        />

        <DiagnosticItem label={t("Requested Path")} value={requestedPath} />

        <AgentsPanel agentItems={agentItems} />
      </div>
    );
  }

  if (type === "missing-session") {
    const agent = activeAgentKey ? findAgent(agentCatalog, activeAgentKey) : undefined;
    const displayName = agent?.displayName ?? activeAgentKey ?? t("Unknown Agent");
    const agentIcon = agent?.icon;
    const sessionId = attemptedSessionId || "unknown-session";

    return (
      <div className="mx-auto max-w-4xl space-y-4">
        <MissingStateHero
          title={t("This session isn't in the index.")}
          description={t(
            "{0} is available, but the session you're looking for does not exist in the current index. The session ID may be incorrect, or the record may never have been part of this dataset.",
            [displayName],
          )}
          iconSrc={agentIcon}
          iconColored={agent?.iconColored}
          iconAlt={displayName}
        />

        <div className="grid gap-3 md:grid-cols-2">
          <div className="rounded-md border border-[var(--console-border)] bg-[var(--console-surface-muted)] p-3">
            <p className="console-eyebrow">{t("Agent")}</p>
            <div className="mt-2 flex items-center gap-2">
              {agentIcon ? (
                <AgentIcon
                  icon={agentIcon}
                  iconColored={agent?.iconColored}
                  alt={displayName}
                  className="size-4 shrink-0 object-contain"
                />
              ) : null}
              <p className="console-mono break-all text-sm leading-6 text-[var(--console-text)]">
                {displayName}
              </p>
            </div>
          </div>
          <DiagnosticItem label={t("Session")} value={sessionId} />
        </div>

        <RecentSessions
          sessions={recentSessions}
          isBookmarked={isBookmarked}
          onToggleBookmark={onToggleBookmark}
        />
      </div>
    );
  }

  if (type === "load-failed") {
    return (
      <div className="mx-auto max-w-4xl space-y-4">
        <MissingStateHero
          title={t("We couldn't load this session.")}
          description={t(
            "The session request failed before we could determine whether the record exists. It may still be available once the connection or server recovers.",
          )}
        />

        <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[var(--console-error-border)] bg-[var(--console-error-bg)]/50 p-3.5">
          <div className="min-w-0 flex-1">
            <p className="text-xs font-medium text-[var(--console-text)]">
              {t("Check that CodeSesh is running, then retry.")}
            </p>
            {loadFailureMessage ? (
              <details className="mt-1.5">
                <summary className="cursor-pointer text-[11px] font-medium text-[var(--console-muted)] hover:text-[var(--console-text)]">
                  {t("Technical details")}
                </summary>
                <p className="console-mono mt-1.5 rounded-[6px] border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 py-1.5 text-[11px] break-words text-[var(--console-text-secondary)]">
                  {loadFailureMessage}
                </p>
              </details>
            ) : null}
          </div>
          <button type="button" onClick={onRetry} className={`${BUTTON_OUTLINE_CLASS} shrink-0`}>
            {t("Retry")}
          </button>
        </div>

        <RecentSessions
          sessions={recentSessions}
          isBookmarked={isBookmarked}
          onToggleBookmark={onToggleBookmark}
        />
      </div>
    );
  }

  if (type === "global") {
    return (
      <div className="mx-auto max-w-4xl space-y-4">
        <div className="grid gap-3 md:grid-cols-3">
          <LandingCard label={t("Total Sessions")} value={formatNumber(sessions.length)} />
          <LandingCard label={t("Total Messages")} value={formatNumber(totalMessages)} />
          <LandingCard
            label={t("Latest Activity")}
            value={formatRelativeTime(latestUpdatedAt)}
            hint={
              latestUpdatedAt ? new Date(latestUpdatedAt).toLocaleString(getLocale()) : undefined
            }
          />
        </div>

        <AgentsPanel agentItems={agentItems} />

        <RecentSessions
          sessions={recentSessions}
          isBookmarked={isBookmarked}
          onToggleBookmark={onToggleBookmark}
        />
      </div>
    );
  }

  // type === "agent"
  const activeAgent = activeAgentKey ? findAgent(agentCatalog, activeAgentKey) : undefined;
  const displayName = activeAgent?.displayName ?? t("Unknown Agent");

  return (
    <div className="mx-auto max-w-4xl space-y-4">
      <Panel className="p-4">
        <div className="flex items-center gap-3">
          {activeAgent?.icon ? (
            <AgentIcon
              icon={activeAgent.icon}
              iconColored={activeAgent.iconColored}
              alt={displayName}
              className="size-6 object-contain"
            />
          ) : null}
          <div>
            <h3 className="console-display text-[15px] font-semibold text-[var(--console-text)]">
              {displayName}
            </h3>
            <p className="console-mono text-xs text-[var(--console-muted)]">
              {t("Select a session to view details")}
            </p>
          </div>
        </div>
      </Panel>

      <div className="grid gap-3 sm:grid-cols-2 md:grid-cols-4">
        <LandingCard label={t("Sessions")} value={formatNumber(sessions.length)} />
        <LandingCard label={t("Messages")} value={formatNumber(totalMessages)} />
        <LandingCard label={t("Tokens")} value={formatNumber(totalTokens)} />
        <LandingCard
          label={t("Total Cost")}
          value={formatMoney(totalCost)}
          hint={formatCostSource(costSource)}
        />
      </div>

      <SessionListPanel
        title={t("Sessions")}
        sessions={sortedSessions.slice(0, visibleAgentSessionCount)}
        totalCount={sortedSessions.length}
        onShowMore={() =>
          setAgentPage({
            agentKey: activeAgentKey,
            count: visibleAgentSessionCount + AGENT_SESSION_PAGE_SIZE,
          })
        }
        isBookmarked={isBookmarked}
        onToggleBookmark={onToggleBookmark}
      />
    </div>
  );
});
