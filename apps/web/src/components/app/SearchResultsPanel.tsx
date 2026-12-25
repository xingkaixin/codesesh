import {
  getSessionReferenceKey,
  type AgentInfo,
  type SearchResult,
  type SourceNode,
} from "@codesesh/contract";
import { useNodes } from "../../hooks/useNodes";
import type { SearchSelectionStore } from "../../hooks/useSessionSearch";
import { SourceBadge, sourceName } from "../nodes/SourceBadge";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import {
  useEffect,
  useState,
  useSyncExternalStore,
  type Dispatch,
  type SetStateAction,
} from "react";
import { Link } from "react-router-dom";
import { formatCompact, formatInt, formatRelativeTime, formatUsd } from "../../lib/format";
import { resolveProjectDisplayName } from "../../lib/projects";
import { SEARCH_RESULT_LIMIT, searchResultPath } from "../../lib/search";
import { getSessionDisplayTitle } from "../../lib/session-title";
import { AgentIcon } from "../AgentIcon";
import { SmartTagChips } from "../SmartTagChips";
import { cn } from "../../lib/utils";
import { BUTTON_OUTLINE_CLASS, BUTTON_PRIMARY_CLASS } from "../ui/dialog-styles";
import { Collapsible } from "../ui/collapsible";
import { EmptyState } from "../ui/empty-state";
import { RefreshCw, XCircle } from "../ui/icons";
import { PairSticker, QuerySticker, ReplaySticker, ResumeSticker } from "../ui/tactile-icons";
import { Kbd } from "../ui/kbd";
import { Panel } from "../ui/panel";
import { OverflowTooltip, OverflowTooltipGroup } from "../ui/overflow-tooltip";
import { SearchFilterBar } from "./SearchFilterBar";
import { MONO_MATCH_TYPES, SEARCH_MATCH_LABELS, renderHighlightedSnippet } from "./SearchMatch";
import type { SearchFilterState, SearchLoadState, SearchProjectOption } from "./types";

const SEARCH_MESSAGES = {
  "Showing the first {0} sessions. Narrow your query or filters to find a specific session.": [
    "已展示前 {0} 个会话。请细化关键词或筛选条件，查找目标会话。",
    "先頭の {0} セッションを表示しています。特定のセッションを探すには検索語やフィルターを絞り込んでください。",
  ],
  "Try another query, adjust filters, or change the time range above.": [
    "可尝试其他关键词、调整筛选条件，或更改上方的时间范围。",
    "検索語やフィルターを調整するか、上部の期間を変更してください。",
  ],
  "Shell runs": ["终端命令", "シェル実行"],
  "File edits": ["代码编辑", "ファイル編集"],
  "Bug fixes": ["缺陷修复", "バグ修正"],
  "All sources": ["全部来源", "すべてのソース"],
  "Quick filters": ["快捷筛选", "クイックフィルター"],
} as const;

function SearchStarterStickers({
  hasMultipleSources,
  onApplyFilter,
}: {
  hasMultipleSources: boolean;
  onApplyFilter: (patch: SearchFilterState) => void;
}) {
  const locale = useLocale();
  const [sparkSignal, setSparkSignal] = useState(0);
  const triggerClass =
    "group inline-flex flex-col items-center gap-2 rounded-lg px-2 py-1 text-xs font-medium text-[var(--console-text-secondary)] motion-hover hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none";

  return (
    <div
      role="group"
      aria-label={t("Quick filters", [], locale, SEARCH_MESSAGES)}
      className="mt-2 flex flex-wrap items-start justify-center gap-5 sm:gap-7"
    >
      <button
        type="button"
        data-tactile-trigger=""
        onClick={() => onApplyFilter({ tool: "bash" })}
        className={triggerClass}
      >
        <span className="grid h-[64px] w-[84px] place-items-center">
          <ResumeSticker />
        </span>
        <span>{t("Shell runs", [], locale, SEARCH_MESSAGES)}</span>
      </button>
      <button
        type="button"
        data-tactile-trigger=""
        onClick={() => onApplyFilter({ fileKind: "edit" })}
        className={triggerClass}
      >
        <span className="grid h-[64px] w-[84px] place-items-center">
          <ReplaySticker />
        </span>
        <span>{t("File edits", [], locale, SEARCH_MESSAGES)}</span>
      </button>
      <button
        type="button"
        data-tactile-trigger=""
        onClick={() => onApplyFilter({ tag: "bugfix" })}
        className={triggerClass}
      >
        <span className="grid h-[64px] w-[84px] place-items-center">
          <QuerySticker />
        </span>
        <span>{t("Bug fixes", [], locale, SEARCH_MESSAGES)}</span>
      </button>
      {hasMultipleSources ? (
        <button
          type="button"
          data-tactile-trigger=""
          onMouseEnter={() => setSparkSignal((n) => n + 1)}
          onClick={() => {
            setSparkSignal((n) => n + 1);
            onApplyFilter({ sourceNodeId: undefined });
          }}
          className={triggerClass}
        >
          <span className="grid h-[64px] w-[84px] place-items-center">
            <PairSticker sparkSignal={sparkSignal} />
          </span>
          <span>{t("All sources", [], locale, SEARCH_MESSAGES)}</span>
        </button>
      ) : null}
    </div>
  );
}

function SearchResultPreview({
  result,
  query,
  agent,
  agentLabel,
  projectDisplayNames,
  nodes,
  onOpenResult,
}: {
  result: SearchResult;
  query: string;
  agent?: AgentInfo;
  agentLabel: string;
  projectDisplayNames?: ReadonlyMap<string, string>;
  nodes?: SourceNode[];
  onOpenResult?: () => void;
}) {
  const { session } = result;
  const { stats } = session;
  const title = getSessionDisplayTitle(session);
  const tokens = stats.total_tokens ?? stats.total_input_tokens + stats.total_output_tokens;
  const projectLabel =
    resolveProjectDisplayName(session.project_identity, projectDisplayNames) ?? session.directory;

  return (
    <aside
      aria-label={t("Result preview")}
      className="sticky top-0 hidden flex-col rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-raised)] min-[1280px]:flex"
    >
      <div className="flex min-h-[43px] items-center gap-2 border-b border-[var(--console-border)] px-4">
        {agent?.icon ? (
          <AgentIcon
            icon={agent.icon}
            iconColored={agent.iconColored}
            alt=""
            className="size-3.5 shrink-0 object-contain"
          />
        ) : null}
        <span className="console-mono truncate text-[11px] text-[var(--console-muted)]">
          #{result.reference.sessionId.slice(0, 8)} · {agentLabel}
        </span>
      </div>
      <div className="flex flex-col gap-3.5 px-4 py-4">
        <h3 className="text-[15px] leading-snug font-semibold break-words text-[var(--console-text)]">
          {title}
        </h3>
        {result.matchType !== "recent" && result.snippet ? (
          <div className="flex flex-col gap-1 rounded-lg bg-[var(--console-surface-muted)] px-3 py-2.5">
            <span className="console-mono text-[10.5px] text-[var(--console-muted)]">
              {t(SEARCH_MATCH_LABELS[result.matchType])}
            </span>
            <p
              className={cn(
                "line-clamp-6 leading-[1.6] break-words text-[var(--console-text-secondary)]",
                MONO_MATCH_TYPES.has(result.matchType) ? "console-mono text-[11px]" : "text-xs",
              )}
            >
              {renderHighlightedSnippet(result.snippet, result.snippetHighlights)}
            </p>
          </div>
        ) : null}
        <dl className="grid grid-cols-2 gap-x-3 gap-y-2.5 rounded-lg bg-[var(--console-surface-muted)] p-3 text-xs">
          <div className="min-w-0">
            <dt className="text-[10.5px] text-[var(--console-muted)]">{t("Updated")}</dt>
            <dd className="console-mono mt-0.5 truncate font-medium text-[var(--console-text)]">
              {formatRelativeTime(session.time_updated ?? session.time_created)}
            </dd>
          </div>
          <div className="min-w-0">
            <dt className="text-[10.5px] text-[var(--console-muted)]">{t("Cost")}</dt>
            <dd className="console-mono mt-0.5 truncate font-medium text-[var(--console-text)]">
              {formatUsd(stats.total_cost)}
            </dd>
          </div>
          <div className="min-w-0">
            <dt className="text-[10.5px] text-[var(--console-muted)]">{t("Messages")}</dt>
            <dd className="console-mono mt-0.5 truncate font-medium text-[var(--console-text)]">
              {formatInt(stats.message_count)}
            </dd>
          </div>
          <div className="min-w-0">
            <dt className="text-[10.5px] text-[var(--console-muted)]">{t("Tokens")}</dt>
            <dd className="console-mono mt-0.5 truncate font-medium text-[var(--console-text)]">
              {formatCompact(tokens)}
            </dd>
          </div>
          <div className="min-w-0">
            <dt className="text-[10.5px] text-[var(--console-muted)]">{t("Project")}</dt>
            <dd
              title={session.directory || projectLabel}
              className="console-mono mt-0.5 truncate font-medium text-[var(--console-text)]"
            >
              {projectLabel}
            </dd>
          </div>
          <div className="min-w-0">
            <dt className="text-[10.5px] text-[var(--console-muted)]">{t("Source")}</dt>
            <dd className="mt-0.5 truncate font-medium text-[var(--console-text)]">
              {sourceName(result.reference.sourceNodeId ?? "local", nodes)}
            </dd>
          </div>
        </dl>
        <SmartTagChips tags={session.smart_tags} limit={3} />
        <Link
          to={searchResultPath(result)}
          state={{ searchQuery: query }}
          onClick={onOpenResult}
          className="inline-flex h-9 items-center justify-center gap-2 rounded-lg bg-[var(--brand)] px-3 text-[13px] font-medium text-[var(--brand-fg)] motion-hover hover:bg-[var(--brand-hover)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-surface)] focus-visible:outline-none"
        >
          {t("Open session")}
          <kbd
            aria-hidden
            className="inline-flex h-[18px] items-center rounded-[4px] border border-current/30 bg-current/15 px-[5px] text-[10px] font-semibold"
          >
            Enter
          </kbd>
        </Link>
      </div>
    </aside>
  );
}

const NOOP_SUBSCRIBE = () => () => {};
const ZERO_SNAPSHOT = () => 0;
const EMPTY_RESULTS: SearchResult[] = [];

export function SearchResultsPanel({
  query,
  state,
  agentNameMap,
  agents,
  projects,
  projectDisplayNames,
  filters,
  filtersOpen = false,
  filtersId,
  onChangeFilters,
  onOpenResult,
  onRetry,
  selectedIndex,
  selectionStore,
  onSelectIndex,
  scrollResultIntoView,
  registerResultRef,
  singleKeyShortcutsEnabled = true,
}: {
  query: string;
  state: SearchLoadState;
  agentNameMap: ReadonlyMap<string, string>;
  agents: AgentInfo[];
  projects: SearchProjectOption[];
  projectDisplayNames?: ReadonlyMap<string, string>;
  filters: SearchFilterState;
  filtersOpen?: boolean;
  filtersId?: string;
  onChangeFilters: Dispatch<SetStateAction<SearchFilterState>>;
  onOpenResult?: () => void;
  onRetry: () => void;
  selectedIndex: number;
  selectionStore?: SearchSelectionStore;
  onSelectIndex?: (index: number) => void;
  scrollResultIntoView?: (result: SearchResult | undefined) => void;
  registerResultRef: (key: string, node: HTMLAnchorElement | null) => void;
  singleKeyShortcutsEnabled?: boolean;
}) {
  const locale = useLocale();
  const nodes = useNodes();
  const storeSelectedIndex = useSyncExternalStore(
    selectionStore ? selectionStore.subscribe : NOOP_SUBSCRIBE,
    selectionStore ? selectionStore.getSnapshot : ZERO_SNAPSHOT,
    selectionStore ? selectionStore.getSnapshot : ZERO_SNAPSHOT,
  );
  const activeSelectedIndex = selectionStore ? storeSelectedIndex : selectedIndex;

  const results = state.status === "loaded" ? state.results : EMPTY_RESULTS;

  useEffect(() => {
    if (!selectionStore || !scrollResultIntoView) return;
    if (!selectionStore.consumeShouldScroll()) return;
    scrollResultIntoView(results[activeSelectedIndex]);
  }, [activeSelectedIndex, results, scrollResultIntoView, selectionStore]);

  const agentByKey = new Map(agents.map((agent) => [agent.name.toLowerCase(), agent]));
  const filterBar = (
    <Collapsible open={filtersOpen}>
      {() => (
        <SearchFilterBar
          id={filtersId}
          agents={agents}
          projects={projects}
          filters={filters}
          onChangeFilters={onChangeFilters}
        />
      )}
    </Collapsible>
  );

  if (state.status === "loading") {
    return (
      <div className="grid items-start gap-6 min-[1280px]:grid-cols-[minmax(0,1fr)_320px]">
        <div className="flex min-w-0 flex-col gap-3">
          {filterBar}
          <div className="flex min-h-5 items-center justify-between gap-3">
            <div aria-hidden="true" className="skeleton-shimmer h-3.5 w-36 rounded-sm" />
          </div>
          <p className="sr-only" aria-live="polite">
            {t("Searching…")}
          </p>
          <Panel className="overflow-hidden">
            {Array.from({ length: 4 }).map((_, index) => (
              <div
                key={index}
                data-testid="search-result-skeleton"
                className="flex gap-3.5 border-b border-[var(--console-border)] px-[18px] py-3.5 last:border-b-0"
              >
                <div className="skeleton-shimmer size-7 shrink-0 rounded-lg" />
                <div className="flex min-w-0 flex-1 flex-col gap-2">
                  <div className="skeleton-shimmer h-3.5 w-2/5 rounded-sm" />
                  <div className="skeleton-shimmer h-3 w-full rounded-sm" />
                  <div className="skeleton-shimmer h-3 w-1/3 rounded-sm" />
                </div>
              </div>
            ))}
          </Panel>
        </div>
        <aside aria-hidden="true" className="hidden min-[1280px]:block">
          <Panel className="space-y-3 p-4">
            <div className="skeleton-shimmer h-3 w-24 rounded-sm" />
            <div className="skeleton-shimmer h-4 w-4/5 rounded-sm" />
            <div className="skeleton-shimmer h-3 w-2/3 rounded-sm" />
            <div className="skeleton-shimmer h-28 w-full rounded-sm" />
          </Panel>
        </aside>
      </div>
    );
  }

  if (state.status === "failed") {
    return (
      <div className="flex flex-col gap-3">
        {filterBar}
        <EmptyState
          aria-live="polite"
          tone="error"
          icon={<XCircle className="size-4" />}
          title={t("Search Failed")}
          technicalDetail={state.error}
        >
          <p className="max-w-sm leading-5">
            {t("The search request did not complete. Try again or check the server connection.")}
          </p>
          <button type="button" onClick={onRetry} className={`${BUTTON_PRIMARY_CLASS} mt-1.5`}>
            <RefreshCw aria-hidden="true" className="size-3.5" />
            {t("Retry Search")}
          </button>
        </EmptyState>
      </div>
    );
  }

  if (results.length === 0) {
    const hasFilters = Object.values(filters).some(Boolean);
    const hasMultipleSources = (nodes.data?.nodes.length ?? 0) > 1;
    return (
      <div className="flex flex-col gap-3">
        {filterBar}
        <EmptyState title={query ? t("No matches") : t("No recent sessions")}>
          {query ? (
            <p className="console-mono">
              {t("Query:")} {query}
            </p>
          ) : null}
          <p className="leading-5">
            {t(
              "Try another query, adjust filters, or change the time range above.",
              [],
              locale,
              SEARCH_MESSAGES,
            )}
          </p>
          <SearchStarterStickers
            hasMultipleSources={hasMultipleSources}
            onApplyFilter={(patch) => onChangeFilters((current) => ({ ...current, ...patch }))}
          />
          {hasFilters ? (
            <button
              type="button"
              onClick={() => onChangeFilters({})}
              className={`${BUTTON_OUTLINE_CLASS} mt-1.5`}
            >
              {t("Clear")}
            </button>
          ) : null}
        </EmptyState>
      </div>
    );
  }

  const selected = results[Math.min(Math.max(activeSelectedIndex, 0), results.length - 1)]!;
  const selectedAgentKey = selected.reference.agentName.toLowerCase();

  return (
    <div className="grid items-start gap-6 min-[1280px]:grid-cols-[minmax(0,1fr)_320px]">
      <div className="flex min-w-0 flex-col gap-3">
        {filterBar}
        <div className="flex min-h-5 flex-wrap items-center justify-between gap-3 text-xs">
          <span className="font-medium text-[var(--console-text)] tabular-nums">
            {query
              ? t('{0} matches for "{1}"', [results.length, query])
              : t("{0} sessions", [results.length])}
          </span>
          <span className="pointer-fine-only items-center gap-1.5 text-[var(--console-muted)]">
            {singleKeyShortcutsEnabled ? (
              <>
                <Kbd>J</Kbd>
                <Kbd>K</Kbd> {t("Move")}{" "}
              </>
            ) : null}
            <Kbd>Enter</Kbd> {t("Open")}
          </span>
        </div>
        {results.length === SEARCH_RESULT_LIMIT ? (
          <p role="status" className="text-xs leading-5 text-[var(--console-muted)]">
            {t(
              "Showing the first {0} sessions. Narrow your query or filters to find a specific session.",
              [SEARCH_RESULT_LIMIT],
              locale,
              SEARCH_MESSAGES,
            )}
          </p>
        ) : null}
        <OverflowTooltipGroup>
          <Panel
            aria-label={t("Search results")}
            className="overflow-hidden [&>a+a]:relative [&>a+a]:before:pointer-events-none [&>a+a]:before:absolute [&>a+a]:before:top-0 [&>a+a]:before:right-0 [&>a+a]:before:left-[44px] [&>a+a]:before:h-px [&>a+a]:before:bg-[var(--console-border)] [&>a[data-selected=true]+a]:before:left-0 [&>a[data-selected=true]]:before:left-0"
          >
            {results.map((result, index) => {
              const agentKey = result.reference.agentName.toLowerCase();
              const agentLabel = agentNameMap.get(agentKey) ?? result.reference.agentName;
              const agent = agentByKey.get(agentKey);
              const resultKey = getSessionReferenceKey(result.reference);
              const isSelected = index === activeSelectedIndex;
              const isUnmountedChild = Boolean(result.session.parent_reference) && !result.parent;
              const snippet = result.snippet || getSessionDisplayTitle(result.session);
              const projectLabel =
                resolveProjectDisplayName(result.session.project_identity, projectDisplayNames) ??
                result.session.directory;

              return (
                <Link
                  key={resultKey}
                  ref={(node) => registerResultRef(resultKey, node)}
                  to={searchResultPath(result)}
                  state={{ searchQuery: query }}
                  onClick={onOpenResult}
                  onPointerEnter={(event) => {
                    if (event.pointerType === "mouse") onSelectIndex?.(index);
                  }}
                  onFocus={() => onSelectIndex?.(index)}
                  data-selected={isSelected ? "true" : undefined}
                  className={cn(
                    "flex gap-2.5 px-[18px] py-3.5 motion-hover focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none focus-visible:ring-inset",
                    isSelected
                      ? "bg-[var(--brand-soft)] shadow-[inset_2px_0_0_var(--brand)]"
                      : "hover:bg-[var(--console-surface-muted)]",
                  )}
                >
                  <span className="mt-0.5 inline-flex size-4 shrink-0 items-center justify-center">
                    {agent?.icon ? (
                      <AgentIcon
                        icon={agent.icon}
                        iconColored={agent.iconColored}
                        alt=""
                        className="size-4 object-contain"
                      />
                    ) : null}
                  </span>
                  <div className="flex min-w-0 flex-1 flex-col gap-1.5">
                    <div className="flex min-w-0 items-baseline justify-between gap-3">
                      <div className="flex min-w-0 flex-1 items-baseline gap-1.5 text-[13px] leading-[1.4] font-semibold text-[var(--console-text)]">
                        {result.parent ? (
                          <>
                            <span className="max-w-[40%] shrink-0 truncate font-normal text-[var(--console-muted)]">
                              {result.parent.title}
                            </span>
                            <span
                              aria-hidden="true"
                              className="shrink-0 font-normal text-[var(--console-muted)]"
                            >
                              ›
                            </span>
                          </>
                        ) : null}
                        <h2 className="min-w-0 break-words [overflow-wrap:anywhere]">
                          {getSessionDisplayTitle(result.session)}
                        </h2>
                      </div>
                      <span className="console-mono shrink-0 text-[11px] text-[var(--console-muted)]">
                        {formatRelativeTime(
                          result.session.time_updated ?? result.session.time_created,
                        )}
                      </span>
                    </div>
                    <p
                      className={cn(
                        "line-clamp-2 leading-[1.6] break-words text-[var(--console-text-secondary)] [overflow-wrap:anywhere]",
                        result.snippet && MONO_MATCH_TYPES.has(result.matchType)
                          ? "console-mono text-[11.5px]"
                          : "text-xs",
                      )}
                    >
                      {renderHighlightedSnippet(
                        snippet,
                        result.snippet ? result.snippetHighlights : [],
                      )}
                    </p>
                    <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1.5 text-[11px] text-[var(--console-muted)]">
                      <div className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-1">
                        <span>{agentLabel}</span>
                        <span aria-hidden="true">·</span>
                        <OverflowTooltip
                          text={result.session.directory}
                          always={Boolean(
                            result.session.directory && projectLabel !== result.session.directory,
                          )}
                          className="max-w-full"
                        >
                          <span className="console-mono block max-w-full truncate">
                            {projectLabel}
                          </span>
                        </OverflowTooltip>
                        <span aria-hidden="true">·</span>
                        <span>{t(SEARCH_MATCH_LABELS[result.matchType])}</span>
                        {isUnmountedChild ? (
                          <span className="inline-flex h-5 items-center rounded-full border border-[var(--console-border-strong)] px-2">
                            {t("Unmounted")}
                          </span>
                        ) : null}
                        {result.reference.sourceNodeId &&
                        result.reference.sourceNodeId !== "local" ? (
                          <SourceBadge
                            sourceNodeId={result.reference.sourceNodeId}
                            nodes={nodes.data?.nodes}
                          />
                        ) : null}
                      </div>
                      <SmartTagChips
                        tags={result.session.smart_tags}
                        limit={2}
                        className="ml-auto"
                      />
                    </div>
                  </div>
                </Link>
              );
            })}
          </Panel>
        </OverflowTooltipGroup>
      </div>
      <SearchResultPreview
        result={selected}
        query={query}
        agent={agentByKey.get(selectedAgentKey)}
        agentLabel={agentNameMap.get(selectedAgentKey) ?? selected.reference.agentName}
        projectDisplayNames={projectDisplayNames}
        nodes={nodes.data?.nodes}
        onOpenResult={onOpenResult}
      />
    </div>
  );
}
