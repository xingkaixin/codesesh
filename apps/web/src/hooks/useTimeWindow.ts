import { createEffect, createMemo, createSignal, type Accessor } from "solid-js";
import { useLocation, useNavigate } from "@solidjs/router";
import { useUrlSearchParams } from "../lib/search-params";
import {
  resolveTimeWindow,
  writeCustomTimeWindow,
  writeTimeWindowPreset,
  type TimeWindow,
  type TimeWindowPreset,
} from "../lib/time-window";

const TIME_WINDOW_PARAM_KEYS = ["range", "from", "to"] as const;

function selectedTimeWindowSearch(params: URLSearchParams): string {
  const selectedParams = new URLSearchParams();
  for (const key of TIME_WINDOW_PARAM_KEYS) {
    const value = params.get(key);
    if (value != null) selectedParams.set(key, value);
  }
  return selectedParams.toString();
}

function nextLocalMidnight(now = Date.now()): number {
  const date = new Date(now);
  return new Date(date.getFullYear(), date.getMonth(), date.getDate() + 1).getTime();
}

function currentLocalDayEnd(nextRefreshAt: number, now = Date.now()): number {
  return (nextRefreshAt > now ? nextRefreshAt : nextLocalMidnight(now)) - 1;
}

function isRollingPreset(preset: TimeWindowPreset | null): boolean {
  return preset !== null && preset !== "all" && preset !== "custom";
}

export interface TimeWindowController {
  readonly timeWindow: TimeWindow | null;
  readonly preset: TimeWindowPreset | null;
  readonly customFrom: string | undefined;
  readonly customTo: string | undefined;
  resolve: (fallback: TimeWindow) => TimeWindow;
  resolveCurrent: () => TimeWindow | null;
  selectPreset: (preset: TimeWindowPreset) => void;
  selectCustom: (from: string, to: string) => void;
}

export function useTimeWindow(
  defaultWindow: Accessor<TimeWindow | undefined>,
): TimeWindowController {
  const location = useLocation();
  const navigate = useNavigate();
  const [searchParams, setSearchParams] = useUrlSearchParams();
  const [nextPresetRefreshAt, setNextPresetRefreshAt] = createSignal(nextLocalMidnight());

  const search = createMemo(() => searchParams().toString());
  const hasRange = createMemo(() => searchParams().has("range"));
  const selectedRangeSearch = createMemo(() =>
    hasRange() ? selectedTimeWindowSearch(searchParams()) : null,
  );

  const selectionMemory = createMemo<{ pathname: string; rangeSearch: string | null }>((prev) => {
    const pathname = location.pathname;
    const rangeSearch = selectedRangeSearch();
    if (!prev) {
      return { pathname, rangeSearch };
    }
    if (rangeSearch !== null && (prev.pathname !== pathname || prev.rangeSearch !== rangeSearch)) {
      return { pathname, rangeSearch };
    }
    return prev;
  });

  const pathChanged = createMemo(() => selectionMemory().pathname !== location.pathname);

  const effectiveSearch = createMemo(() => {
    const currentSearch = search();
    const rememberedRange = selectionMemory().rangeSearch;
    if (hasRange() || !pathChanged() || !rememberedRange) {
      return currentSearch;
    }
    const next = new URLSearchParams(currentSearch);
    const remembered = new URLSearchParams(rememberedRange);
    for (const [key, value] of remembered) {
      next.set(key, value);
    }
    return next.toString();
  });

  const selectedWindowSearch = createMemo(() =>
    selectedTimeWindowSearch(new URLSearchParams(effectiveSearch())),
  );
  const selectedWindowParams = createMemo(() => new URLSearchParams(selectedWindowSearch()));

  createEffect(
    () => ({
      effective: effectiveSearch(),
      current: search(),
      pathname: location.pathname,
      hash: location.hash,
      state: location.state,
    }),
    ({ effective, current, pathname, hash, state }) => {
      if (effective !== current) {
        navigate(`${pathname}${effective ? `?${effective}` : ""}${hash}`, {
          replace: true,
          state,
        });
      }
    },
  );

  const resolved = createMemo(() => {
    const fallback = defaultWindow();
    return fallback
      ? resolveTimeWindow(
          selectedWindowParams(),
          fallback,
          currentLocalDayEnd(nextPresetRefreshAt()),
        )
      : null;
  });

  const resolve = (fallback: TimeWindow) =>
    resolveTimeWindow(selectedWindowParams(), fallback).window;

  const resolveCurrent = () => {
    const fallback = defaultWindow();
    return fallback ? resolve(fallback) : null;
  };

  const rollingRefreshTarget = createMemo(() =>
    isRollingPreset(resolved()?.preset ?? null) ? nextPresetRefreshAt() : null,
  );

  createEffect(rollingRefreshTarget, (refreshAt) => {
    if (refreshAt === null) return;
    const delay = Math.max(0, refreshAt - Date.now());
    const timer = window.setTimeout(() => {
      setNextPresetRefreshAt(nextLocalMidnight());
    }, delay);
    return () => window.clearTimeout(timer);
  });

  const selectPreset = (preset: TimeWindowPreset) =>
    setSearchParams(writeTimeWindowPreset(new URLSearchParams(search()), preset), {
      state: location.state,
    });

  const selectCustom = (from: string, to: string) =>
    setSearchParams(writeCustomTimeWindow(new URLSearchParams(search()), from, to), {
      state: location.state,
    });

  return {
    get timeWindow() {
      return resolved()?.window ?? null;
    },
    get preset() {
      return resolved()?.preset ?? null;
    },
    get customFrom() {
      return resolved()?.customFrom;
    },
    get customTo() {
      return resolved()?.customTo;
    },
    resolve,
    resolveCurrent,
    selectPreset,
    selectCustom,
  };
}
