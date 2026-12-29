import { cleanup, renderHook } from "@solidjs/testing-library";
import { createSignal, flush } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createSessionIdentity, type SearchResult } from "@codesesh/contract";
import type { ViewState } from "../lib/view-state";
import { useKeyboardShortcuts, type KeyboardShortcutsDeps } from "./useKeyboardShortcuts";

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

function makeDeps(overrides: Partial<KeyboardShortcutsDeps> = {}) {
  let selectedIndex = overrides.selectedSearchIndex ?? 0;
  const setSelectedSearchIndex = vi.fn((next: number | ((prev: number) => number)) => {
    selectedIndex = typeof next === "function" ? next(selectedIndex) : next;
  });
  const initial: KeyboardShortcutsDeps = {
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
  const [current, setCurrent] = createSignal<KeyboardShortcutsDeps>(initial);
  const deps: KeyboardShortcutsDeps = {
    get viewState() {
      return current().viewState;
    },
    get navigate() {
      return current().navigate;
    },
    get selectedProjectNavigationIdentity() {
      return current().selectedProjectNavigationIdentity;
    },
    get parentSessionPath() {
      return current().parentSessionPath;
    },
    get shortcutHelpOpen() {
      return current().shortcutHelpOpen;
    },
    get setShortcutHelpOpen() {
      return current().setShortcutHelpOpen;
    },
    get commandPaletteOpen() {
      return current().commandPaletteOpen;
    },
    get onToggleCommandPalette() {
      return current().onToggleCommandPalette;
    },
    get isSearchMode() {
      return current().isSearchMode;
    },
    get activeSearchQuery() {
      return current().activeSearchQuery;
    },
    get searchResults() {
      return current().searchResults;
    },
    get selectedSearchIndex() {
      return current().selectedSearchIndex;
    },
    get getSelectedSearchIndex() {
      return current().getSelectedSearchIndex;
    },
    get setSelectedSearchIndex() {
      return current().setSelectedSearchIndex;
    },
    get clearSearchInput() {
      return current().clearSearchInput;
    },
    get openSearch() {
      return current().openSearch;
    },
    get closeSearch() {
      return current().closeSearch;
    },
    get singleKeyShortcutsEnabled() {
      return current().singleKeyShortcutsEnabled;
    },
  };
  const update = (patch: Partial<KeyboardShortcutsDeps>) => {
    setCurrent((prev) => ({ ...prev, ...patch }));
    flush();
  };
  return {
    deps,
    update,
    getSelectedIndex: () => selectedIndex,
  };
}

function dispatchKey(key: string, init: KeyboardEventInit = {}) {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
  window.dispatchEvent(event);
  flush();
  return event;
}

describe("useKeyboardShortcuts", () => {
  it("handles ?, /, and search-mode j/k/g/G when singleKeyShortcutsEnabled is true", () => {
    const { deps, update, getSelectedIndex } = makeDeps({ singleKeyShortcutsEnabled: true });
    renderHook(() => useKeyboardShortcuts(deps));

    expect(dispatchKey("?").defaultPrevented).toBe(true);
    expect(deps.setShortcutHelpOpen).toHaveBeenCalledWith(true);

    expect(dispatchKey("/").defaultPrevented).toBe(true);
    expect(deps.openSearch).toHaveBeenCalledTimes(1);

    update({ isSearchMode: true });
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
    const { deps, update } = makeDeps({ singleKeyShortcutsEnabled: false });
    renderHook(() => useKeyboardShortcuts(deps));

    expect(dispatchKey("?").defaultPrevented).toBe(false);
    expect(deps.setShortcutHelpOpen).not.toHaveBeenCalled();

    expect(dispatchKey("/").defaultPrevented).toBe(false);
    expect(deps.openSearch).not.toHaveBeenCalled();

    // Cmd/Ctrl+K still toggles command palette
    expect(dispatchKey("k", { metaKey: true }).defaultPrevented).toBe(true);
    expect(dispatchKey("k", { ctrlKey: true }).defaultPrevented).toBe(true);
    expect(deps.onToggleCommandPalette).toHaveBeenCalledTimes(2);

    // Search mode: j, k, g, G do not fire, but Enter and Escape still work
    update({ isSearchMode: true, selectedSearchIndex: 1 });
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
    update({ isSearchMode: false, shortcutHelpOpen: true });
    expect(dispatchKey("Escape").defaultPrevented).toBe(true);
    expect(deps.setShortcutHelpOpen).toHaveBeenCalledWith(false);
  });
});
