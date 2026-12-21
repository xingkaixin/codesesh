import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { UI_PREFERENCES_STORAGE_KEY, useUiPreferences } from "./useUiPreferences";

beforeEach(() => {
  window.localStorage.clear();
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("useUiPreferences", () => {
  it.each([
    "not-json",
    JSON.stringify({ version: 2, state: {} }),
    JSON.stringify({
      version: 1,
      state: { sidebarCollapsed: "yes" },
    }),
    JSON.stringify({
      version: 1,
      state: { sidebarCollapsed: false, theme: "blue" },
    }),
    JSON.stringify({
      version: 1,
      state: { sidebarCollapsed: false, theme: "dark", soundEnabled: "yes" },
    }),
    JSON.stringify({
      version: 1,
      state: {
        sidebarCollapsed: false,
        theme: "dark",
        soundEnabled: true,
        singleKeyShortcutsEnabled: "yes",
      },
    }),
  ])("falls back for invalid stored data", (raw) => {
    window.localStorage.setItem(UI_PREFERENCES_STORAGE_KEY, raw);
    const { result } = renderHook(() => useUiPreferences());
    expect(result.current.sidebarCollapsed).toBe(false);
    expect(result.current.soundEnabled).toBe(true);
    expect(result.current.singleKeyShortcutsEnabled).toBe(true);
  });

  it("preserves legacy envelopes without soundEnabled or singleKeyShortcutsEnabled and persists toggles", () => {
    window.localStorage.setItem(
      UI_PREFERENCES_STORAGE_KEY,
      JSON.stringify({
        version: 1,
        state: { sidebarCollapsed: true, theme: "dark" },
      }),
    );
    const { result, unmount } = renderHook(() => useUiPreferences());
    expect(result.current.sidebarCollapsed).toBe(true);
    expect(result.current.theme).toBe("dark");
    expect(result.current.soundEnabled).toBe(true);
    expect(result.current.singleKeyShortcutsEnabled).toBe(true);

    act(() => {
      result.current.setSoundEnabled(false);
      result.current.setSingleKeyShortcutsEnabled(false);
    });
    expect(result.current.soundEnabled).toBe(false);
    expect(result.current.singleKeyShortcutsEnabled).toBe(false);
    const stored = JSON.parse(window.localStorage.getItem(UI_PREFERENCES_STORAGE_KEY) ?? "{}");
    expect(stored.version).toBe(1);
    expect(stored.state.soundEnabled).toBe(false);
    expect(stored.state.singleKeyShortcutsEnabled).toBe(false);

    unmount();
    const { result: reloaded } = renderHook(() => useUiPreferences());
    expect(reloaded.current.sidebarCollapsed).toBe(true);
    expect(reloaded.current.theme).toBe("dark");
    expect(reloaded.current.soundEnabled).toBe(false);
    expect(reloaded.current.singleKeyShortcutsEnabled).toBe(false);
  });

  it("falls back when storage reads fail", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    const { result } = renderHook(() => useUiPreferences());
    expect(result.current.sidebarCollapsed).toBe(false);
  });
});
