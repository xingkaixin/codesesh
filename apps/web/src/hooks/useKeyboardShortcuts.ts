import { onSettled } from "solid-js";
import type { Navigator } from "@solidjs/router";
import type { SearchResult } from "@codesesh/contract";
import { agentRoutePath } from "../lib/session-indexes";
import { searchResultPath } from "../lib/search";
import { isEditableTarget, isInteractiveTarget } from "../lib/keyboard";
import { getProjectPath, type ProjectRouteIdentity } from "../lib/projects";
import type { ViewState } from "../lib/view-state";

export interface KeyboardShortcutsDeps {
  readonly viewState: ViewState;
  readonly navigate: Navigator;
  readonly selectedProjectNavigationIdentity: ProjectRouteIdentity | null;
  readonly parentSessionPath?: string | null;
  readonly shortcutHelpOpen: boolean;
  readonly setShortcutHelpOpen: (open: boolean) => void;
  readonly commandPaletteOpen: boolean;
  readonly onToggleCommandPalette: () => void;
  readonly isSearchMode: boolean;
  readonly activeSearchQuery: string;
  readonly searchResults: SearchResult[];
  readonly selectedSearchIndex: number;
  readonly getSelectedSearchIndex?: () => number;
  readonly setSelectedSearchIndex: (next: number | ((prev: number) => number)) => void;
  readonly clearSearchInput: () => void;
  readonly openSearch: () => void;
  readonly closeSearch: () => void;
  readonly singleKeyShortcutsEnabled?: boolean;
}

/**
 * Owns the global keydown listener: Cmd/Ctrl+K opens search, `/` focuses search,
 * `?` toggles the shortcuts panel, Esc backs out of search/detail/help, and
 * j/k/g/G/Enter move through search results. Sidebar navigation is local to
 * the sidebar so selection does not rerender route content.
 */
export function useKeyboardShortcuts(deps: KeyboardShortcutsDeps): void {
  const handleGlobalKeydown = (event: KeyboardEvent) => {
    const key = event.key;
    if ((event.metaKey || event.ctrlKey) && key.toLowerCase() === "k") {
      event.preventDefault();
      deps.onToggleCommandPalette();
      return;
    }

    if (deps.commandPaletteOpen) return;

    if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
    if (event.isComposing) return;

    const target = event.target;
    const inEditable = isEditableTarget(target);

    if (deps.shortcutHelpOpen) {
      if (key === "Escape") {
        event.preventDefault();
        deps.setShortcutHelpOpen(false);
      }
      return;
    }

    if (inEditable) {
      if (key === "Escape") {
        event.preventDefault();
        if (target instanceof HTMLElement) target.blur();
      }
      return;
    }

    const singleKeyShortcutsEnabled = deps.singleKeyShortcutsEnabled ?? true;

    if (singleKeyShortcutsEnabled && key === "?") {
      event.preventDefault();
      deps.setShortcutHelpOpen(true);
      return;
    }

    if (singleKeyShortcutsEnabled && key === "/") {
      event.preventDefault();
      deps.openSearch();
      return;
    }

    if (key === "Escape") {
      event.preventDefault();
      if (deps.isSearchMode) {
        deps.closeSearch();
        deps.clearSearchInput();
        return;
      }
      const viewState = deps.viewState;
      if (viewState.mode === "session" && viewState.activeAgentKey) {
        if (deps.parentSessionPath) {
          deps.navigate(deps.parentSessionPath);
          return;
        }
        if (deps.selectedProjectNavigationIdentity) {
          deps.navigate(getProjectPath(deps.selectedProjectNavigationIdentity));
          return;
        }
        deps.navigate(agentRoutePath(viewState.activeAgentKey));
      }
      return;
    }

    if (deps.isSearchMode) {
      const searchResults = deps.searchResults;
      if (searchResults.length === 0) return;

      if (singleKeyShortcutsEnabled) {
        if (key === "j") {
          event.preventDefault();
          deps.setSelectedSearchIndex((current) => Math.min(current + 1, searchResults.length - 1));
          return;
        }
        if (key === "k") {
          event.preventDefault();
          deps.setSelectedSearchIndex((current) => Math.max(current - 1, 0));
          return;
        }
        if (key === "g") {
          event.preventDefault();
          deps.setSelectedSearchIndex(0);
          return;
        }
        if (key === "G") {
          event.preventDefault();
          deps.setSelectedSearchIndex(searchResults.length - 1);
          return;
        }
      }
      if (key === "Enter") {
        if (isInteractiveTarget(target)) return;
        const currentIndex = deps.getSelectedSearchIndex
          ? deps.getSelectedSearchIndex()
          : deps.selectedSearchIndex;
        const result = searchResults[currentIndex];
        if (!result) return;
        event.preventDefault();
        deps.navigate(searchResultPath(result), {
          state: { searchQuery: deps.activeSearchQuery },
        });
      }
    }
  };

  onSettled(() => {
    window.addEventListener("keydown", handleGlobalKeydown);
    return () => window.removeEventListener("keydown", handleGlobalKeydown);
  });
}
