import { For, Show, createEffect, createMemo, createSignal, untrack } from "solid-js";
import type { JSX } from "@solidjs/web";
import { formatInt } from "../../lib/format";
import { cn } from "../../lib/utils";

const MORPH_CLEANUP_MS = 360;
const SLIDE_CLEANUP_MS = 270;
const ODOMETER_DURATION_MS = 620;
const ODOMETER_STAGGER_MS = 45;
const DIGIT_ROW_HEIGHT_PX = 16;
const DIGITS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] as const;

function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

function shouldSkipMotion(): boolean {
  return prefersReducedMotion() || (typeof document !== "undefined" && document.hidden);
}

function expoOut(t: number): number {
  return t >= 1 ? 1 : 1 - Math.pow(2, -10 * t);
}

export function compactUnitKey(value: number): "B" | "M" | "k" | "" {
  if (value >= 1_000_000_000) return "B";
  if (value >= 1_000_000) return "M";
  if (value >= 1_000) return "k";
  return "";
}

function createAnimatedBoxWidth(
  getEl: () => HTMLSpanElement | undefined,
  triggerKey: () => number,
  durationMs: number,
): void {
  let prevWidth: number | null = null;

  createEffect(
    () => triggerKey(),
    (key) => {
      const el = getEl();
      if (!el) return;
      if (key === 0 || prevWidth === null || shouldSkipMotion()) {
        el.style.transition = "";
        el.style.width = "";
        prevWidth = Math.ceil(el.getBoundingClientRect().width);
        return;
      }

      el.style.transition = "none";
      el.style.width = "auto";
      const nextWidth = Math.ceil(el.getBoundingClientRect().width);
      const fromWidth = prevWidth;
      prevWidth = nextWidth;

      if (fromWidth <= 0 || nextWidth <= 0 || fromWidth === nextWidth) {
        el.style.width = "";
        return;
      }

      el.style.width = `${fromWidth}px`;
      void el.offsetWidth;
      el.style.transition = `width ${durationMs}ms cubic-bezier(0.4, 0, 0.2, 1)`;
      el.style.width = `${nextWidth}px`;

      const timer = window.setTimeout(() => {
        const currentEl = getEl();
        if (currentEl) {
          currentEl.style.transition = "none";
          currentEl.style.width = "";
        }
      }, durationMs + 30);
      return () => window.clearTimeout(timer);
    },
  );
}

interface MorphState {
  current: string;
  ghost: string | null;
  seq: number;
}

export function MorphText(props: {
  text: string;
  align?: "left" | "center";
  class?: string;
}): JSX.Element {
  let wrapEl: HTMLSpanElement | undefined;
  const [state, setState] = createSignal<MorphState>({
    current: untrack(() => props.text),
    ghost: null,
    seq: 0,
  });

  createEffect(
    () => props.text,
    (nextText) => {
      setState((current) => {
        if (current.current === nextText) return current;
        return shouldSkipMotion()
          ? { current: nextText, ghost: null, seq: current.seq }
          : { current: nextText, ghost: current.current, seq: current.seq + 1 };
      });
    },
  );

  createEffect(
    () => {
      const s = state();
      return s.ghost === null ? null : s.seq;
    },
    (activeSeq) => {
      if (activeSeq === null) return;
      const timer = window.setTimeout(() => {
        setState((prev) => (prev.seq === activeSeq ? { ...prev, ghost: null } : prev));
      }, MORPH_CLEANUP_MS);
      return () => window.clearTimeout(timer);
    },
  );

  createAnimatedBoxWidth(
    () => wrapEl,
    () => state().seq,
    320,
  );

  const activeMorph = () => {
    const s = state();
    return s.ghost === null ? null : s;
  };

  return (
    <span
      ref={(el) => {
        wrapEl = el;
      }}
      class={cn("nt-morph-wrap", props.align === "center" && "is-center", props.class)}
    >
      <Show
        when={activeMorph()}
        keyed
        fallback={<span class="nt-morph-current">{state().current}</span>}
      >
        {(morph) => (
          <>
            <span class="nt-morph-current nt-morph-in">{morph.current}</span>
            <span aria-hidden="true" class="nt-morph-ghost nt-morph-out">
              {morph.ghost}
            </span>
          </>
        )}
      </Show>
    </span>
  );
}

/**
 * Console KPI transition: settles immediately on first render (no 0 -> target climb),
 * runs an interruptible expo-out count-up when values change within the same unit,
 * and falls back to Blur morph when crossing unit boundaries (e.g. k <-> M <-> B).
 */
export function AnimatedMetricValue(props: {
  value: number;
  format: (value: number) => string;
  unitKey?: string;
  durationMs?: number;
  class?: string;
}): JSX.Element {
  let wrapEl: HTMLSpanElement | undefined;
  const initial = untrack(() => ({
    value: props.value,
    unitKey: props.unitKey,
    text: props.format(props.value),
  }));
  let displayedNum = initial.value;
  let committed = { value: initial.value, unitKey: initial.unitKey };
  let rafId = 0;

  const [displayText, setDisplayText] = createSignal(initial.text);
  const [morphGhost, setMorphGhost] = createSignal<{ text: string; seq: number } | null>(null);

  createEffect(
    () => ({
      value: props.value,
      format: props.format,
      formattedTarget: props.format(props.value),
      unitKey: props.unitKey,
      durationMs: props.durationMs ?? 520,
    }),
    ({ value, format, formattedTarget, unitKey, durationMs }) => {
      const prev = committed;
      if (prev.value === value && prev.unitKey === unitKey) {
        // Locale or formatter changed without a numeric transition: refresh immediately.
        setDisplayText(formattedTarget);
        return;
      }

      window.cancelAnimationFrame(rafId);
      const prevText = format(displayedNum);
      committed = { value, unitKey };

      if (shouldSkipMotion() || !Number.isFinite(value) || !Number.isFinite(displayedNum)) {
        displayedNum = value;
        setMorphGhost(null);
        setDisplayText(formattedTarget);
        return;
      }

      if (unitKey !== undefined && prev.unitKey !== undefined && prev.unitKey !== unitKey) {
        displayedNum = value;
        setDisplayText(formattedTarget);
        if (prevText !== formattedTarget) {
          setMorphGhost((current) => ({ text: prevText, seq: (current?.seq ?? 0) + 1 }));
        }
        return;
      }

      const from = displayedNum;
      const to = value;
      setMorphGhost(null);

      if (Math.abs(to - from) < 1e-9) {
        displayedNum = to;
        setDisplayText(formattedTarget);
        return;
      }

      const startTime = performance.now();
      const tick = (now: number) => {
        if (document.hidden) {
          displayedNum = to;
          setDisplayText(format(to));
          return;
        }
        const progress = Math.min(1, (now - startTime) / durationMs);
        const current = from + (to - from) * expoOut(progress);
        displayedNum = current;
        setDisplayText(format(current));
        if (progress < 1) {
          rafId = window.requestAnimationFrame(tick);
        } else {
          displayedNum = to;
          setDisplayText(format(to));
        }
      };
      rafId = window.requestAnimationFrame(tick);

      return () => window.cancelAnimationFrame(rafId);
    },
  );

  createEffect(
    () => morphGhost(),
    (ghost) => {
      if (!ghost) return;
      const activeSeq = ghost.seq;
      const timer = window.setTimeout(() => {
        setMorphGhost((current) => (current?.seq === activeSeq ? null : current));
      }, MORPH_CLEANUP_MS);
      return () => window.clearTimeout(timer);
    },
  );

  createAnimatedBoxWidth(
    () => wrapEl,
    () => morphGhost()?.seq ?? 0,
    320,
  );

  return (
    <span
      ref={(el) => {
        wrapEl = el;
      }}
      class={cn("nt-morph-wrap", props.class)}
    >
      <Show
        when={morphGhost()}
        keyed
        fallback={<span class="nt-morph-current">{displayText()}</span>}
      >
        {(ghost) => (
          <>
            <span class="nt-morph-current nt-morph-in">{displayText()}</span>
            <span aria-hidden="true" class="nt-morph-ghost nt-morph-out">
              {ghost.text}
            </span>
          </>
        )}
      </Show>
    </span>
  );
}

interface SlideState {
  value: number;
  ghost: number | null;
  direction: 1 | -1;
  seq: number;
}

export function SlideNumber(props: {
  value: number;
  align?: "right" | "center";
  class?: string;
}): JSX.Element {
  let wellEl: HTMLSpanElement | undefined;
  const [state, setState] = createSignal<SlideState>({
    value: untrack(() => props.value),
    ghost: null,
    direction: 1,
    seq: 0,
  });

  createEffect(
    () => props.value,
    (nextValue) => {
      setState((current) => {
        if (current.value === nextValue) return current;
        return shouldSkipMotion()
          ? { value: nextValue, ghost: null, direction: 1, seq: current.seq }
          : {
              value: nextValue,
              ghost: current.value,
              direction: nextValue > current.value ? 1 : -1,
              seq: current.seq + 1,
            };
      });
    },
  );

  createEffect(
    () => {
      const s = state();
      return s.ghost === null ? null : s.seq;
    },
    (activeSeq) => {
      if (activeSeq === null) return;
      const timer = window.setTimeout(() => {
        setState((prev) => (prev.seq === activeSeq ? { ...prev, ghost: null } : prev));
      }, SLIDE_CLEANUP_MS);
      return () => window.clearTimeout(timer);
    },
  );

  createAnimatedBoxWidth(
    () => wellEl,
    () => state().seq,
    240,
  );

  const activeSlide = () => {
    const s = state();
    return s.ghost === null ? null : s;
  };

  return (
    <span
      ref={(el) => {
        wellEl = el;
      }}
      class={cn("nt-slide-well", props.align === "center" && "is-center", props.class)}
    >
      <Show
        when={activeSlide()}
        keyed
        fallback={<span class="nt-slide-current">{state().value}</span>}
      >
        {(slide) => {
          const inClass = slide.direction > 0 ? "nt-slide-in-up" : "nt-slide-in-dn";
          const outClass = slide.direction > 0 ? "nt-slide-out-up" : "nt-slide-out-dn";
          return (
            <>
              <span class={cn("nt-slide-current", inClass)}>{slide.value}</span>
              <span aria-hidden="true" class={cn("nt-slide-ghost", outClass)}>
                {slide.ghost}
              </span>
            </>
          );
        }}
      </Show>
    </span>
  );
}

interface OdometerRoll {
  fromText: string;
  toText: string;
  seq: number;
}

/**
 * Rolls only changed digits from right to left on idle live-sync updates.
 * Renders plain text at rest and whenever `disabled` is true (e.g. during active scans),
 * so copying and screen readers always read the clean formatted value.
 */
export function OdometerNumber(props: {
  value: number;
  disabled?: boolean;
  class?: string;
}): JSX.Element {
  const formatted = createMemo(() => formatInt(props.value));
  let prev = untrack(() => ({ value: props.value, formatted: formatted() }));
  const [roll, setRoll] = createSignal<OdometerRoll | null>(null);
  const [rollActive, setRollActive] = createSignal(false);

  createEffect(
    () => ({
      value: props.value,
      formatted: formatted(),
      disabled: props.disabled ?? false,
    }),
    ({ value, formatted: nextFormatted, disabled }) => {
      if (prev.value !== value || prev.formatted !== nextFormatted) {
        const previousFormatted = prev.formatted;
        const valueChanged = prev.value !== value;
        prev = { value, formatted: nextFormatted };
        if (!valueChanged || disabled || shouldSkipMotion()) {
          if (roll() !== null) {
            setRoll(null);
            setRollActive(false);
          }
        } else {
          setRollActive(false);
          setRoll((current) => ({
            fromText: previousFormatted,
            toText: nextFormatted,
            seq: (current?.seq ?? 0) + 1,
          }));
        }
      } else if (disabled && roll() !== null) {
        setRoll(null);
        setRollActive(false);
      }
    },
  );

  createEffect(
    () => ({ currentRoll: roll(), active: rollActive() }),
    ({ currentRoll, active }) => {
      if (!currentRoll) return;
      if (!active) {
        const activeSeq = currentRoll.seq;
        const frame = window.requestAnimationFrame(() => {
          if (roll()?.seq === activeSeq) setRollActive(true);
        });
        return () => window.cancelAnimationFrame(frame);
      }

      const activeSeq = currentRoll.seq;
      const digitCount = currentRoll.toText.replace(/\D/g, "").length;
      const totalMs = ODOMETER_DURATION_MS + Math.max(0, digitCount - 1) * ODOMETER_STAGGER_MS + 60;
      const timer = window.setTimeout(() => {
        if (roll()?.seq === activeSeq) {
          setRoll(null);
          setRollActive(false);
        }
      }, totalMs);
      return () => window.clearTimeout(timer);
    },
  );

  const activeRoll = () => (props.disabled ? null : roll());

  return (
    <Show
      when={activeRoll()}
      keyed
      fallback={<span class={cn("tabular-nums", props.class)}>{formatted()}</span>}
    >
      {(currentRoll) => {
        const fromChars = [...currentRoll.fromText];
        const toChars = [...currentRoll.toText];
        const padOffset = toChars.length - fromChars.length;
        let changedFromRight = 0;
        const delays = Array.from({ length: toChars.length }, () => 0);

        for (let index = toChars.length - 1; index >= 0; index -= 1) {
          const targetChar = toChars[index]!;
          const sourceChar = index - padOffset >= 0 ? fromChars[index - padOffset] : "0";
          if (/\d/.test(targetChar) && targetChar !== sourceChar) {
            delays[index] = changedFromRight * ODOMETER_STAGGER_MS;
            changedFromRight += 1;
          }
        }

        const columns = toChars.map((targetChar, index) => {
          const isDigit = /\d/.test(targetChar);
          const sourceChar = index - padOffset >= 0 ? fromChars[index - padOffset] : "0";
          const fromDigit = sourceChar && /\d/.test(sourceChar) ? Number(sourceChar) : 0;
          const toDigit = isDigit ? Number(targetChar) : 0;
          return {
            targetChar,
            isDigit,
            fromDigit,
            toDigit,
            delayMs: delays[index] ?? 0,
          };
        });

        return (
          <span class={cn("inline-flex items-baseline tabular-nums", props.class)}>
            <span class="sr-only">{currentRoll.toText}</span>
            <span aria-hidden="true" class="nt-odo-wrap">
              <For each={columns}>
                {(col) => (
                  <Show
                    when={col.isDigit}
                    fallback={<span class="nt-odo-sep">{col.targetChar}</span>}
                  >
                    <span class="nt-odo-col">
                      <span
                        class="nt-odo-strip"
                        style={{
                          transform: `translateY(${-(rollActive() ? col.toDigit : col.fromDigit) * DIGIT_ROW_HEIGHT_PX}px)`,
                          transition:
                            rollActive() && col.fromDigit !== col.toDigit
                              ? `transform ${ODOMETER_DURATION_MS}ms cubic-bezier(0.22, 1.18, 0.36, 1) ${col.delayMs}ms`
                              : "none",
                        }}
                      >
                        <For each={DIGITS}>{(digit) => <span>{digit}</span>}</For>
                      </span>
                    </span>
                  </Show>
                )}
              </For>
            </span>
          </span>
        );
      }}
    </Show>
  );
}
