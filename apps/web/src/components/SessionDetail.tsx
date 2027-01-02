import { Show, createDeferred, createEffect, createMemo, createSignal, untrack } from "solid-js";
import type { JSX } from "@solidjs/web";
import { useLocation } from "@solidjs/router";
import {
  formatSessionReference,
  type SessionDetail as SessionDetailData,
  type SessionHead,
} from "@codesesh/contract";
import type { SessionMessagePaging } from "../hooks/useSessionDetail";
import { useLocale } from "../hooks/useLocale";
import { t } from "../i18n/translate";
import { findAgent, type AgentCatalog } from "../lib/agents";
import { getSessionDetailMessageOffset } from "../lib/api";
import { ChevronDown, ChevronsUpDown, FileText, Search, X } from "./ui/icons";
import { Collapsible } from "./ui/collapsible";
import { StableSwapLabel } from "./ui/stable-button-label";
import { Kbd } from "./ui/kbd";
import { MarkdownContent } from "./MarkdownContent";
import {
  isRenderProfilerEnabled,
  recordRenderProfileEntry,
  RenderProfiler,
} from "./RenderProfiler";
import {
  buildSessionDetailDisplayModel,
  type SessionDetailDisplayModel,
  type SessionDetailSelection,
} from "./session-detail/display-model";
import { SessionFilterAside } from "./session-detail/FilterPanel";
import { SessionFilterChips } from "./session-detail/FilterChips";
import {
  collectCollapsibleKeySet,
  collectMatchedCollapsibleKeys,
  createExpandedItemsRegistry,
  deriveExpandedSummaryFromKeys,
  ExpandedItemsProvider,
  useExpandedItemsSnapshot,
  type ExpandedItemsRegistry,
} from "./session-detail/ExpandedItemsRegistry";
import {
  deriveHiddenCount,
  deriveHiddenTools,
  deriveSelectedFilters,
} from "./session-detail/filter-state";
import { HiddenToolsFooter } from "./session-detail/HiddenToolsFooter";
import { useSessionFilters } from "./session-detail/useSessionFilters";
import {
  MessageList,
  type MessageListHandle,
  VIRTUALIZED_MESSAGE_THRESHOLD,
} from "./session-detail/MessageList";
import {
  DeferredInteractiveReceipt,
  SessionDetailAuxControls,
  SessionDetailAuxOverlay,
} from "./session-detail/SessionDetailAux";
import { SessionMessageTimeline } from "./session-detail/SessionMessageTimeline";
import { SessionMarkdownActions } from "./session-detail/SessionMarkdownActions";
import { MessagePagingControls } from "./session-detail/MessagePagingControls";
import { SessionFindBar } from "./session-detail/SessionFindBar";
import {
  selectAutoExpandCollapsibleKeys,
  type LoadedSessionFindMatch,
} from "./session-detail/session-find";
import type { FilteredSessionMessage } from "./session-detail/toc";
import { useSessionFind, useSessionFindState } from "./session-detail/useSessionFind";
import { SessionStats } from "./session-detail/SessionStats";
import { SessionSubSessions } from "./session-detail/SessionSubSessions";
import { useMobileSessionDock } from "./app/MobileSessionDockContext";
import { useRegisterMainScrollTrack } from "./app/MainScrollTrackContext";
import {
  SessionMobileDockBridge,
  type SessionMobileFindBinding,
} from "./session-detail/SessionMobileDock";
import { SessionScrollTrackOverlay } from "./session-detail/SessionScrollTrackOverlay";
import type { ScrollTrackOverlayContext } from "./ui/scroll-area";
import {
  findScrollParent,
  isWindowScrollParent,
  resolveReducedMotionScrollBehavior,
  type SessionAnchorScrollBehavior,
} from "./session-detail/scroll-behavior";
import {
  createTimelineAnchorRegistry,
  type TimelineAnchorRegistry,
} from "./session-detail/TimelineAnchorRegistry";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

interface SessionDetailProps {
  session: SessionDetailData;
  agentCatalog: AgentCatalog;
  highlightQuery?: string;
  onClearHighlight?: () => void;
  targetMessageIndex?: number;
  messagePaging?: SessionMessagePaging;
  childSessions?: SessionHead[];
  singleKeyShortcutsEnabled?: boolean;
}

const EMPTY_CHILD_SESSIONS: SessionHead[] = [];
const EMPTY_EXCLUDED_FILTERS: ReadonlySet<string> = new Set();

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

function scrollToSessionAnchor({
  anchorId,
  behavior,
  anchorRegistry,
  prepareAnchor,
  onScrolled,
  isCurrent,
}: {
  anchorId: string;
  behavior: SessionAnchorScrollBehavior;
  anchorRegistry: TimelineAnchorRegistry;
  prepareAnchor?: () => void;
  onScrolled: () => void;
  isCurrent: () => boolean;
}) {
  if (typeof document === "undefined") return;
  const scrollBehavior = resolveReducedMotionScrollBehavior(
    behavior,
    window.matchMedia("(prefers-reduced-motion: reduce)").matches,
  );
  let element = anchorRegistry.get(anchorId);
  if (!element && prepareAnchor) {
    prepareAnchor();
    let attempts = 0;
    const retryScroll = () => {
      if (!isCurrent()) return;
      element = anchorRegistry.get(anchorId);
      if (element) {
        element.scrollIntoView({ behavior: scrollBehavior, block: "center" });
        if (scrollBehavior === "auto") onScrolled();
        return;
      }
      attempts += 1;
      if (attempts < 8) requestAnimationFrame(retryScroll);
    };
    requestAnimationFrame(retryScroll);
    return;
  }
  if (!element) return;
  element.scrollIntoView({ behavior: scrollBehavior, block: "center" });
  if (scrollBehavior === "auto") onScrolled();
}

function measureSessionDetailWork<T>(id: string, compute: () => T): T {
  if (!isRenderProfilerEnabled()) return compute();

  const startedAt = performance.now();
  const value = compute();
  const endedAt = performance.now();
  recordRenderProfileEntry({
    id,
    source: "custom-timing",
    phase: "measure",
    actualDuration: Math.round((endedAt - startedAt) * 100) / 100,
    baseDuration: 0,
    startTime: startedAt,
    commitTime: endedAt,
  });
  return value;
}

function SessionExpandCollapseButton(props: {
  registry: ExpandedItemsRegistry;
  messages: FilteredSessionMessage[];
  agent: string;
  directory: string;
}): JSX.Element {
  const expandedSnapshot = useExpandedItemsSnapshot(() => props.registry);
  const collapsibleKeySet = createMemo(() =>
    collectCollapsibleKeySet(props.messages, props.agent, props.directory),
  );
  const summary = createMemo(
    () => deriveExpandedSummaryFromKeys(collapsibleKeySet(), expandedSnapshot()),
    {
      equals: (prev, next) =>
        prev.hasCollapsible === next.hasCollapsible && prev.allExpanded === next.allExpanded,
    },
  );

  return (
    <Show when={summary().hasCollapsible}>
      <button
        type="button"
        aria-pressed={summary().allExpanded ? "true" : "false"}
        title={summary().allExpanded ? t("Collapse all") : t("Expand all")}
        onClick={() => {
          if (summary().allExpanded) props.registry.collapseAll();
          else props.registry.expandAll();
        }}
        class="motion-hover inline-flex h-7 items-center gap-1.5 rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 text-xs font-medium text-[var(--console-text-secondary)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none @max-[380px]/session-actions:px-2"
      >
        <ChevronsUpDown class="size-3.5 shrink-0 text-[var(--console-muted)]" />
        <span class="@max-[380px]/session-actions:sr-only">
          <StableSwapLabel
            active={summary().allExpanded}
            activeLabel={t("Collapse all")}
            inactiveLabel={t("Expand all")}
          />
        </span>
      </button>
    </Show>
  );
}

// ---------------------------------------------------------------------------
// SessionDetail (main export)
// ---------------------------------------------------------------------------

export function SessionDetailRoute(props: SessionDetailProps): JSX.Element {
  const location = useLocation();
  const targetMessageIndex = createMemo(() =>
    /^#message-\d+$/.test(location.hash)
      ? Number(location.hash.slice("#message-".length))
      : undefined,
  );
  return <SessionDetail {...props} targetMessageIndex={targetMessageIndex()} />;
}

export function SessionDetail(props: SessionDetailProps): JSX.Element {
  const locale = useLocale();
  const childSessions = () => props.childSessions ?? EMPTY_CHILD_SESSIONS;
  const singleKeyShortcutsEnabled = () => props.singleKeyShortcutsEnabled ?? true;
  const targetMessageIndex = createMemo(() => props.targetMessageIndex);

  const sessionAgentKey = createMemo(() => props.session.reference.agentName);
  const sessionMessages = createMemo(() => props.session.messages);
  const sessionFileActivity = createMemo(() => props.session.file_activity);
  const sessionAgent = createMemo(() => findAgent(props.agentCatalog, sessionAgentKey()));
  const messageOffset = createMemo(() => getSessionDetailMessageOffset(props.session));
  const displayModel = createMemo<SessionDetailDisplayModel>((previous) => {
    void locale();
    return measureSessionDetailWork("SessionDetail:buildDisplayModel", () =>
      buildSessionDetailDisplayModel({
        messages: sessionMessages(),
        agentName: sessionAgentKey(),
        fileActivity: sessionFileActivity(),
        messageOffset: messageOffset(),
        previous,
      }),
    );
  });
  const messageModels = () => displayModel().messages;
  const toc = () => displayModel().toc;
  const fileChangeSummary = () => displayModel().fileChangeSummary;
  const sessionReference = createMemo(() => formatSessionReference(props.session.reference));
  const filters = useSessionFilters(toc, sessionReference);
  const [openAuxPanel, setOpenAuxPanel] = createSignal<"toc" | "files" | null>(null);
  const [receiptOpen, setReceiptOpen] = createSignal(false);
  const openReceipt = () => setReceiptOpen(true);

  const findState = useSessionFindState(sessionReference);
  const rawHasFindQuery = createMemo(
    () => findState.state.open && Boolean(findState.state.query.trim()),
  );
  const deferredHasFindQuery = createDeferred(() => rawHasFindQuery());
  const searchingAll = createMemo(() => (rawHasFindQuery() ? deferredHasFindQuery() : false));
  const effectiveExcluded = createMemo<ReadonlySet<string>>(
    () => (searchingAll() ? EMPTY_EXCLUDED_FILTERS : filters.state.excluded),
    {
      equals: (prev, next) => prev === next || (prev.size === 0 && next.size === 0),
    },
  );
  const selection = createMemo<SessionDetailSelection>((previous) => {
    void locale();
    const model = displayModel();
    const currentToc = model.toc;
    const excluded = effectiveExcluded();
    return measureSessionDetailWork("SessionDetail:selectDisplayModel", () =>
      model.select(
        excluded.size === 0 ? currentToc.filterIds : deriveSelectedFilters(currentToc, excluded),
        previous,
      ),
    );
  });
  const filteredMessages = () => selection().messages;
  const timelineEntries = () => selection().timelineEntries;
  const visibleUnitCount = () => selection().visibleUnitCount;
  const childSessionById = createMemo(
    () => new Map(childSessions().map((child) => [child.reference.sessionId, child])),
  );
  const anchorRegistry = createTimelineAnchorRegistry();
  const trimmedHighlightQuery = createMemo(() => props.highlightQuery?.trim() ?? "");
  const [dismissedHighlight, setDismissedHighlight] = createSignal<{
    sessionKey: string;
    query: string;
  } | null>(null);
  const effectiveHighlightQuery = createMemo(() => {
    const dismissed = dismissedHighlight();
    return dismissed?.sessionKey === sessionReference() &&
      dismissed.query === trimmedHighlightQuery()
      ? ""
      : trimmedHighlightQuery();
  });
  const handleClearHighlight = () => {
    setDismissedHighlight({
      sessionKey: sessionReference(),
      query: trimmedHighlightQuery(),
    });
    props.onClearHighlight?.();
  };

  const expandedItems = createMemo(() => createExpandedItemsRegistry(sessionReference()));
  let detailEl: HTMLDivElement | null = null;
  const virtualListRef: { current: MessageListHandle | null } = { current: null };
  let scrollRequestId = 0;

  const handleJumpToMessageAnchor = (
    anchorId: string,
    messageIndex: number | undefined,
    behavior: SessionAnchorScrollBehavior,
  ) => {
    const requestId = scrollRequestId + 1;
    scrollRequestId = requestId;
    const listIndex =
      messageIndex == null ? undefined : untrack(() => selection()).resolveListIndex(messageIndex);
    scrollToSessionAnchor({
      anchorId,
      behavior,
      anchorRegistry,
      prepareAnchor:
        listIndex == null ? undefined : () => virtualListRef.current?.scrollToIndex(listIndex),
      onScrolled: () => virtualListRef.current?.captureAnchor(),
      isCurrent: () => scrollRequestId === requestId,
    });
  };
  const handleJumpToFindMatch = (
    match: LoadedSessionFindMatch,
    behavior: SessionAnchorScrollBehavior,
    options?: { skipScroll?: boolean },
  ) => {
    if (options?.skipScroll) return;
    handleJumpToMessageAnchor(match.anchorId, match.displayMessageIndex, behavior);
  };
  const sessionFind = useSessionFind({
    findState,
    session: () => props.session,
    messageOffset,
    sessionReference,
    displayModel,
    filteredMessages,
    effectiveHighlightQuery,
    singleKeyShortcutsEnabled,
    onJumpToLoadedMatch: handleJumpToFindMatch,
  });

  const handleSelectTrackFindMatch = (index: number) => {
    const target = sessionFind.loadedMatches[index];
    const alreadyMounted = target ? Boolean(anchorRegistry.get(target.anchorId)) : false;
    sessionFind.goToMatch(index, { skipScroll: alreadyMounted });
  };
  const handleJumpToTrackTurn = (anchorId: string, displayMessageIndex: number) => {
    handleJumpToMessageAnchor(anchorId, displayMessageIndex, "smooth");
  };
  const renderTrackOverlay = (context: ScrollTrackOverlayContext) => (
    <SessionScrollTrackOverlay
      context={context}
      filteredMessages={filteredMessages()}
      anchorRegistry={anchorRegistry}
      findOpen={sessionFind.open}
      findQuery={sessionFind.trimmedQuery}
      loadedMatches={sessionFind.loadedMatches}
      activeFindIndex={sessionFind.activeIndex}
      unpagedMatchCount={sessionFind.unpagedMatchCount}
      onSelectFindMatch={handleSelectTrackFindMatch}
      onJumpToTurn={handleJumpToTrackTurn}
    />
  );
  useRegisterMainScrollTrack({ renderTrackOverlay });

  const activeHighlightQuery = createMemo(
    () => sessionFind.trimmedQuery || effectiveHighlightQuery(),
  );
  const targetDisplayMessageIndex = createMemo(() => {
    const targetIndex = targetMessageIndex();
    return targetIndex == null
      ? undefined
      : displayModel().resolveSourceMessageAnchor(targetIndex)?.messageIndex;
  });
  const activeTargetDisplayMessageIndex = createMemo(
    () => sessionFind.activeDisplayMessageIndex ?? targetDisplayMessageIndex(),
  );
  const usingFindHighlight = createMemo(() => Boolean(sessionFind.trimmedQuery));
  const matchedCollapsibleKeys = createMemo(() =>
    usingFindHighlight()
      ? selectAutoExpandCollapsibleKeys(
          sessionFind.matchedCollapsibleKeysByMessage,
          activeTargetDisplayMessageIndex(),
          sessionFind.trimmedQuery.length >= 2,
        )
      : collectMatchedCollapsibleKeys(
          filteredMessages(),
          activeHighlightQuery(),
          activeTargetDisplayMessageIndex(),
        ),
  );
  let autoExpanded = { scope: "", keys: new Set<string>() };
  createEffect(
    () => ({
      sessionReference: sessionReference(),
      activeHighlightQuery: activeHighlightQuery(),
      activeTargetDisplayMessageIndex: activeTargetDisplayMessageIndex(),
      matchedCollapsibleKeys: matchedCollapsibleKeys(),
      expandedItems: expandedItems(),
    }),
    ({
      sessionReference: currentSessionReference,
      activeHighlightQuery: currentHighlightQuery,
      activeTargetDisplayMessageIndex: currentTargetIndex,
      matchedCollapsibleKeys: currentMatchedKeys,
      expandedItems: currentExpandedItems,
    }) => {
      const scope = `${currentSessionReference}\0${currentHighlightQuery}\0${currentTargetIndex ?? ""}`;
      if (autoExpanded.scope !== scope) {
        autoExpanded = { scope, keys: new Set() };
      }
      if (currentMatchedKeys.length === 0) return;
      const newlyMatched: string[] = [];
      for (const key of currentMatchedKeys) {
        if (!autoExpanded.keys.has(key)) {
          autoExpanded.keys.add(key);
          newlyMatched.push(key);
        }
      }
      if (newlyMatched.length > 0) {
        currentExpandedItems.expandItems(newlyMatched);
      }
    },
  );
  const handleJumpToAnchor = (anchorId: string, behavior: SessionAnchorScrollBehavior) => {
    handleJumpToMessageAnchor(
      anchorId,
      untrack(() => displayModel()).resolveMessageIndex(anchorId),
      behavior,
    );
  };
  const handleNavigateTimelineEntry = (
    entry: { anchorId: string; messageIndex: number },
    behavior: SessionAnchorScrollBehavior,
  ) => {
    handleJumpToMessageAnchor(entry.anchorId, entry.messageIndex, behavior);
  };

  const mobileDock = useMobileSessionDock();
  const targetMessageLoaded = createMemo(() => {
    const targetIndex = targetMessageIndex();
    const offset = messageOffset();
    return (
      targetIndex != null &&
      targetIndex >= offset &&
      targetIndex < offset + props.session.messages.length
    );
  });
  createEffect(
    () => ({
      sessionReference: sessionReference(),
      targetMessageIndex: targetMessageIndex(),
      targetMessageLoaded: targetMessageLoaded(),
    }),
    ({ targetMessageIndex: currentTargetIndex }) => {
      if (currentTargetIndex == null || mobileDock.isRestoringSavedScroll()) return;
      const target = untrack(() => displayModel()).resolveSourceMessageAnchor(currentTargetIndex);
      if (!target) return;
      let cancelled = false;
      let frame = requestAnimationFrame(async () => {
        const animations =
          detailEl
            ?.getAnimations?.({ subtree: true })
            .filter(
              (animation) =>
                animation.effect instanceof KeyframeEffect &&
                animation.effect.target?.classList.contains("motion-collapsible"),
            ) ?? [];
        if (animations.length)
          await Promise.allSettled(animations.map((animation) => animation.finished));
        if (!cancelled && !mobileDock.isRestoringSavedScroll())
          frame = requestAnimationFrame(() =>
            handleJumpToMessageAnchor(target.anchorId, target.messageIndex, "auto"),
          );
      });
      return () => {
        cancelled = true;
        cancelAnimationFrame(frame);
        scrollRequestId += 1;
      };
    },
  );

  const pendingSourceTarget = createMemo(
    () => sessionFind.pendingSourceMessageIndex ?? targetMessageIndex(),
  );
  const targetMessagePending = createMemo(() => {
    const pending = pendingSourceTarget();
    const offset = messageOffset();
    return (
      pending != null &&
      Number.isSafeInteger(pending) &&
      pending >= 0 &&
      pending < (props.session.message_total ?? 0) &&
      (pending < offset || pending >= offset + props.session.messages.length)
    );
  });
  const loadMore = () => props.messagePaging?.loadMore;
  const loadToTarget = () => props.messagePaging?.loadToTarget;
  const hasMoreAfter = () => props.messagePaging?.hasMoreAfter ?? true;
  const pageLoading = () => props.messagePaging?.loading ?? false;
  const pageFailed = () => props.messagePaging?.failed ?? false;
  const [pagingFooterEl, setPagingFooterEl] = createSignal<HTMLDivElement | null>(null, {
    ownedWrite: true,
  });

  createEffect(
    () => ({
      targetMessagePending: targetMessagePending(),
      pageLoading: pageLoading(),
      pageFailed: pageFailed(),
      pendingSourceTarget: pendingSourceTarget(),
      loadToTarget: loadToTarget(),
      loadMore: loadMore(),
      messageOffset: messageOffset(),
      messageCount: props.session.messages.length,
    }),
    ({
      targetMessagePending: pending,
      pageLoading: loading,
      pageFailed: failed,
      pendingSourceTarget: target,
      loadToTarget: loadTarget,
      loadMore: loadNext,
    }) => {
      if (!pending || loading || failed || target == null) return;
      if (loadTarget) loadTarget(target);
      else loadNext?.();
    },
  );

  createEffect(
    () => ({
      footer: pagingFooterEl(),
      hasMoreAfter: hasMoreAfter(),
      loadMore: loadMore(),
      pageLoading: pageLoading(),
      pageFailed: pageFailed(),
      targetMessagePending: targetMessagePending(),
      messageCount: props.session.messages.length,
      sessionReference: sessionReference(),
    }),
    ({
      footer,
      hasMoreAfter: moreAfter,
      loadMore: loadNext,
      pageLoading: loading,
      pageFailed: failed,
      targetMessagePending: pending,
    }) => {
      if (!footer || !loadNext || !moreAfter || loading || failed || pending) return;
      const parent = findScrollParent(footer);
      let frame = 0;
      const observer = new IntersectionObserver(
        ([entry]) => {
          if (!entry?.isIntersecting) return;
          observer.disconnect();
          // Let virtual rows mount and establish the reading anchor before extending the list.
          frame = requestAnimationFrame(() => {
            frame = requestAnimationFrame(loadNext);
          });
        },
        { root: isWindowScrollParent(parent) ? null : parent, rootMargin: "0px 0px 240px 0px" },
      );
      observer.observe(footer);
      return () => {
        observer.disconnect();
        cancelAnimationFrame(frame);
      };
    },
  );

  const mobileFind: SessionMobileFindBinding = {
    get open() {
      return sessionFind.open;
    },
    get query() {
      return sessionFind.query;
    },
    get activeIndex() {
      return sessionFind.activeIndex;
    },
    get matchCount() {
      return sessionFind.matchCount;
    },
    get searching() {
      return sessionFind.searching;
    },
    get failed() {
      return sessionFind.failed;
    },
    onRetry: sessionFind.retry,
    onChangeQuery: sessionFind.updateQuery,
    onPrev: sessionFind.goPrev,
    onNext: sessionFind.goNext,
    onOpen: sessionFind.openFind,
    onClose: sessionFind.closeFind,
  };

  const renderPageControls = () => (
    <Show when={props.messagePaging}>
      {(paging) => (
        <Show when={sessionReference()} keyed>
          <MessagePagingControls
            loaded={props.session.messages.length}
            total={props.session.message_total ?? 0}
            paging={paging()}
            searchMatchPending={targetMessagePending()}
            showLoadAll
          />
        </Show>
      )}
    </Show>
  );

  return (
    <Show
      when={messageModels().length > 0}
      fallback={
        <div data-testid="session-detail" class="mx-auto max-w-4xl space-y-4">
          <SessionSubSessions childSessions={childSessions()} />
          <div class="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-6 text-sm text-[var(--console-muted)]">
            {renderPageControls()}
            <div ref={(el) => setPagingFooterEl(el)}>
              {t("This session has no displayable messages.")}
            </div>
          </div>
        </div>
      }
    >
      <div
        ref={(el) => {
          detailEl = el;
        }}
        data-testid="session-detail"
        class="mx-auto w-full max-w-[1440px] space-y-4 px-2 md:px-4"
      >
        <SessionStats
          session={props.session}
          toc={toc()}
          actions={<SessionMarkdownActions session={props.session} />}
        />
        {renderPageControls()}
        <SessionSubSessions childSessions={childSessions()} />
        <SessionSummarySection
          summary={
            typeof props.session.summary_files === "string"
              ? props.session.summary_files
              : undefined
          }
        />
        <div class="grid gap-6 min-[1280px]:grid-cols-[minmax(0,1fr)_300px] min-[1280px]:items-start">
          <SessionDetailAuxControls
            toc={toc()}
            state={filters.state}
            fileChangeSummary={fileChangeSummary()}
            onOpen={(panel) => setOpenAuxPanel(panel)}
          />
          <SessionDetailAuxOverlay
            openPanel={openAuxPanel()}
            toc={toc()}
            state={filters.state}
            actions={filters.actions}
            visibleUnitCount={visibleUnitCount()}
            fileChangeSummary={fileChangeSummary()}
            baseDirectory={props.session.directory}
            onClose={() => setOpenAuxPanel(null)}
            onJumpToAnchor={(anchorId, behavior) => {
              setOpenAuxPanel(null);
              handleJumpToAnchor(anchorId, behavior);
            }}
          />
          <SessionFilterAside
            toc={toc()}
            state={filters.state}
            actions={filters.actions}
            visibleUnitCount={visibleUnitCount()}
            fileChangeSummary={fileChangeSummary()}
            baseDirectory={props.session.directory}
            onJumpToAnchor={handleJumpToAnchor}
          />
          <div class="flex min-w-0 flex-col gap-4 min-[1280px]:col-start-1 min-[1280px]:row-start-1">
            <div class="@container/session-actions flex flex-col gap-2">
              <div class="flex flex-wrap items-center gap-2">
                <SessionFilterChips toc={toc()} state={filters.state} actions={filters.actions} />
                <Show when={effectiveHighlightQuery()}>
                  {(query) => (
                    <span class="inline-flex h-[26px] max-w-full items-center gap-1.5 rounded-full border border-[var(--brand)]/30 bg-[var(--brand-soft)] pr-1 pl-2.5 text-xs text-[var(--brand-ink)]">
                      <Search aria-hidden="true" class="size-3 shrink-0" />
                      <span class="console-mono max-w-[200px] truncate font-medium">{query()}</span>
                      <button
                        type="button"
                        onClick={handleClearHighlight}
                        class="motion-hover inline-flex h-[20px] items-center gap-1 rounded-full px-1.5 text-[11px] font-medium hover:bg-[var(--console-surface)]/60 focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                      >
                        <X aria-hidden="true" class="size-3" />
                        {t("Clear highlights")}
                      </button>
                    </span>
                  )}
                </Show>
                <div class="ml-auto flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    aria-expanded={sessionFind.open ? "true" : "false"}
                    title={t("Find in session")}
                    onClick={() => {
                      if (sessionFind.open) sessionFind.closeFind();
                      else sessionFind.openFind();
                    }}
                    class="motion-hover hidden h-7 items-center gap-1.5 rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 text-xs font-medium text-[var(--console-text-secondary)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none min-[1025px]:inline-flex @max-[380px]/session-actions:px-2"
                  >
                    <Search
                      aria-hidden="true"
                      class="size-3.5 shrink-0 text-[var(--console-muted)]"
                    />
                    <span class="@max-[380px]/session-actions:sr-only">{t("Find in session")}</span>
                    <Show when={singleKeyShortcutsEnabled()}>
                      <span class="hidden sm:inline-flex @max-[460px]/session-actions:hidden">
                        <Kbd>F</Kbd>
                      </span>
                    </Show>
                  </button>
                  <SessionExpandCollapseButton
                    registry={expandedItems()}
                    messages={filteredMessages()}
                    agent={sessionAgentKey()}
                    directory={props.session.directory}
                  />
                </div>
              </div>
            </div>
            <Show when={sessionFind.open || filteredMessages().length > 0}>
              <div
                data-session-sticky-bar=""
                class="sticky top-[calc(46px+env(safe-area-inset-top,0px))] z-20 -mx-2 flex flex-col gap-2 bg-[var(--console-bg)] px-2 py-2 min-[1025px]:top-0"
              >
                <div class="hidden min-[1025px]:block">
                  <Collapsible open={sessionFind.open}>
                    {() => (
                      <SessionFindBar
                        query={sessionFind.query}
                        inputRef={sessionFind.inputRef}
                        activeIndex={sessionFind.activeIndex}
                        matchCount={sessionFind.matchCount}
                        searching={sessionFind.searching}
                        failed={sessionFind.failed}
                        onRetry={sessionFind.retry}
                        onChangeQuery={sessionFind.updateQuery}
                        onPrev={sessionFind.goPrev}
                        onNext={sessionFind.goNext}
                        onClose={sessionFind.closeFind}
                      />
                    )}
                  </Collapsible>
                </div>
                <Show when={filteredMessages().length > 0}>
                  <SessionMessageTimeline
                    entries={timelineEntries()}
                    anchorRegistry={anchorRegistry}
                    onNavigate={handleNavigateTimelineEntry}
                  />
                </Show>
              </div>
            </Show>
            <Show
              when={filteredMessages().length > 0}
              fallback={
                <div class="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-6 text-sm text-[var(--console-muted)]">
                  {t("No messages match the current filters.")}
                </div>
              }
            >
              <ExpandedItemsProvider registry={expandedItems()}>
                <RenderProfiler
                  id="MessageList"
                  detail={{
                    messages: filteredMessages().length,
                    virtualized: filteredMessages().length > VIRTUALIZED_MESSAGE_THRESHOLD,
                  }}
                >
                  <Show when={sessionReference()} keyed>
                    <MessageList
                      messages={filteredMessages()}
                      sessionAgentKey={sessionAgentKey()}
                      agent={sessionAgent()}
                      baseDirectory={props.session.directory}
                      highlightQuery={activeHighlightQuery() || undefined}
                      childSessionById={childSessionById()}
                      apiRef={virtualListRef}
                      anchorRegistry={anchorRegistry}
                      followTail={!props.messagePaging}
                    />
                  </Show>
                </RenderProfiler>
              </ExpandedItemsProvider>
            </Show>
            <Show when={!searchingAll()}>
              <HiddenToolsFooter
                hiddenCount={deriveHiddenCount(toc(), filters.state)}
                hiddenTools={deriveHiddenTools(toc(), filters.state)}
                onShowAll={filters.actions.resetAll}
              />
            </Show>
            <Show when={props.messagePaging}>
              {(paging) => (
                <div
                  ref={(el) => setPagingFooterEl(el)}
                  data-testid="session-message-paging-footer"
                  class="[overflow-anchor:none]"
                >
                  <MessagePagingControls
                    loaded={props.session.messages.length}
                    total={props.session.message_total ?? 0}
                    paging={paging()}
                    searchMatchPending={targetMessagePending()}
                  />
                </div>
              )}
            </Show>
          </div>
        </div>
        <DeferredInteractiveReceipt
          session={props.session}
          messagePaging={props.messagePaging}
          open={receiptOpen()}
          onOpenChange={(nextOpen) => setReceiptOpen(nextOpen)}
        />
        <SessionMobileDockBridge
          toc={toc()}
          state={filters.state}
          actions={filters.actions}
          visibleUnitCount={visibleUnitCount()}
          fileChangeSummary={fileChangeSummary()}
          baseDirectory={props.session.directory}
          onJumpToAnchor={handleJumpToAnchor}
          onOpenReceipt={openReceipt}
          find={mobileFind}
        />
      </div>
    </Show>
  );
}

// ---------------------------------------------------------------------------
// SessionSummarySection
// ---------------------------------------------------------------------------

export function SessionSummarySection(props: {
  summary?: string;
  defaultExpanded?: boolean;
}): JSX.Element {
  const content = createMemo(() => (typeof props.summary === "string" ? props.summary.trim() : ""));
  const [expanded, setExpanded] = createSignal(() => props.defaultExpanded ?? false);

  return (
    <Show when={content()}>
      {(text) => (
        <section class="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-raised)]">
          <button
            type="button"
            aria-expanded={expanded() ? "true" : "false"}
            class="flex min-h-12 w-full items-center justify-between gap-3 px-[18px] py-2.5 text-left focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none focus-visible:ring-inset"
            onClick={() => setExpanded((value) => !value)}
          >
            <span class="inline-flex items-center gap-2 text-sm font-semibold text-[var(--console-text)]">
              <FileText class="size-4 text-[var(--console-muted)]" /> {t("Session Summary")}
            </span>
            <ChevronDown
              aria-hidden="true"
              data-open={expanded() || undefined}
              class="motion-chevron size-3.5 text-[var(--console-muted)]"
            />
          </button>
          <Collapsible open={expanded()}>
            {() => (
              <div class="border-t border-[var(--console-border)] px-[18px] py-4">
                <div class="console-markdown text-sm leading-relaxed text-[var(--console-text)]">
                  <MarkdownContent text={text()} />
                </div>
              </div>
            )}
          </Collapsible>
        </section>
      )}
    </Show>
  );
}
