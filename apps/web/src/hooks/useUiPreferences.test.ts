import { flush } from "solid-js";
import { cleanup, renderHook } from "@solidjs/testing-library";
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
    expect(result.sidebarCollapsed).toBe(false);
    expect(result.soundEnabled).toBe(true);
    expect(result.singleKeyShortcutsEnabled).toBe(true);
  });

  it("preserves legacy envelopes without soundEnabled or singleKeyShortcutsEnabled and persists toggles", () => {
    window.localStorage.setItem(
      UI_PREFERENCES_STORAGE_KEY,
      JSON.stringify({
        version: 1,
        state: { sidebarCollapsed: true, theme: "dark" },
      }),
    );
    const { result, cleanup: unmount } = renderHook(() => useUiPreferences());
    expect(result.sidebarCollapsed).toBe(true);
    expect(result.theme).toBe("dark");
    expect(result.soundEnabled).toBe(true);
    expect(result.singleKeyShortcutsEnabled).toBe(true);

    result.setSoundEnabled(false);
    result.setSingleKeyShortcutsEnabled(false);
    flush();

    expect(result.soundEnabled).toBe(false);
    expect(result.singleKeyShortcutsEnabled).toBe(false);
    const stored = JSON.parse(window.localStorage.getItem(UI_PREFERENCES_STORAGE_KEY) ?? "{}");
    expect(stored.version).toBe(1);
    expect(stored.state.soundEnabled).toBe(false);
    expect(stored.state.singleKeyShortcutsEnabled).toBe(false);

    unmount();
    const { result: reloaded } = renderHook(() => useUiPreferences());
    expect(reloaded.sidebarCollapsed).toBe(true);
    expect(reloaded.theme).toBe("dark");
    expect(reloaded.soundEnabled).toBe(false);
    expect(reloaded.singleKeyShortcutsEnabled).toBe(false);
  });

  it("falls back when storage reads fail", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    const { result } = renderHook(() => useUiPreferences());
    expect(result.sidebarCollapsed).toBe(false);
  });
});
