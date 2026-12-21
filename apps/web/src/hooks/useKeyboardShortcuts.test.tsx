import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createSessionIdentity, type SearchResult } from "@codesesh/contract";
import type { ViewState } from "../lib/view-state";
import { useKeyboardShortcuts } from "./useKeyboardShortcuts";

afterEach(cleanup);

function makeSearchResult(sessionId: string): SearchResult {
  const reference = createSessionIdentity({ agentName: "codex", sessionId }).reference;
  return {
    reference,
    snippet: "match",
    snippetHighlights: [],
    matchType: "user_message",
    session: {
      reference,
      title: sessionId,
      directory: "/workspace",
      time_created: 1,
      stats: {
        message_count: 1,
        total_input_tokens: 0,
        total_output_tokens: 0,
        total_cost: 0,
      },
    },
  };
}

function makeDeps(overrides: Partial<Parameters<typeof useKeyboardShortcuts>[0]> = {}) {
  let selectedIndex = overrides.selectedSearchIndex ?? 0;
  const setSelectedSearchIndex = vi.fn((next: number | ((prev: number) => number)) => {
    selectedIndex = typeof next === "function" ? next(selectedIndex) : next;
  });
  const deps: Parameters<typeof useKeyboardShortcuts>[0] = {
    viewState: {
      mode: "root",
      activeAgentKey: null,
      activeSessionId: null,
    } satisfies ViewState,
    navigate: vi.fn(),
    selectedProjectNavigationIdentity: null,
    parentSessionPath: null,
    shortcutHelpOpen: false,
    setShortcutHelpOpen: vi.fn(),
    commandPaletteOpen: false,
    onToggleCommandPalette: vi.fn(),
    isSearchMode: false,
    activeSearchQuery: "needle",
    searchResults: [makeSearchResult("s1"), makeSearchResult("s2"), makeSearchResult("s3")],
    selectedSearchIndex: selectedIndex,
    setSelectedSearchIndex,
    clearSearchInput: vi.fn(),
    openSearch: vi.fn(),
    closeSearch: vi.fn(),
    singleKeyShortcutsEnabled: true,
    ...overrides,
  };
  return {
    deps,
    getSelectedIndex: () => selectedIndex,
  };
}

function dispatchKey(key: string, init: KeyboardEventInit = {}) {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
  act(() => window.dispatchEvent(event));
  return event;
}

describe("useKeyboardShortcuts", () => {
  it("handles ?, /, and search-mode j/k/g/G when singleKeyShortcutsEnabled is true", () => {
    const { deps, getSelectedIndex } = makeDeps({ singleKeyShortcutsEnabled: true });
    const { rerender } = renderHook(
      (props: Parameters<typeof useKeyboardShortcuts>[0]) => useKeyboardShortcuts(props),
      { initialProps: deps },
    );

    expect(dispatchKey("?").defaultPrevented).toBe(true);
    expect(deps.setShortcutHelpOpen).toHaveBeenCalledWith(true);

    expect(dispatchKey("/").defaultPrevented).toBe(true);
    expect(deps.openSearch).toHaveBeenCalledTimes(1);

    rerender({ ...deps, isSearchMode: true });
    expect(dispatchKey("j").defaultPrevented).toBe(true);
    expect(getSelectedIndex()).toBe(1);
    expect(dispatchKey("G").defaultPrevented).toBe(true);
    expect(getSelectedIndex()).toBe(2);
    expect(dispatchKey("k").defaultPrevented).toBe(true);
    expect(getSelectedIndex()).toBe(1);
    expect(dispatchKey("g").defaultPrevented).toBe(true);
    expect(getSelectedIndex()).toBe(0);
  });

  it("ignores ?, /, j, k, g, and G when singleKeyShortcutsEnabled is false while keeping Cmd/Ctrl+K, Escape, and Enter active", () => {
    const { deps } = makeDeps({ singleKeyShortcutsEnabled: false });
    const { rerender } = renderHook(
      (props: Parameters<typeof useKeyboardShortcuts>[0]) => useKeyboardShortcuts(props),
      { initialProps: deps },
    );

    expect(dispatchKey("?").defaultPrevented).toBe(false);
    expect(deps.setShortcutHelpOpen).not.toHaveBeenCalled();

    expect(dispatchKey("/").defaultPrevented).toBe(false);
    expect(deps.openSearch).not.toHaveBeenCalled();

    // Cmd/Ctrl+K still toggles command palette
    expect(dispatchKey("k", { metaKey: true }).defaultPrevented).toBe(true);
    expect(dispatchKey("k", { ctrlKey: true }).defaultPrevented).toBe(true);
    expect(deps.onToggleCommandPalette).toHaveBeenCalledTimes(2);

    // Search mode: j, k, g, G do not fire, but Enter and Escape still work
    rerender({ ...deps, isSearchMode: true, selectedSearchIndex: 1 });
    for (const key of ["j", "k", "g", "G"]) {
      expect(dispatchKey(key).defaultPrevented).toBe(false);
    }
    expect(deps.setSelectedSearchIndex).not.toHaveBeenCalled();

    expect(dispatchKey("Enter").defaultPrevented).toBe(true);
    expect(deps.navigate).toHaveBeenCalledWith("/codex/s2", {
      state: { searchQuery: "needle" },
    });

    expect(dispatchKey("Escape").defaultPrevented).toBe(true);
    expect(deps.closeSearch).toHaveBeenCalledTimes(1);
    expect(deps.clearSearchInput).toHaveBeenCalledTimes(1);

    // Escape still closes shortcut help dialog
    rerender({ ...deps, shortcutHelpOpen: true });
    expect(dispatchKey("Escape").defaultPrevented).toBe(true);
    expect(deps.setShortcutHelpOpen).toHaveBeenCalledWith(false);
  });
});
