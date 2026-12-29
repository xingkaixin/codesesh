import {
  createContext,
  createEffect,
  createMemo,
  createSignal,
  onSettled,
  type Accessor,
} from "solid-js";
import type { Theme } from "./useUiPreferences";

export type ResolvedTheme = "light" | "dark";

/** Effective light/dark theme, for components whose colors can't be expressed in CSS (e.g. inline highlighter styles). */
export const ResolvedThemeContext = createContext<Accessor<ResolvedTheme>>(() => "light");

const DARK_MEDIA_QUERY = "(prefers-color-scheme: dark)";
const LIGHT_THEME_COLOR = "#f9f8f5";
const DARK_THEME_COLOR = "#111113";

function getSystemPrefersDark(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return false;
  return window.matchMedia(DARK_MEDIA_QUERY).matches;
}

/**
 * Resolves the effective light/dark theme for `theme` (following the OS
 * preference when "system"), keeps it synced to `document.documentElement`'s
 * `.dark` class and browser chrome `theme-color`, and returns a reactive
 * accessor for callers that need it directly.
 */
export function useTheme(theme: Accessor<Theme>): Accessor<ResolvedTheme> {
  const [systemPrefersDark, setSystemPrefersDark] = createSignal(getSystemPrefersDark());

  onSettled(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const media = window.matchMedia(DARK_MEDIA_QUERY);
    setSystemPrefersDark(media.matches);
    const handleChange = (event: MediaQueryListEvent) => setSystemPrefersDark(event.matches);
    media.addEventListener("change", handleChange);
    return () => media.removeEventListener("change", handleChange);
  });

  const effectiveTheme = createMemo<ResolvedTheme>(() => {
    const preference = theme();
    return preference === "system" ? (systemPrefersDark() ? "dark" : "light") : preference;
  });

  createEffect(
    () => [effectiveTheme(), theme()] as const,
    ([resolved, preference]) => {
      const isDark = resolved === "dark";
      document.documentElement.classList.toggle("dark", isDark);
      document.documentElement.style.colorScheme = resolved;
      const color = isDark ? DARK_THEME_COLOR : LIGHT_THEME_COLOR;
      const metas = document.querySelectorAll('meta[name="theme-color"]');
      metas.forEach((meta) => {
        const media = meta.getAttribute("media");
        if (preference === "system") {
          meta.setAttribute(
            "content",
            media?.includes("dark") ? DARK_THEME_COLOR : LIGHT_THEME_COLOR,
          );
        } else {
          meta.setAttribute("content", color);
        }
      });
    },
  );

  return effectiveTheme;
}
