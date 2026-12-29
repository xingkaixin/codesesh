import { For, Match, Show, Switch, createMemo, createSignal, flush } from "solid-js";
import type { JSX } from "@solidjs/web";
import { formatSessionReference, type SessionHead } from "@codesesh/contract";
import { getLocale } from "../i18n/language";
import { t } from "../i18n/translate";
import { Link } from "../lib/router-link";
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

function LandingCard(props: { label: string; value: string; hint?: string }): JSX.Element {
  return (
    <Panel class="p-4">
      <p class="console-eyebrow">{props.label}</p>
      <p class="console-mono mt-2 text-xl font-semibold text-[var(--console-text)]">
        {props.value}
      </p>
      <Show when={props.hint}>
        {(hint) => <p class="mt-1 text-xs text-[var(--console-muted)]">{hint()}</p>}
      </Show>
    </Panel>
  );
}

function DiagnosticItem(props: { label: string; value: string }): JSX.Element {
  return (
    <div class="rounded-md border border-[var(--console-border)] bg-[var(--console-surface-muted)] p-3">
      <p class="console-eyebrow">{props.label}</p>
      <p class="console-mono mt-2 break-all text-sm leading-6 text-[var(--console-text)]">
        {props.value}
      </p>
    </div>
  );
}

function MissingStateHero(props: {
  title: string;
  description: string;
  iconSrc?: string;
  iconColored?: boolean;
  iconAlt?: string;
}): JSX.Element {
  return (
    <Panel class="flex flex-col gap-3 px-6 py-7 md:px-8">
      <div class="flex items-center gap-3">
        <Show when={props.iconSrc}>
          {(src) => (
            <AgentIcon
              icon={src()}
              iconColored={props.iconColored}
              alt={props.iconAlt || ""}
              class="size-6 shrink-0 object-contain"
            />
          )}
        </Show>
        <h2 class="text-2xl leading-tight font-semibold text-[var(--console-text)]">
          {props.title}
        </h2>
      </div>
      <p class="max-w-[42rem] text-[13px] leading-[1.6] text-[var(--console-muted)]">
        {props.description}
      </p>
    </Panel>
  );
}

function AgentsPanel(props: { agentItems: LandingAgentItem[] }): JSX.Element {
  return (
    <Panel class="p-4">
      <PanelHeader title={t("Agents")} meta={t("{0} items", [props.agentItems.length])} />
      <ul class="mt-3 grid gap-2 sm:grid-cols-2">
        <For each={props.agentItems}>
          {(agent) => (
            <li>
              <Link
                to={agentRoutePath(agent.key)}
                class="flex min-h-11 items-center gap-2 rounded-sm border border-transparent px-3 py-2 motion-hover hover:border-[var(--console-border)] hover:bg-[var(--console-surface-muted)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-bg)]"
              >
                <Show when={agent.icon}>
                  {(icon) => (
                    <AgentIcon
                      icon={icon()}
                      iconColored={agent.iconColored}
                      alt={agent.name}
                      class="size-4 object-contain"
                    />
                  )}
                </Show>
                <span class="console-mono flex-1 text-xs text-[var(--console-text)]">
                  {agent.name}
                </span>
                <span class="console-mono text-[11px] text-[var(--console-muted)]">
                  {agent.count}
                </span>
              </Link>
            </li>
          )}
        </For>
      </ul>
    </Panel>
  );
}

const AGENT_SESSION_PAGE_SIZE = 25;

function SessionListPanel(props: {
  title: string;
  sessions: IndexedSession[];
  totalCount?: number;
  onShowMore?: () => void;
  isBookmarked: (agentKey: string, sessionId: string, sourceNodeId?: string) => boolean;
  onToggleBookmark: (session: IndexedSession) => void;
}): JSX.Element {
  let listEl: HTMLUListElement | undefined;
  const totalCount = () => props.totalCount ?? props.sessions.length;
  const remaining = () => totalCount() - props.sessions.length;

  return (
    <Show
      when={totalCount() > 0}
      fallback={
        <Panel class="p-4 text-sm text-[var(--console-muted)]">{t("No sessions yet")}</Panel>
      }
    >
      <Panel class="p-4">
        <PanelHeader title={props.title} meta={t("{0} items", [totalCount()])} />
        <ul ref={(el) => (listEl = el)} class="mt-3 space-y-2">
          <For each={props.sessions}>
            {(session) => {
              const bookmarked = () =>
                props.isBookmarked(
                  session.reference.agentName,
                  session.reference.sessionId,
                  session.reference.sourceNodeId,
                );
              return (
                <li>
                  <div class="flex items-start gap-2 rounded-sm border border-transparent px-2 py-1.5 motion-hover hover:border-[var(--console-border)] hover:bg-[var(--console-surface-muted)]">
                    <Link to={sessionRoutePath(session.reference)} class="min-w-0 flex-1">
                      <p class="line-clamp-1 text-sm text-[var(--console-text)]">
                        {getSessionDisplayTitle(session)}
                      </p>
                      <p class="console-mono mt-0.5 text-[11px] text-[var(--console-muted)]">
                        /{formatSessionReference(session.reference)} ·{" "}
                        {formatRelativeTime(session.time_updated || session.time_created)}
                      </p>
                      <SmartTagChips tags={session.smart_tags} class="mt-1.5" />
                    </Link>
                    <BookmarkButton
                      active={bookmarked()}
                      onToggle={() => props.onToggleBookmark(session)}
                    />
                  </div>
                </li>
              );
            }}
          </For>
        </ul>
        <Show when={remaining() > 0 && props.onShowMore}>
          <div class="mt-3 flex justify-center border-t border-[var(--console-border)] pt-3">
            <button
              type="button"
              onClick={(event) => {
                const onShowMore = props.onShowMore;
                if (!onShowMore) return;
                if (event.detail !== 0) {
                  onShowMore();
                  return;
                }
                const focusIndex = props.sessions.length;
                onShowMore();
                flush();
                listEl?.children[focusIndex]?.querySelector("a")?.focus();
              }}
              class={BUTTON_OUTLINE_CLASS}
            >
              {t("Show more ({0} remaining)", [remaining()])}
            </button>
          </div>
        </Show>
      </Panel>
    </Show>
  );
}

function RecentSessions(props: {
  sessions: IndexedSession[];
  isBookmarked: (agentKey: string, sessionId: string, sourceNodeId?: string) => boolean;
  onToggleBookmark: (session: IndexedSession) => void;
}): JSX.Element {
  return (
    <SessionListPanel
      title={t("Recent Sessions")}
      sessions={props.sessions}
      isBookmarked={props.isBookmarked}
      onToggleBookmark={props.onToggleBookmark}
    />
  );
}

export function DetailLanding(props: DetailLandingProps): JSX.Element {
  const [agentPage, setAgentPage] = createSignal<{ agentKey?: string; count: number }>(() => ({
    agentKey: props.activeAgentKey,
    count: AGENT_SESSION_PAGE_SIZE,
  }));

  const visibleAgentSessionCount = () =>
    agentPage().agentKey === props.activeAgentKey ? agentPage().count : AGENT_SESSION_PAGE_SIZE;

  const summary = createMemo(() => {
    const sortedSessions = props.sessions.toSorted(
      (a, b) => (b.time_updated || b.time_created || 0) - (a.time_updated || a.time_created || 0),
    );
    let totalMessages = 0;
    let totalTokens = 0;
    let totalCost = 0;
    let hasEstimatedCost = false;
    for (const session of props.sessions) {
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
  });

  const activeAgent = createMemo(() =>
    props.activeAgentKey ? findAgent(props.agentCatalog, props.activeAgentKey) : undefined,
  );

  return (
    <Switch>
      <Match when={props.type === "missing-agent"}>
        <div class="mx-auto max-w-4xl space-y-4">
          <MissingStateHero
            title={t("This agent isn't on the roster.")}
            description={t(
              "The path you requested is valid in shape, but there is no matching agent in the current registry. It may not be connected yet, or its name may not match what the system recognizes.",
            )}
          />
          <DiagnosticItem
            label={t("Requested Path")}
            value={`/${props.attemptedAgentKey || "unknown"}${props.attemptedSessionId ? `/${props.attemptedSessionId}` : ""}`}
          />
          <AgentsPanel agentItems={props.agentItems} />
        </div>
      </Match>

      <Match when={props.type === "missing-session"}>
        <div class="mx-auto max-w-4xl space-y-4">
          <MissingStateHero
            title={t("This session isn't in the index.")}
            description={t(
              "{0} is available, but the session you're looking for does not exist in the current index. The session ID may be incorrect, or the record may never have been part of this dataset.",
              [activeAgent()?.displayName ?? props.activeAgentKey ?? t("Unknown Agent")],
            )}
            iconSrc={activeAgent()?.icon}
            iconColored={activeAgent()?.iconColored}
            iconAlt={activeAgent()?.displayName ?? props.activeAgentKey ?? t("Unknown Agent")}
          />

          <div class="grid gap-3 md:grid-cols-2">
            <div class="rounded-md border border-[var(--console-border)] bg-[var(--console-surface-muted)] p-3">
              <p class="console-eyebrow">{t("Agent")}</p>
              <div class="mt-2 flex items-center gap-2">
                <Show when={activeAgent()?.icon}>
                  {(icon) => (
                    <AgentIcon
                      icon={icon()}
                      iconColored={activeAgent()?.iconColored}
                      alt={activeAgent()?.displayName ?? props.activeAgentKey ?? t("Unknown Agent")}
                      class="size-4 shrink-0 object-contain"
                    />
                  )}
                </Show>
                <p class="console-mono break-all text-sm leading-6 text-[var(--console-text)]">
                  {activeAgent()?.displayName ?? props.activeAgentKey ?? t("Unknown Agent")}
                </p>
              </div>
            </div>
            <DiagnosticItem
              label={t("Session")}
              value={props.attemptedSessionId || "unknown-session"}
            />
          </div>

          <RecentSessions
            sessions={summary().recentSessions}
            isBookmarked={props.isBookmarked}
            onToggleBookmark={props.onToggleBookmark}
          />
        </div>
      </Match>

      <Match when={props.type === "load-failed"}>
        <div class="mx-auto max-w-4xl space-y-4">
          <MissingStateHero
            title={t("We couldn't load this session.")}
            description={t(
              "The session request failed before we could determine whether the record exists. It may still be available once the connection or server recovers.",
            )}
          />

          <div class="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-[var(--console-error-border)] bg-[var(--console-error-bg)]/50 p-3.5">
            <div class="min-w-0 flex-1">
              <p class="text-xs font-medium text-[var(--console-text)]">
                {t("Check that CodeSesh is running, then retry.")}
              </p>
              <Show when={props.loadFailureMessage}>
                {(msg) => (
                  <details class="mt-1.5">
                    <summary class="cursor-pointer text-[11px] font-medium text-[var(--console-muted)] hover:text-[var(--console-text)]">
                      {t("Technical details")}
                    </summary>
                    <p class="console-mono mt-1.5 rounded-[6px] border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 py-1.5 text-[11px] break-words text-[var(--console-text-secondary)]">
                      {msg()}
                    </p>
                  </details>
                )}
              </Show>
            </div>
            <button
              type="button"
              onClick={() => props.onRetry?.()}
              class={`${BUTTON_OUTLINE_CLASS} shrink-0`}
            >
              {t("Retry")}
            </button>
          </div>

          <RecentSessions
            sessions={summary().recentSessions}
            isBookmarked={props.isBookmarked}
            onToggleBookmark={props.onToggleBookmark}
          />
        </div>
      </Match>

      <Match when={props.type === "global"}>
        <div class="mx-auto max-w-4xl space-y-4">
          <div class="grid gap-3 md:grid-cols-3">
            <LandingCard label={t("Total Sessions")} value={formatNumber(props.sessions.length)} />
            <LandingCard
              label={t("Total Messages")}
              value={formatNumber(summary().totalMessages)}
            />
            <LandingCard
              label={t("Latest Activity")}
              value={formatRelativeTime(summary().latestUpdatedAt)}
              hint={
                summary().latestUpdatedAt
                  ? new Date(summary().latestUpdatedAt!).toLocaleString(getLocale())
                  : undefined
              }
            />
          </div>

          <AgentsPanel agentItems={props.agentItems} />

          <RecentSessions
            sessions={summary().recentSessions}
            isBookmarked={props.isBookmarked}
            onToggleBookmark={props.onToggleBookmark}
          />
        </div>
      </Match>

      <Match when={props.type === "agent"}>
        <div class="mx-auto max-w-4xl space-y-4">
          <Panel class="p-4">
            <div class="flex items-center gap-3">
              <Show when={activeAgent()?.icon}>
                {(icon) => (
                  <AgentIcon
                    icon={icon()}
                    iconColored={activeAgent()?.iconColored}
                    alt={activeAgent()?.displayName ?? t("Unknown Agent")}
                    class="size-6 object-contain"
                  />
                )}
              </Show>
              <div>
                <h3 class="console-display text-[15px] font-semibold text-[var(--console-text)]">
                  {activeAgent()?.displayName ?? t("Unknown Agent")}
                </h3>
                <p class="console-mono text-xs text-[var(--console-muted)]">
                  {t("Select a session to view details")}
                </p>
              </div>
            </div>
          </Panel>

          <div class="grid gap-3 sm:grid-cols-2 md:grid-cols-4">
            <LandingCard label={t("Sessions")} value={formatNumber(props.sessions.length)} />
            <LandingCard label={t("Messages")} value={formatNumber(summary().totalMessages)} />
            <LandingCard label={t("Tokens")} value={formatNumber(summary().totalTokens)} />
            <LandingCard
              label={t("Total Cost")}
              value={formatMoney(summary().totalCost)}
              hint={formatCostSource(summary().costSource)}
            />
          </div>

          <SessionListPanel
            title={t("Sessions")}
            sessions={summary().sortedSessions.slice(0, visibleAgentSessionCount())}
            totalCount={summary().sortedSessions.length}
            onShowMore={() =>
              setAgentPage({
                agentKey: props.activeAgentKey,
                count: visibleAgentSessionCount() + AGENT_SESSION_PAGE_SIZE,
              })
            }
            isBookmarked={props.isBookmarked}
            onToggleBookmark={props.onToggleBookmark}
          />
        </div>
      </Match>
    </Switch>
  );
}
