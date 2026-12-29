import { createEffect, createMemo, createSignal } from "solid-js";
import { setSoundEnabled as setSoundEngineEnabled } from "../lib/sound";

export type Theme = "light" | "dark" | "system";

const THEMES: readonly Theme[] = ["light", "dark", "system"];

export interface UiPreferences {
  sidebarCollapsed: boolean;
  theme: Theme;
  soundEnabled: boolean;
  singleKeyShortcutsEnabled: boolean;
}

export interface UiPreferencesController extends Readonly<UiPreferences> {
  setSidebarCollapsed: (sidebarCollapsed: boolean) => void;
  setTheme: (theme: Theme) => void;
  setSoundEnabled: (soundEnabled: boolean) => void;
  setSingleKeyShortcutsEnabled: (singleKeyShortcutsEnabled: boolean) => void;
}

interface StoredUiPreferences {
  version: 1;
  state: UiPreferences;
}

type UiPreferencesStorage = Pick<Storage, "getItem" | "setItem">;

export const UI_PREFERENCES_STORAGE_KEY = "codesesh.ui-preferences";

function defaultSoundEnabled(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return true;
  return !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

function getDefaultUiPreferences(): UiPreferences {
  return {
    sidebarCollapsed: false,
    theme: "system",
    soundEnabled: defaultSoundEnabled(),
    singleKeyShortcutsEnabled: true,
  };
}

function isTheme(value: unknown): value is Theme {
  return typeof value === "string" && THEMES.includes(value as Theme);
}

function getBrowserStorage(): UiPreferencesStorage | null {
  if (typeof window === "undefined") return null;
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function parseUiPreferences(raw: string | null): UiPreferences | null {
  if (!raw) return null;
  try {
    const envelope: unknown = JSON.parse(raw);
    if (!isRecord(envelope) || envelope.version !== 1 || !isRecord(envelope.state)) return null;
    const { sidebarCollapsed, theme, soundEnabled, singleKeyShortcutsEnabled } = envelope.state;
    if (typeof sidebarCollapsed !== "boolean") return null;
    // theme predates CS-89: absent in preferences persisted before this field
    // existed, so treat it as "system" rather than invalidating the envelope.
    if (theme !== undefined && !isTheme(theme)) return null;
    // soundEnabled was added later: absent in older envelopes, so fall back to
    // the default rather than invalidating stored preferences.
    if (soundEnabled !== undefined && typeof soundEnabled !== "boolean") return null;
    // singleKeyShortcutsEnabled was added later: absent in older envelopes, so
    // default to true rather than invalidating stored preferences.
    if (singleKeyShortcutsEnabled !== undefined && typeof singleKeyShortcutsEnabled !== "boolean") {
      return null;
    }
    return {
      sidebarCollapsed,
      theme: isTheme(theme) ? theme : "system",
      soundEnabled: typeof soundEnabled === "boolean" ? soundEnabled : defaultSoundEnabled(),
      singleKeyShortcutsEnabled:
        typeof singleKeyShortcutsEnabled === "boolean" ? singleKeyShortcutsEnabled : true,
    };
  } catch {
    return null;
  }
}

function loadUiPreferences(
  storage: UiPreferencesStorage | null = getBrowserStorage(),
): UiPreferences {
  if (!storage) return getDefaultUiPreferences();
  try {
    const raw = storage.getItem(UI_PREFERENCES_STORAGE_KEY);
    return parseUiPreferences(raw) ?? getDefaultUiPreferences();
  } catch {
    return getDefaultUiPreferences();
  }
}

function persistUiPreferences(
  preferences: UiPreferences,
  storage: UiPreferencesStorage | null = getBrowserStorage(),
) {
  if (!storage) return;
  const envelope: StoredUiPreferences = {
    version: 1,
    state: {
      sidebarCollapsed: preferences.sidebarCollapsed,
      theme: preferences.theme,
      soundEnabled: preferences.soundEnabled,
      singleKeyShortcutsEnabled: preferences.singleKeyShortcutsEnabled,
    },
  };
  try {
    storage.setItem(UI_PREFERENCES_STORAGE_KEY, JSON.stringify(envelope));
  } catch {
    return;
  }
}

export function useUiPreferences(): UiPreferencesController {
  const initialPreferences = loadUiPreferences();
  const [preferences, setPreferences] = createSignal<UiPreferences>(initialPreferences);
  // Solid 2 signal reads lag behind writes until flush, so back-to-back setter
  // calls in the same tick compose against this synchronous mirror.
  let currentPreferences = initialPreferences;

  const soundEnabled = createMemo(() => preferences().soundEnabled);

  createEffect(soundEnabled, (enabled) => {
    setSoundEngineEnabled(enabled);
  });

  const updatePreferences = (next: UiPreferences) => {
    currentPreferences = next;
    setPreferences(next);
    setSoundEngineEnabled(next.soundEnabled);
    persistUiPreferences(next);
  };

  const setSidebarCollapsed = (sidebarCollapsed: boolean) => {
    updatePreferences({ ...currentPreferences, sidebarCollapsed });
  };

  const setTheme = (theme: Theme) => {
    updatePreferences({ ...currentPreferences, theme });
  };

  const setSoundEnabled = (soundEnabledValue: boolean) => {
    updatePreferences({ ...currentPreferences, soundEnabled: soundEnabledValue });
  };

  const setSingleKeyShortcutsEnabled = (singleKeyShortcutsEnabled: boolean) => {
    updatePreferences({ ...currentPreferences, singleKeyShortcutsEnabled });
  };

  return {
    get sidebarCollapsed() {
      return preferences().sidebarCollapsed;
    },
    get theme() {
      return preferences().theme;
    },
    get soundEnabled() {
      return preferences().soundEnabled;
    },
    get singleKeyShortcutsEnabled() {
      return preferences().singleKeyShortcutsEnabled;
    },
    setSidebarCollapsed,
    setTheme,
    setSoundEnabled,
    setSingleKeyShortcutsEnabled,
  };
}
