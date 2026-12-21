import { useCallback, useEffect, useRef, useState } from "react";
import { setSoundEnabled as setSoundEngineEnabled } from "../lib/sound";

export type Theme = "light" | "dark" | "system";

const THEMES: readonly Theme[] = ["light", "dark", "system"];

export interface UiPreferences {
  sidebarCollapsed: boolean;
  theme: Theme;
  soundEnabled: boolean;
  singleKeyShortcutsEnabled: boolean;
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

export function useUiPreferences() {
  const [preferences, setPreferences] = useState(loadUiPreferences);
  const preferencesRef = useRef(preferences);

  useEffect(() => {
    setSoundEngineEnabled(preferences.soundEnabled);
  }, [preferences.soundEnabled]);

  const updatePreferences = useCallback((next: UiPreferences) => {
    preferencesRef.current = next;
    setPreferences(next);
    setSoundEngineEnabled(next.soundEnabled);
    persistUiPreferences(next);
  }, []);

  const setSidebarCollapsed = useCallback(
    (sidebarCollapsed: boolean) => {
      updatePreferences({ ...preferencesRef.current, sidebarCollapsed });
    },
    [updatePreferences],
  );

  const setTheme = useCallback(
    (theme: Theme) => {
      updatePreferences({ ...preferencesRef.current, theme });
    },
    [updatePreferences],
  );

  const setSoundEnabled = useCallback(
    (soundEnabled: boolean) => {
      updatePreferences({ ...preferencesRef.current, soundEnabled });
    },
    [updatePreferences],
  );

  const setSingleKeyShortcutsEnabled = useCallback(
    (singleKeyShortcutsEnabled: boolean) => {
      updatePreferences({ ...preferencesRef.current, singleKeyShortcutsEnabled });
    },
    [updatePreferences],
  );

  return {
    ...preferences,
    setSidebarCollapsed,
    setTheme,
    setSoundEnabled,
    setSingleKeyShortcutsEnabled,
  };
}
