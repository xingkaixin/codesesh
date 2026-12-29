import {
  createDeferred,
  createEffect,
  createMemo,
  createSignal,
  onSettled,
  type Accessor,
} from "solid-js";
import type { SessionDetail as SessionDetailData } from "@codesesh/contract";
import { fetchSessionMatches } from "../../lib/api";
import { isEditableTarget } from "../../lib/keyboard";
import type { SessionDetailDisplayModel } from "./display-model";
import type { SessionAnchorScrollBehavior } from "./scroll-behavior";
import {
  collectLoadedSessionFindResult,
  type LoadedSessionFindMatch,
  type SessionFindMatch,
} from "./session-find";
import type { FilteredSessionMessage } from "./toc";

const REMOTE_MATCH_DEBOUNCE_MS = 120;
const EMPTY_LOADED_MATCHES: LoadedSessionFindMatch[] = [];
const EMPTY_COLLAPSIBLE_KEYS_MAP: ReadonlyMap<number, string[]> = new Map();

export interface SessionFindState {
  sessionReference: string;
  open: boolean;
  query: string;
  activeIndex: number;
  pendingSourceMessageIndex: number | null;
}

export interface SessionFindStateHandle {
  readonly state: SessionFindState;
  setState: (next: SessionFindState | ((previous: SessionFindState) => SessionFindState)) => void;
}

export interface UseSessionFindParams {
  findState: SessionFindStateHandle;
  session: Accessor<SessionDetailData>;
  messageOffset?: Accessor<number>;
  sessionReference: Accessor<string>;
  displayModel: Accessor<SessionDetailDisplayModel>;
  filteredMessages: Accessor<FilteredSessionMessage[]>;
  effectiveHighlightQuery: Accessor<string>;
  singleKeyShortcutsEnabled?: Accessor<boolean>;
  onJumpToLoadedMatch: (
    match: LoadedSessionFindMatch,
    behavior: SessionAnchorScrollBehavior,
    options?: { skipScroll?: boolean },
  ) => void;
}

function emptyFindState(sessionReference: string): SessionFindState {
  return {
    sessionReference,
    open: false,
    query: "",
    activeIndex: 0,
    pendingSourceMessageIndex: null,
  };
}

export function useSessionFindState(sessionReference: Accessor<string>): SessionFindStateHandle {
  const [state, setState] = createSignal<SessionFindState>(() =>
    emptyFindState(sessionReference()),
  );
  return {
    get state() {
      return state();
    },
    setState,
  };
}

export function useSessionFind(params: UseSessionFindParams) {
  const [remoteState, setRemoteState] = createSignal<{ scope: string; indices: number[] | null }>({
    scope: "",
    indices: [],
  });
  const [attempt, setAttempt] = createSignal(0);
  let inputEl: HTMLInputElement | null = null;
  let lastAutoScrolledScope = "";
  let lastScrolledPending = "";

  const inputRef = (el: HTMLInputElement) => {
    inputEl = el;
  };

  const rawTrimmedQuery = createMemo(() => {
    const current = params.findState.state;
    return current.open ? current.query.trim() : "";
  });
  const deferredTrimmedQuery = createDeferred(() => rawTrimmedQuery());
  const trimmedQuery = createMemo(() => (rawTrimmedQuery() ? deferredTrimmedQuery() : ""));
  const loadedStart = () => params.messageOffset?.() ?? 0;
  const loadedEnd = () => loadedStart() + params.session().messages.length;
  const messageTotal = () => params.session().message_total ?? loadedEnd();
  const isPaged = createMemo(() => loadedStart() > 0 || loadedEnd() < messageTotal());
  const queryScope = createMemo(() => {
    const query = trimmedQuery();
    return query ? `${params.sessionReference()}\0${query}` : "";
  });

  const loadedFindResult = createMemo(() => {
    const query = trimmedQuery();
    return query ? collectLoadedSessionFindResult(params.filteredMessages(), query) : null;
  });
  const loadedMatches = () => loadedFindResult()?.matches ?? EMPTY_LOADED_MATCHES;
  const matchedCollapsibleKeysByMessage = () =>
    loadedFindResult()?.matchedCollapsibleKeysByMessage ?? EMPTY_COLLAPSIBLE_KEYS_MAP;

  createEffect(
    () => {
      const session = params.session();
      return {
        attempt: attempt(),
        isPaged: isPaged(),
        queryScope: queryScope(),
        trimmedQuery: trimmedQuery(),
        agentName: session.reference.agentName,
        sessionId: session.reference.sessionId,
        sourceNodeId: session.reference.sourceNodeId,
      };
    },
    ({
      isPaged: paged,
      queryScope: scope,
      trimmedQuery: query,
      agentName,
      sessionId,
      sourceNodeId,
    }) => {
      if (!scope || !paged) return;

      const controller = new AbortController();
      const timer = window.setTimeout(() => {
        void fetchSessionMatches(agentName, sessionId, query, {
          sourceNodeId,
          signal: controller.signal,
        })
          .then((response) => {
            if (controller.signal.aborted) return;
            setRemoteState({ scope, indices: response.messageIndices });
          })
          .catch(() => {
            if (controller.signal.aborted) return;
            setRemoteState({ scope, indices: null });
          });
      }, REMOTE_MATCH_DEBOUNCE_MS);

      return () => {
        window.clearTimeout(timer);
        controller.abort();
      };
    },
  );

  const unpagedMatches = createMemo<SessionFindMatch[]>(() => {
    const scope = queryScope();
    const remote = remoteState();
    if (!scope || !isPaged() || remote.scope !== scope) return [];
    const start = loadedStart();
    const end = loadedEnd();
    const result: SessionFindMatch[] = [];
    for (const index of remote.indices ?? []) {
      if (index < start || index >= end) {
        result.push({ kind: "unpaged", sourceMessageIndex: index });
      }
    }
    return result;
  });

  const matches = createMemo<SessionFindMatch[]>(() => [...loadedMatches(), ...unpagedMatches()]);

  const pendingSourceMessageIndex = createMemo(() => {
    const pending = params.findState.state.pendingSourceMessageIndex;
    if (pending == null) return null;
    return pending < loadedStart() || pending >= loadedEnd() ? pending : null;
  });

  const arrivedPendingTarget = createMemo(() => {
    const pending = params.findState.state.pendingSourceMessageIndex;
    if (pending == null || pending < loadedStart() || pending >= loadedEnd()) {
      return null;
    }
    const anchor = params.displayModel().resolveSourceMessageAnchor(pending);
    if (!anchor) return null;
    const loaded = loadedMatches();
    const matchIndex = loaded.findIndex(
      (match) => match.displayMessageIndex === anchor.messageIndex,
    );
    const match: LoadedSessionFindMatch =
      matchIndex >= 0
        ? loaded[matchIndex]!
        : {
            kind: "loaded",
            displayMessageIndex: anchor.messageIndex,
            anchorId: anchor.anchorId,
            blockKind: "agent",
            snippet: "",
          };
    return {
      key: `${queryScope()}\0${pending}`,
      matchIndex,
      match,
    };
  });

  const resolvedActiveIndex = createMemo(() => {
    const arrived = arrivedPendingTarget();
    if (arrived && arrived.matchIndex >= 0) return arrived.matchIndex;
    const allMatches = matches();
    if (allMatches.length === 0) return -1;
    return Math.min(params.findState.state.activeIndex, allMatches.length - 1);
  });

  const activeMatch = createMemo(() => {
    const index = resolvedActiveIndex();
    return index >= 0 ? matches()[index] : undefined;
  });

  const activeDisplayMessageIndex = createMemo(() => {
    const arrived = arrivedPendingTarget();
    if (arrived) return arrived.match.displayMessageIndex;
    const match = activeMatch();
    return match?.kind === "loaded" ? match.displayMessageIndex : undefined;
  });

  const remoteLoading = createMemo(() => {
    const scope = queryScope();
    return Boolean(scope && isPaged()) && remoteState().scope !== scope;
  });

  const failed = createMemo(() => {
    const scope = queryScope();
    const remote = remoteState();
    return Boolean(scope && isPaged() && remote.scope === scope && remote.indices === null);
  });

  const focusInput = () => {
    requestAnimationFrame(() => {
      if (!inputEl || !inputEl.isConnected) return;
      inputEl.focus();
      inputEl.select();
    });
  };

  const openFind = () => {
    const sessionReference = params.sessionReference();
    const highlightQuery = params.effectiveHighlightQuery();
    params.findState.setState((previous) => {
      const current =
        previous.sessionReference === sessionReference
          ? previous
          : emptyFindState(sessionReference);
      if (!current.open && !current.query && highlightQuery) {
        return {
          ...current,
          open: true,
          query: highlightQuery,
          activeIndex: 0,
          pendingSourceMessageIndex: null,
        };
      }
      return { ...current, open: true };
    });
    focusInput();
  };

  const closeFind = () => {
    params.findState.setState(emptyFindState(params.sessionReference()));
    lastAutoScrolledScope = "";
    lastScrolledPending = "";
  };

  const updateQuery = (nextQuery: string) => {
    params.findState.setState({
      sessionReference: params.sessionReference(),
      open: true,
      query: nextQuery,
      activeIndex: 0,
      pendingSourceMessageIndex: null,
    });
    lastScrolledPending = "";
  };

  const jumpToMatch = (
    nextIndex: number,
    behavior: SessionAnchorScrollBehavior,
    options?: { skipScroll?: boolean },
  ) => {
    const target = matches()[nextIndex];
    if (!target) return;
    const sessionReference = params.sessionReference();
    if (target.kind === "loaded") {
      params.findState.setState((previous) => ({
        ...(previous.sessionReference === sessionReference
          ? previous
          : emptyFindState(sessionReference)),
        open: true,
        activeIndex: nextIndex,
        pendingSourceMessageIndex: null,
      }));
      params.onJumpToLoadedMatch(target, behavior, options);
    } else {
      lastScrolledPending = "";
      params.findState.setState((previous) => ({
        ...(previous.sessionReference === sessionReference
          ? previous
          : emptyFindState(sessionReference)),
        open: true,
        activeIndex: nextIndex,
        pendingSourceMessageIndex: target.sourceMessageIndex,
      }));
    }
  };

  const goNext = () => {
    const allMatches = matches();
    if (allMatches.length === 0) return;
    const activeIndex = resolvedActiveIndex();
    if (activeMatch()?.kind === "unpaged" && pendingSourceMessageIndex() == null) {
      jumpToMatch(activeIndex, "smooth");
      return;
    }
    jumpToMatch((activeIndex + 1) % allMatches.length, "smooth");
  };

  const goPrev = () => {
    const allMatches = matches();
    if (allMatches.length === 0) return;
    const activeIndex = resolvedActiveIndex();
    if (activeMatch()?.kind === "unpaged" && pendingSourceMessageIndex() == null) {
      jumpToMatch(activeIndex, "smooth");
      return;
    }
    jumpToMatch((activeIndex - 1 + allMatches.length) % allMatches.length, "smooth");
  };

  createEffect(
    () => ({ scope: queryScope(), firstMatch: loadedMatches()[0] }),
    ({ scope, firstMatch }) => {
      if (!scope) {
        lastAutoScrolledScope = "";
        return;
      }
      if (!firstMatch || lastAutoScrolledScope === scope) return;
      lastAutoScrolledScope = scope;
      params.onJumpToLoadedMatch(firstMatch, "auto");
    },
  );

  createEffect(arrivedPendingTarget, (target) => {
    if (!target || lastScrolledPending === target.key) return;
    lastScrolledPending = target.key;
    params.onJumpToLoadedMatch(target.match, "auto");
  });

  onSettled(() => {
    const handleWindowKeydown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
      if (event.isComposing) return;
      if (typeof document !== "undefined" && document.querySelector('[role="dialog"]')) return;

      if (params.findState.state.open && event.key === "Escape") {
        event.preventDefault();
        closeFind();
        return;
      }
      if (
        (params.singleKeyShortcutsEnabled?.() ?? true) &&
        !isEditableTarget(event.target) &&
        event.key === "f"
      ) {
        event.preventDefault();
        openFind();
      }
    };

    window.addEventListener("keydown", handleWindowKeydown, { capture: true });
    return () => window.removeEventListener("keydown", handleWindowKeydown, { capture: true });
  });

  const retry = () => {
    setRemoteState({ scope: "", indices: [] });
    setAttempt((previous) => previous + 1);
  };

  const goToMatch = (index: number, options?: { skipScroll?: boolean }) => {
    jumpToMatch(index, "smooth", options);
  };

  return {
    get failed() {
      return failed();
    },
    retry,
    get open() {
      return params.findState.state.open;
    },
    get query() {
      return params.findState.state.query;
    },
    get trimmedQuery() {
      return trimmedQuery();
    },
    inputRef,
    get matchCount() {
      return matches().length;
    },
    get loadedMatches() {
      return loadedMatches();
    },
    get matchedCollapsibleKeysByMessage() {
      return matchedCollapsibleKeysByMessage();
    },
    get unpagedMatchCount() {
      return unpagedMatches().length;
    },
    get activeIndex() {
      return resolvedActiveIndex();
    },
    get activeDisplayMessageIndex() {
      return activeDisplayMessageIndex();
    },
    get pendingSourceMessageIndex() {
      return pendingSourceMessageIndex();
    },
    get searching() {
      return remoteLoading() || pendingSourceMessageIndex() != null;
    },
    openFind,
    closeFind,
    updateQuery,
    goNext,
    goPrev,
    goToMatch,
  };
}
