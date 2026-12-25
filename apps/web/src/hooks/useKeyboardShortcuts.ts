import { useEffect, useEffectEvent } from "react";
import type { NavigateFunction } from "react-router-dom";
import type { SearchResult } from "@codesesh/contract";
import { agentRoutePath } from "../lib/session-indexes";
import { searchResultPath } from "../lib/search";
import { isEditableTarget, isInteractiveTarget } from "../lib/keyboard";
import { getProjectPath, type ProjectRouteIdentity } from "../lib/projects";
import type { ViewState } from "../lib/view-state";

interface KeyboardShortcutsDeps {
  viewState: ViewState;
  navigate: NavigateFunction;
  selectedProjectNavigationIdentity: ProjectRouteIdentity | null;
  parentSessionPath?: string | null;
  shortcutHelpOpen: boolean;
  setShortcutHelpOpen: (open: boolean) => void;
  commandPaletteOpen: boolean;
  onToggleCommandPalette: () => void;
  isSearchMode: boolean;
  activeSearchQuery: string;
  searchResults: SearchResult[];
  selectedSearchIndex: number;
  getSelectedSearchIndex?: () => number;
  setSelectedSearchIndex: React.Dispatch<React.SetStateAction<number>>;
  clearSearchInput: () => void;
  openSearch: () => void;
  closeSearch: () => void;
  singleKeyShortcutsEnabled?: boolean;
}

/**
 * Owns the global keydown listener: Cmd/Ctrl+K opens search, `/` focuses search,
 * `?` toggles the shortcuts panel, Esc backs out of search/detail/help, and
 * j/k/g/G/Enter move through search results. Sidebar navigation is local to
 * the sidebar so selection does not rerender route content.
 */
export function useKeyboardShortcuts(deps: KeyboardShortcutsDeps) {
  const {
    viewState,
    navigate,
    selectedProjectNavigationIdentity,
    parentSessionPath,
    shortcutHelpOpen,
    setShortcutHelpOpen,
    commandPaletteOpen,
    onToggleCommandPalette,
    isSearchMode,
    activeSearchQuery,
    searchResults,
    selectedSearchIndex,
    getSelectedSearchIndex,
    setSelectedSearchIndex,
    clearSearchInput,
    openSearch,
    closeSearch,
    singleKeyShortcutsEnabled = true,
  } = deps;

  const handleGlobalKeydown = useEffectEvent((event: KeyboardEvent) => {
    const key = event.key;
    if ((event.metaKey || event.ctrlKey) && key.toLowerCase() === "k") {
      event.preventDefault();
      onToggleCommandPalette();
      return;
    }

    if (commandPaletteOpen) return;

    if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
    if (event.isComposing) return;

    const target = event.target;
    const inEditable = isEditableTarget(target);

    if (shortcutHelpOpen) {
      if (key === "Escape") {
        event.preventDefault();
        setShortcutHelpOpen(false);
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

    if (singleKeyShortcutsEnabled && key === "?") {
      event.preventDefault();
      setShortcutHelpOpen(true);
      return;
    }

    if (singleKeyShortcutsEnabled && key === "/") {
      event.preventDefault();
      openSearch();
      return;
    }

    if (key === "Escape") {
      event.preventDefault();
      if (isSearchMode) {
        closeSearch();
        clearSearchInput();
        return;
      }
      if (viewState.mode === "session" && viewState.activeAgentKey) {
        if (parentSessionPath) {
          navigate(parentSessionPath);
          return;
        }
        if (selectedProjectNavigationIdentity) {
          navigate(getProjectPath(selectedProjectNavigationIdentity));
          return;
        }
        navigate(agentRoutePath(viewState.activeAgentKey));
      }
      return;
    }

    if (isSearchMode) {
      if (searchResults.length === 0) return;

      if (singleKeyShortcutsEnabled) {
        if (key === "j") {
          event.preventDefault();
          setSelectedSearchIndex((current) => Math.min(current + 1, searchResults.length - 1));
          return;
        }
        if (key === "k") {
          event.preventDefault();
          setSelectedSearchIndex((current) => Math.max(current - 1, 0));
          return;
        }
        if (key === "g") {
          event.preventDefault();
          setSelectedSearchIndex(0);
          return;
        }
        if (key === "G") {
          event.preventDefault();
          setSelectedSearchIndex(searchResults.length - 1);
          return;
        }
      }
      if (key === "Enter") {
        if (isInteractiveTarget(target)) return;
        const currentIndex = getSelectedSearchIndex
          ? getSelectedSearchIndex()
          : selectedSearchIndex;
        const result = searchResults[currentIndex];
        if (!result) return;
        event.preventDefault();
        navigate(searchResultPath(result), { state: { searchQuery: activeSearchQuery } });
      }
      return;
    }
  });

  useEffect(() => {
    window.addEventListener("keydown", handleGlobalKeydown);
    return () => window.removeEventListener("keydown", handleGlobalKeydown);
  }, []);
}
