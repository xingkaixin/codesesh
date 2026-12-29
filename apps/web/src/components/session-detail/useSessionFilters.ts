/**
 * Binds `filter-state.ts` to Solid state for one session.
 *
 * User exclusions reset only when the session changes. Live toc updates do
 * not change those decisions and provide the current targets for bulk actions.
 */
import { createSignal, type Accessor } from "solid-js";

import {
  createFilterState,
  resetAll,
  selectWriteToolsOnly,
  setAllTools,
  setToolQuery,
  toggleContentKind,
  toggleTool,
  toggleToolsExpanded,
  type SessionFilterState,
} from "./filter-state";
import type { SessionDetailToc, TocContentFilterId } from "./toc";

export interface SessionFilterActions {
  toggleContentKind(id: TocContentFilterId): void;
  toggleTool(id: `tool:${string}`): void;
  setAllTools(checked: boolean): void;
  selectWriteToolsOnly(): void;
  setToolQuery(query: string): void;
  toggleToolsExpanded(): void;
  resetAll(): void;
}

export function useSessionFilters(
  toc: Accessor<SessionDetailToc>,
  sessionKey: Accessor<string>,
): { readonly state: SessionFilterState; readonly actions: SessionFilterActions } {
  const [state, setState] = createSignal<SessionFilterState>(() => {
    sessionKey();
    return createFilterState();
  });

  const actions: SessionFilterActions = {
    toggleContentKind: (id) => setState((s) => toggleContentKind(s, id)),
    toggleTool: (id) => setState((s) => toggleTool(s, id)),
    setAllTools: (checked) => setState((s) => setAllTools(s, toc(), checked)),
    selectWriteToolsOnly: () => setState((s) => selectWriteToolsOnly(s, toc())),
    setToolQuery: (query) => setState((s) => setToolQuery(s, query)),
    toggleToolsExpanded: () => setState((s) => toggleToolsExpanded(s)),
    resetAll: () => setState(resetAll),
  };

  return {
    get state() {
      return state();
    },
    actions,
  };
}
