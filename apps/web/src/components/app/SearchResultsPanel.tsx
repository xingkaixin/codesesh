import { For, Match, Repeat, Show, Switch, createEffect, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import {
  getSessionReferenceKey,
  type AgentInfo,
  type SearchResult,
  type SourceNode,
} from "@codesesh/contract";
import { useLocale } from "../../hooks/useLocale";
import { useNodes } from "../../hooks/useNodes";
import type { SearchSelectionStore, SearchStateUpdater } from "../../hooks/useSessionSearch";
import { t } from "../../i18n/translate";
import { formatCompact, formatInt, formatRelativeTime, formatUsd } from "../../lib/format";
import { resolveProjectDisplayName } from "../../lib/projects";
import { Link } from "../../lib/router-link";
import { SEARCH_RESULT_LIMIT, searchResultPath } from "../../lib/search";
import { getSessionDisplayTitle } from "../../lib/session-title";
import { cn } from "../../lib/utils";
import { AgentIcon } from "../AgentIcon";
import { SourceBadge, sourceName } from "../nodes/SourceBadge";
import { SmartTagChips } from "../SmartTagChips";
import { Collapsible } from "../ui/collapsible";
import { BUTTON_OUTLINE_CLASS, BUTTON_PRIMARY_CLASS } from "../ui/dialog-styles";
import { EmptyState } from "../ui/empty-state";
import { RefreshCw, XCircle } from "../ui/icons";
import { Kbd } from "../ui/kbd";
import { OverflowTooltip, OverflowTooltipGroup } from "../ui/overflow-tooltip";
import { Panel } from "../ui/panel";
import { PairSticker, QuerySticker, ReplaySticker, ResumeSticker } from "../ui/tactile-icons";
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

const EMPTY_RESULTS: SearchResult[] = [];

function SearchStarterStickers(props: {
  hasMultipleSources: boolean;
  onApplyFilter: (patch: SearchFilterState) => void;
}): JSX.Element {
  const locale = useLocale();
  const [sparkSignal, setSparkSignal] = createSignal(0);
  const triggerClass =
    "group inline-flex flex-col items-center gap-2 rounded-lg px-2 py-1 text-xs font-medium text-[var(--console-text-secondary)] motion-hover hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none";

  return (
    <div
      role="group"
      aria-label={t("Quick filters", [], locale(), SEARCH_MESSAGES)}
      class="mt-2 flex flex-wrap items-start justify-center gap-5 sm:gap-7"
    >
      <button
        type="button"
        data-tactile-trigger=""
        onClick={() => props.onApplyFilter({ tool: "bash" })}
        class={triggerClass}
      >
        <span class="grid h-[64px] w-[84px] place-items-center">
          <ResumeSticker />
        </span>
        <span>{t("Shell runs", [], locale(), SEARCH_MESSAGES)}</span>
      </button>
      <button
        type="button"
        data-tactile-trigger=""
        onClick={() => props.onApplyFilter({ fileKind: "edit" })}
        class={triggerClass}
      >
        <span class="grid h-[64px] w-[84px] place-items-center">
          <ReplaySticker />
        </span>
        <span>{t("File edits", [], locale(), SEARCH_MESSAGES)}</span>
      </button>
      <button
        type="button"
        data-tactile-trigger=""
        onClick={() => props.onApplyFilter({ tag: "bugfix" })}
        class={triggerClass}
      >
        <span class="grid h-[64px] w-[84px] place-items-center">
          <QuerySticker />
        </span>
        <span>{t("Bug fixes", [], locale(), SEARCH_MESSAGES)}</span>
      </button>
      <Show when={props.hasMultipleSources}>
        <button
          type="button"
          data-tactile-trigger=""
          onMouseEnter={() => setSparkSignal((n) => n + 1)}
          onClick={() => {
            setSparkSignal((n) => n + 1);
            props.onApplyFilter({ sourceNodeId: undefined });
          }}
          class={triggerClass}
        >
          <span class="grid h-[64px] w-[84px] place-items-center">
            <PairSticker sparkSignal={sparkSignal()} />
          </span>
          <span>{t("All sources", [], locale(), SEARCH_MESSAGES)}</span>
        </button>
      </Show>
    </div>
  );
}

function SearchResultPreview(props: {
  result: SearchResult;
  query: string;
  agent?: AgentInfo;
  agentLabel: string;
  projectDisplayNames?: ReadonlyMap<string, string>;
  nodes?: SourceNode[];
  onOpenResult?: () => void;
}): JSX.Element {
  const session = () => props.result.session;
  const stats = () => session().stats;
  const title = createMemo(() => getSessionDisplayTitle(session()));
  const tokens = createMemo(
    () => stats().total_tokens ?? stats().total_input_tokens + stats().total_output_tokens,
  );
  const projectLabel = createMemo(
    () =>
      resolveProjectDisplayName(session().project_identity, props.projectDisplayNames) ??
      session().directory,
  );

  return (
    <aside
      aria-label={t("Result preview")}
      class="sticky top-0 hidden flex-col rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-raised)] min-[1280px]:flex"
    >
      <div class="flex min-h-[43px] items-center gap-2 border-b border-[var(--console-border)] px-4">
        <Show when={props.agent?.icon}>
          {(icon) => (
            <AgentIcon
              icon={icon()}
              iconColored={props.agent?.iconColored}
              alt=""
              class="size-3.5 shrink-0 object-contain"
            />
          )}
        </Show>
        <span class="console-mono truncate text-[11px] text-[var(--console-muted)]">
          #{props.result.reference.sessionId.slice(0, 8)} · {props.agentLabel}
        </span>
      </div>
      <div class="flex flex-col gap-3.5 px-4 py-4">
        <h3 class="text-[15px] leading-snug font-semibold break-words text-[var(--console-text)]">
          {title()}
        </h3>
        <Show when={props.result.matchType !== "recent" && props.result.snippet}>
          <div class="flex flex-col gap-1 rounded-lg bg-[var(--console-surface-muted)] px-3 py-2.5">
            <span class="console-mono text-[10.5px] text-[var(--console-muted)]">
              {t(SEARCH_MATCH_LABELS[props.result.matchType])}
            </span>
            <p
              class={cn(
                "line-clamp-6 leading-[1.6] break-words text-[var(--console-text-secondary)]",
                MONO_MATCH_TYPES.has(props.result.matchType)
                  ? "console-mono text-[11px]"
                  : "text-xs",
              )}
            >
              {renderHighlightedSnippet(props.result.snippet, props.result.snippetHighlights)}
            </p>
          </div>
        </Show>
        <dl class="grid grid-cols-2 gap-x-3 gap-y-2.5 rounded-lg bg-[var(--console-surface-muted)] p-3 text-xs">
          <div class="min-w-0">
            <dt class="text-[10.5px] text-[var(--console-muted)]">{t("Updated")}</dt>
            <dd class="console-mono mt-0.5 truncate font-medium text-[var(--console-text)]">
              {formatRelativeTime(session().time_updated ?? session().time_created)}
            </dd>
          </div>
          <div class="min-w-0">
            <dt class="text-[10.5px] text-[var(--console-muted)]">{t("Cost")}</dt>
            <dd class="console-mono mt-0.5 truncate font-medium text-[var(--console-text)]">
              {formatUsd(stats().total_cost)}
            </dd>
          </div>
          <div class="min-w-0">
            <dt class="text-[10.5px] text-[var(--console-muted)]">{t("Messages")}</dt>
            <dd class="console-mono mt-0.5 truncate font-medium text-[var(--console-text)]">
              {formatInt(stats().message_count)}
            </dd>
          </div>
          <div class="min-w-0">
            <dt class="text-[10.5px] text-[var(--console-muted)]">{t("Tokens")}</dt>
            <dd class="console-mono mt-0.5 truncate font-medium text-[var(--console-text)]">
              {formatCompact(tokens())}
            </dd>
          </div>
          <div class="min-w-0">
            <dt class="text-[10.5px] text-[var(--console-muted)]">{t("Project")}</dt>
            <dd
              title={session().directory || projectLabel()}
              class="console-mono mt-0.5 truncate font-medium text-[var(--console-text)]"
            >
              {projectLabel()}
            </dd>
          </div>
          <div class="min-w-0">
            <dt class="text-[10.5px] text-[var(--console-muted)]">{t("Source")}</dt>
            <dd class="mt-0.5 truncate font-medium text-[var(--console-text)]">
              {sourceName(props.result.reference.sourceNodeId ?? "local", props.nodes)}
            </dd>
          </div>
        </dl>
        <SmartTagChips tags={session().smart_tags} limit={3} />
        <Link
          to={searchResultPath(props.result)}
          state={{ searchQuery: props.query }}
          onClick={() => props.onOpenResult?.()}
          class="inline-flex h-9 items-center justify-center gap-2 rounded-lg bg-[var(--brand)] px-3 text-[13px] font-medium text-[var(--brand-fg)] motion-hover hover:bg-[var(--brand-hover)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-surface)] focus-visible:outline-none"
        >
          {t("Open session")}
          <kbd
            aria-hidden="true"
            class="inline-flex h-[18px] items-center rounded-[4px] border border-current/30 bg-current/15 px-[5px] text-[10px] font-semibold"
          >
            Enter
          </kbd>
        </Link>
      </div>
    </aside>
  );
}

export function SearchResultsPanel(props: {
  query: string;
  state: SearchLoadState;
  agentNameMap: ReadonlyMap<string, string>;
  agents: AgentInfo[];
  projects: SearchProjectOption[];
  projectDisplayNames?: ReadonlyMap<string, string>;
  filters: SearchFilterState;
  filtersOpen?: boolean;
  filtersId?: string;
  onChangeFilters: (next: SearchStateUpdater<SearchFilterState>) => void;
  onOpenResult?: () => void;
  onRetry: () => void;
  selectedIndex: number;
  selectionStore?: SearchSelectionStore;
  onSelectIndex?: (index: number) => void;
  scrollResultIntoView?: (result: SearchResult | undefined) => void;
  registerResultRef: (key: string, node: HTMLAnchorElement | null) => void;
  singleKeyShortcutsEnabled?: boolean;
}): JSX.Element {
  const locale = useLocale();
  const nodes = useNodes();
  const activeSelectedIndex = createMemo(() =>
    props.selectionStore ? props.selectionStore.selectedIndex() : props.selectedIndex,
  );
  const results = createMemo(() =>
    props.state.status === "loaded" ? props.state.results : EMPTY_RESULTS,
  );
  const selected = createMemo(() => {
    const list = results();
    if (list.length === 0) return null;
    return list[Math.min(Math.max(activeSelectedIndex(), 0), list.length - 1)] ?? null;
  });
  const agentByKey = createMemo(
    () => new Map(props.agents.map((agent) => [agent.name.toLowerCase(), agent])),
  );
  const hasPreviewColumn = createMemo(
    () =>
      props.state.status === "loading" || (props.state.status === "loaded" && results().length > 0),
  );
  const hasFilters = createMemo(() => Object.values(props.filters).some(Boolean));
  const hasMultipleSources = createMemo(() => (nodes.data?.nodes.length ?? 0) > 1);
  const singleKeyShortcutsEnabled = () => props.singleKeyShortcutsEnabled ?? true;

  createEffect(
    () => ({
      index: activeSelectedIndex(),
      list: results(),
      scrollIntoView: props.scrollResultIntoView,
      store: props.selectionStore,
    }),
    ({ index, list, scrollIntoView, store }) => {
      if (!store || !scrollIntoView) return;
      if (!store.consumeShouldScroll()) return;
      scrollIntoView(list[index]);
    },
  );

  return (
    <div
      class={cn(
        hasPreviewColumn()
          ? "grid items-start gap-6 min-[1280px]:grid-cols-[minmax(0,1fr)_320px]"
          : "flex flex-col gap-3",
      )}
    >
      <div class="flex min-w-0 flex-col gap-3">
        <Collapsible open={props.filtersOpen ?? false}>
          {() => (
            <SearchFilterBar
              id={props.filtersId}
              agents={props.agents}
              projects={props.projects}
              filters={props.filters}
              onChangeFilters={(next) => props.onChangeFilters(next)}
            />
          )}
        </Collapsible>

        <Switch>
          <Match when={props.state.status === "loading"}>
            <div class="flex min-h-5 items-center justify-between gap-3">
              <div aria-hidden="true" class="skeleton-shimmer h-3.5 w-36 rounded-sm" />
            </div>
            <p class="sr-only" aria-live="polite">
              {t("Searching…")}
            </p>
            <Panel class="overflow-hidden">
              <Repeat count={4}>
                {() => (
                  <div
                    data-testid="search-result-skeleton"
                    class="flex gap-3.5 border-b border-[var(--console-border)] px-[18px] py-3.5 last:border-b-0"
                  >
                    <div class="skeleton-shimmer size-7 shrink-0 rounded-lg" />
                    <div class="flex min-w-0 flex-1 flex-col gap-2">
                      <div class="skeleton-shimmer h-3.5 w-2/5 rounded-sm" />
                      <div class="skeleton-shimmer h-3 w-full rounded-sm" />
                      <div class="skeleton-shimmer h-3 w-1/3 rounded-sm" />
                    </div>
                  </div>
                )}
              </Repeat>
            </Panel>
          </Match>

          <Match when={props.state.status === "failed" ? props.state : null}>
            {(failedState) => (
              <EmptyState
                aria-live="polite"
                tone="error"
                icon={<XCircle class="size-4" />}
                title={t("Search Failed")}
                technicalDetail={failedState().error}
              >
                <p class="max-w-sm leading-5">
                  {t(
                    "The search request did not complete. Try again or check the server connection.",
                  )}
                </p>
                <button
                  type="button"
                  onClick={() => props.onRetry()}
                  class={`${BUTTON_PRIMARY_CLASS} mt-1.5`}
                >
                  <RefreshCw aria-hidden="true" class="size-3.5" />
                  {t("Retry Search")}
                </button>
              </EmptyState>
            )}
          </Match>

          <Match when={results().length === 0}>
            <EmptyState title={props.query ? t("No matches") : t("No recent sessions")}>
              <Show when={props.query}>
                <p class="console-mono">
                  {t("Query:")} {props.query}
                </p>
              </Show>
              <p class="leading-5">
                {t(
                  "Try another query, adjust filters, or change the time range above.",
                  [],
                  locale(),
                  SEARCH_MESSAGES,
                )}
              </p>
              <SearchStarterStickers
                hasMultipleSources={hasMultipleSources()}
                onApplyFilter={(patch) =>
                  props.onChangeFilters((current) => ({ ...current, ...patch }))
                }
              />
              <Show when={hasFilters()}>
                <button
                  type="button"
                  onClick={() => props.onChangeFilters({})}
                  class={`${BUTTON_OUTLINE_CLASS} mt-1.5`}
                >
                  {t("Clear")}
                </button>
              </Show>
            </EmptyState>
          </Match>

          <Match when={selected()}>
            <div class="flex min-h-5 flex-wrap items-center justify-between gap-3 text-xs">
              <span class="font-medium text-[var(--console-text)] tabular-nums">
                {props.query
                  ? t('{0} matches for "{1}"', [results().length, props.query])
                  : t("{0} sessions", [results().length])}
              </span>
              <span class="pointer-fine-only items-center gap-1.5 text-[var(--console-muted)]">
                <Show when={singleKeyShortcutsEnabled()}>
                  <Kbd>J</Kbd>
                  <Kbd>K</Kbd> {t("Move")}{" "}
                </Show>
                <Kbd>Enter</Kbd> {t("Open")}
              </span>
            </div>
            <Show when={results().length === SEARCH_RESULT_LIMIT}>
              <p role="status" class="text-xs leading-5 text-[var(--console-muted)]">
                {t(
                  "Showing the first {0} sessions. Narrow your query or filters to find a specific session.",
                  [SEARCH_RESULT_LIMIT],
                  locale(),
                  SEARCH_MESSAGES,
                )}
              </p>
            </Show>
            <OverflowTooltipGroup>
              <Panel
                aria-label={t("Search results")}
                class="overflow-hidden [&>a+a]:relative [&>a+a]:before:pointer-events-none [&>a+a]:before:absolute [&>a+a]:before:top-0 [&>a+a]:before:right-0 [&>a+a]:before:left-[44px] [&>a+a]:before:h-px [&>a+a]:before:bg-[var(--console-border)] [&>a[data-selected=true]+a]:before:left-0 [&>a[data-selected=true]]:before:left-0"
              >
                <For each={results()} keyed={(result) => getSessionReferenceKey(result.reference)}>
                  {(result, index) => {
                    let linkEl: HTMLAnchorElement | undefined;
                    createEffect(
                      () => ({
                        key: getSessionReferenceKey(result().reference),
                        register: props.registerResultRef,
                      }),
                      ({ key, register }) => {
                        if (!linkEl) return;
                        register(key, linkEl);
                        return () => register(key, null);
                      },
                    );

                    const agentKey = () => result().reference.agentName.toLowerCase();
                    const agentLabel = () =>
                      props.agentNameMap.get(agentKey()) ?? result().reference.agentName;
                    const agent = () => agentByKey().get(agentKey());
                    const isSelected = () => index() === activeSelectedIndex();
                    const isUnmountedChild = () =>
                      Boolean(result().session.parent_reference) && !result().parent;
                    const snippet = () =>
                      result().snippet || getSessionDisplayTitle(result().session);
                    const projectLabel = () =>
                      resolveProjectDisplayName(
                        result().session.project_identity,
                        props.projectDisplayNames,
                      ) ?? result().session.directory;

                    return (
                      <Link
                        ref={(node) => {
                          linkEl = node;
                        }}
                        to={searchResultPath(result())}
                        state={{ searchQuery: props.query }}
                        onClick={() => props.onOpenResult?.()}
                        onPointerEnter={(event) => {
                          if (event.pointerType === "mouse") props.onSelectIndex?.(index());
                        }}
                        onFocus={() => props.onSelectIndex?.(index())}
                        data-selected={isSelected() ? "true" : undefined}
                        class={cn(
                          "flex gap-2.5 px-[18px] py-3.5 motion-hover focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none focus-visible:ring-inset",
                          isSelected()
                            ? "bg-[var(--brand-soft)] shadow-[inset_2px_0_0_var(--brand)]"
                            : "hover:bg-[var(--console-surface-muted)]",
                        )}
                      >
                        <span class="mt-0.5 inline-flex size-4 shrink-0 items-center justify-center">
                          <Show when={agent()?.icon}>
                            {(icon) => (
                              <AgentIcon
                                icon={icon()}
                                iconColored={agent()?.iconColored}
                                alt=""
                                class="size-4 object-contain"
                              />
                            )}
                          </Show>
                        </span>
                        <div class="flex min-w-0 flex-1 flex-col gap-1.5">
                          <div class="flex min-w-0 items-baseline justify-between gap-3">
                            <div class="flex min-w-0 flex-1 items-baseline gap-1.5 text-[13px] leading-[1.4] font-semibold text-[var(--console-text)]">
                              <Show when={result().parent}>
                                {(parent) => (
                                  <>
                                    <span class="max-w-[40%] shrink-0 truncate font-normal text-[var(--console-muted)]">
                                      {parent().title}
                                    </span>
                                    <span
                                      aria-hidden="true"
                                      class="shrink-0 font-normal text-[var(--console-muted)]"
                                    >
                                      ›
                                    </span>
                                  </>
                                )}
                              </Show>
                              <h2 class="min-w-0 break-words [overflow-wrap:anywhere]">
                                {getSessionDisplayTitle(result().session)}
                              </h2>
                            </div>
                            <span class="console-mono shrink-0 text-[11px] text-[var(--console-muted)]">
                              {formatRelativeTime(
                                result().session.time_updated ?? result().session.time_created,
                              )}
                            </span>
                          </div>
                          <p
                            class={cn(
                              "line-clamp-2 leading-[1.6] break-words text-[var(--console-text-secondary)] [overflow-wrap:anywhere]",
                              result().snippet && MONO_MATCH_TYPES.has(result().matchType)
                                ? "console-mono text-[11.5px]"
                                : "text-xs",
                            )}
                          >
                            {renderHighlightedSnippet(
                              snippet(),
                              result().snippet ? result().snippetHighlights : [],
                            )}
                          </p>
                          <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1.5 text-[11px] text-[var(--console-muted)]">
                            <div class="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-1">
                              <span>{agentLabel()}</span>
                              <span aria-hidden="true">·</span>
                              <OverflowTooltip
                                text={result().session.directory}
                                always={Boolean(
                                  result().session.directory &&
                                  projectLabel() !== result().session.directory,
                                )}
                                class="max-w-full"
                              >
                                <span class="console-mono block max-w-full truncate">
                                  {projectLabel()}
                                </span>
                              </OverflowTooltip>
                              <span aria-hidden="true">·</span>
                              <span>{t(SEARCH_MATCH_LABELS[result().matchType])}</span>
                              <Show when={isUnmountedChild()}>
                                <span class="inline-flex h-5 items-center rounded-full border border-[var(--console-border-strong)] px-2">
                                  {t("Unmounted")}
                                </span>
                              </Show>
                              <Show
                                when={
                                  result().reference.sourceNodeId &&
                                  result().reference.sourceNodeId !== "local"
                                }
                              >
                                <SourceBadge
                                  sourceNodeId={result().reference.sourceNodeId!}
                                  nodes={nodes.data?.nodes}
                                />
                              </Show>
                            </div>
                            <SmartTagChips
                              tags={result().session.smart_tags}
                              limit={2}
                              class="ml-auto"
                            />
                          </div>
                        </div>
                      </Link>
                    );
                  }}
                </For>
              </Panel>
            </OverflowTooltipGroup>
          </Match>
        </Switch>
      </div>

      <Show when={props.state.status === "loading"}>
        <aside aria-hidden="true" class="hidden min-[1280px]:block">
          <Panel class="space-y-3 p-4">
            <div class="skeleton-shimmer h-3 w-24 rounded-sm" />
            <div class="skeleton-shimmer h-4 w-4/5 rounded-sm" />
            <div class="skeleton-shimmer h-3 w-2/3 rounded-sm" />
            <div class="skeleton-shimmer h-28 w-full rounded-sm" />
          </Panel>
        </aside>
      </Show>

      <Show when={props.state.status === "loaded" ? selected() : null}>
        {(sel) => (
          <SearchResultPreview
            result={sel()}
            query={props.query}
            agent={agentByKey().get(sel().reference.agentName.toLowerCase())}
            agentLabel={
              props.agentNameMap.get(sel().reference.agentName.toLowerCase()) ??
              sel().reference.agentName
            }
            projectDisplayNames={props.projectDisplayNames}
            nodes={nodes.data?.nodes}
            onOpenResult={props.onOpenResult}
          />
        )}
      </Show>
    </div>
  );
}
