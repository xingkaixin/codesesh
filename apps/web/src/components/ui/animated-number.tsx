import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { formatInt } from "../../lib/format";
import { cn } from "../../lib/utils";

const MORPH_CLEANUP_MS = 360;
const SLIDE_CLEANUP_MS = 270;
const ODOMETER_DURATION_MS = 620;
const ODOMETER_STAGGER_MS = 45;
const DIGIT_ROW_HEIGHT_PX = 16;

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

function useAnimatedBoxWidth(
  ref: React.RefObject<HTMLSpanElement | null>,
  triggerKey: number,
  durationMs: number,
): void {
  const prevWidthRef = useRef<number | null>(null);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const prevWidth = prevWidthRef.current;
    if (triggerKey === 0 || prevWidth === null || shouldSkipMotion()) {
      el.style.transition = "";
      el.style.width = "";
      prevWidthRef.current = Math.ceil(el.getBoundingClientRect().width);
      return;
    }

    el.style.transition = "none";
    el.style.width = "auto";
    const nextWidth = Math.ceil(el.getBoundingClientRect().width);
    prevWidthRef.current = nextWidth;

    if (prevWidth <= 0 || nextWidth <= 0 || prevWidth === nextWidth) {
      el.style.width = "";
      return;
    }

    el.style.width = `${prevWidth}px`;
    void el.offsetWidth;
    el.style.transition = `width ${durationMs}ms cubic-bezier(0.4, 0, 0.2, 1)`;
    el.style.width = `${nextWidth}px`;

    const timer = window.setTimeout(() => {
      if (ref.current) {
        ref.current.style.transition = "none";
        ref.current.style.width = "";
      }
    }, durationMs + 30);
    return () => window.clearTimeout(timer);
  }, [durationMs, ref, triggerKey]);
}

interface MorphState {
  current: string;
  ghost: string | null;
  seq: number;
}

export function MorphText({
  text,
  align = "left",
  className,
}: {
  text: string;
  align?: "left" | "center";
  className?: string;
}) {
  const wrapRef = useRef<HTMLSpanElement | null>(null);
  const [state, setState] = useState<MorphState>(() => ({ current: text, ghost: null, seq: 0 }));

  if (state.current !== text) {
    setState(
      shouldSkipMotion()
        ? { current: text, ghost: null, seq: state.seq }
        : { current: text, ghost: state.current, seq: state.seq + 1 },
    );
  }

  useEffect(() => {
    if (state.ghost === null) return;
    const activeSeq = state.seq;
    const timer = window.setTimeout(() => {
      setState((prev) => (prev.seq === activeSeq ? { ...prev, ghost: null } : prev));
    }, MORPH_CLEANUP_MS);
    return () => window.clearTimeout(timer);
  }, [state.ghost, state.seq]);

  useAnimatedBoxWidth(wrapRef, state.seq, 320);

  if (state.ghost === null) {
    return (
      <span
        ref={wrapRef}
        className={cn("nt-morph-wrap", align === "center" && "is-center", className)}
      >
        <span className="nt-morph-current">{state.current}</span>
      </span>
    );
  }

  return (
    <span
      ref={wrapRef}
      className={cn("nt-morph-wrap", align === "center" && "is-center", className)}
    >
      <span key={`in-${state.seq}`} className="nt-morph-current nt-morph-in">
        {state.current}
      </span>
      <span key={`out-${state.seq}`} aria-hidden="true" className="nt-morph-ghost nt-morph-out">
        {state.ghost}
      </span>
    </span>
  );
}

/**
 * Console KPI transition: settles immediately on first render (no 0 -> target climb),
 * runs an interruptible expo-out count-up when values change within the same unit,
 * and falls back to Blur morph when crossing unit boundaries (e.g. k <-> M <-> B).
 */
export function AnimatedMetricValue({
  value,
  format,
  unitKey,
  durationMs = 520,
  className,
}: {
  value: number;
  format: (value: number) => string;
  unitKey?: string;
  durationMs?: number;
  className?: string;
}) {
  const wrapRef = useRef<HTMLSpanElement | null>(null);
  const displayedNumRef = useRef(value);
  const committedRef = useRef({ value, unitKey });
  const rafRef = useRef(0);

  const [displayText, setDisplayText] = useState(() => format(value));
  const [morphGhost, setMorphGhost] = useState<{ text: string; seq: number } | null>(null);

  useEffect(() => {
    const prev = committedRef.current;
    if (prev.value === value && prev.unitKey === unitKey) {
      // Locale or formatter changed without a numeric transition: refresh immediately.
      setDisplayText(format(value));
      return;
    }

    window.cancelAnimationFrame(rafRef.current);
    const prevText = format(displayedNumRef.current);
    committedRef.current = { value, unitKey };

    if (
      shouldSkipMotion() ||
      !Number.isFinite(value) ||
      !Number.isFinite(displayedNumRef.current)
    ) {
      displayedNumRef.current = value;
      setMorphGhost(null);
      setDisplayText(format(value));
      return;
    }

    if (unitKey !== undefined && prev.unitKey !== undefined && prev.unitKey !== unitKey) {
      displayedNumRef.current = value;
      const nextText = format(value);
      setDisplayText(nextText);
      if (prevText !== nextText) {
        setMorphGhost((current) => ({ text: prevText, seq: (current?.seq ?? 0) + 1 }));
      }
      return;
    }

    const from = displayedNumRef.current;
    const to = value;
    setMorphGhost(null);

    if (Math.abs(to - from) < 1e-9) {
      displayedNumRef.current = to;
      setDisplayText(format(to));
      return;
    }

    const startTime = performance.now();
    const tick = (now: number) => {
      if (document.hidden) {
        displayedNumRef.current = to;
        setDisplayText(format(to));
        return;
      }
      const progress = Math.min(1, (now - startTime) / durationMs);
      const current = from + (to - from) * expoOut(progress);
      displayedNumRef.current = current;
      setDisplayText(format(current));
      if (progress < 1) {
        rafRef.current = window.requestAnimationFrame(tick);
      } else {
        displayedNumRef.current = to;
        setDisplayText(format(to));
      }
    };
    rafRef.current = window.requestAnimationFrame(tick);

    return () => window.cancelAnimationFrame(rafRef.current);
  }, [durationMs, format, unitKey, value]);

  useEffect(() => {
    if (!morphGhost) return;
    const activeSeq = morphGhost.seq;
    const timer = window.setTimeout(() => {
      setMorphGhost((current) => (current?.seq === activeSeq ? null : current));
    }, MORPH_CLEANUP_MS);
    return () => window.clearTimeout(timer);
  }, [morphGhost]);

  useAnimatedBoxWidth(wrapRef, morphGhost?.seq ?? 0, 320);

  if (!morphGhost) {
    return (
      <span ref={wrapRef} className={cn("nt-morph-wrap", className)}>
        <span className="nt-morph-current">{displayText}</span>
      </span>
    );
  }

  return (
    <span ref={wrapRef} className={cn("nt-morph-wrap", className)}>
      <span key={`in-${morphGhost.seq}`} className="nt-morph-current nt-morph-in">
        {displayText}
      </span>
      <span
        key={`out-${morphGhost.seq}`}
        aria-hidden="true"
        className="nt-morph-ghost nt-morph-out"
      >
        {morphGhost.text}
      </span>
    </span>
  );
}

interface SlideState {
  value: number;
  ghost: number | null;
  direction: 1 | -1;
  seq: number;
}

export function SlideNumber({
  value,
  align = "right",
  className,
}: {
  value: number;
  align?: "right" | "center";
  className?: string;
}) {
  const wellRef = useRef<HTMLSpanElement | null>(null);
  const [state, setState] = useState<SlideState>(() => ({
    value,
    ghost: null,
    direction: 1,
    seq: 0,
  }));

  if (state.value !== value) {
    setState(
      shouldSkipMotion()
        ? { value, ghost: null, direction: 1, seq: state.seq }
        : {
            value,
            ghost: state.value,
            direction: value > state.value ? 1 : -1,
            seq: state.seq + 1,
          },
    );
  }

  useEffect(() => {
    if (state.ghost === null) return;
    const activeSeq = state.seq;
    const timer = window.setTimeout(() => {
      setState((prev) => (prev.seq === activeSeq ? { ...prev, ghost: null } : prev));
    }, SLIDE_CLEANUP_MS);
    return () => window.clearTimeout(timer);
  }, [state.ghost, state.seq]);

  useAnimatedBoxWidth(wellRef, state.seq, 240);

  if (state.ghost === null) {
    return (
      <span
        ref={wellRef}
        className={cn("nt-slide-well", align === "center" && "is-center", className)}
      >
        <span className="nt-slide-current">{state.value}</span>
      </span>
    );
  }

  const inClass = state.direction > 0 ? "nt-slide-in-up" : "nt-slide-in-dn";
  const outClass = state.direction > 0 ? "nt-slide-out-up" : "nt-slide-out-dn";

  return (
    <span
      ref={wellRef}
      className={cn("nt-slide-well", align === "center" && "is-center", className)}
    >
      <span key={`in-${state.seq}`} className={cn("nt-slide-current", inClass)}>
        {state.value}
      </span>
      <span key={`out-${state.seq}`} aria-hidden="true" className={cn("nt-slide-ghost", outClass)}>
        {state.ghost}
      </span>
    </span>
  );
}

interface OdometerRoll {
  fromText: string;
  toText: string;
  active: boolean;
  seq: number;
}

/**
 * Rolls only changed digits from right to left on idle live-sync updates.
 * Renders plain text at rest and whenever `disabled` is true (e.g. during active scans),
 * so copying and screen readers always read the clean formatted value.
 */
export function OdometerNumber({
  value,
  disabled = false,
  className,
}: {
  value: number;
  disabled?: boolean;
  className?: string;
}) {
  const formatted = formatInt(value);
  const [prev, setPrev] = useState({ value, formatted });
  const [roll, setRoll] = useState<OdometerRoll | null>(null);

  if (prev.value !== value || prev.formatted !== formatted) {
    const previousFormatted = prev.formatted;
    const valueChanged = prev.value !== value;
    setPrev({ value, formatted });
    if (!valueChanged || disabled || shouldSkipMotion()) {
      if (roll !== null) setRoll(null);
    } else {
      setRoll({
        fromText: previousFormatted,
        toText: formatted,
        active: false,
        seq: (roll?.seq ?? 0) + 1,
      });
    }
  } else if (disabled && roll !== null) {
    setRoll(null);
  }

  useEffect(() => {
    if (!roll) return;
    if (!roll.active) {
      const frame = window.requestAnimationFrame(() => {
        setRoll((current) => (current?.seq === roll.seq ? { ...current, active: true } : current));
      });
      return () => window.cancelAnimationFrame(frame);
    }

    const digitCount = roll.toText.replace(/\D/g, "").length;
    const totalMs = ODOMETER_DURATION_MS + Math.max(0, digitCount - 1) * ODOMETER_STAGGER_MS + 60;
    const timer = window.setTimeout(() => {
      setRoll((current) => (current?.seq === roll.seq ? null : current));
    }, totalMs);
    return () => window.clearTimeout(timer);
  }, [roll]);

  if (!roll || disabled) {
    return <span className={cn("tabular-nums", className)}>{formatted}</span>;
  }

  const fromChars = [...roll.fromText];
  const toChars = [...roll.toText];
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

  return (
    <span className={cn("inline-flex items-baseline tabular-nums", className)}>
      <span className="sr-only">{roll.toText}</span>
      <span aria-hidden="true" className="nt-odo-wrap">
        {toChars.map((targetChar, index) => {
          if (!/\d/.test(targetChar)) {
            return (
              <span key={`sep-${index}`} className="nt-odo-sep">
                {targetChar}
              </span>
            );
          }
          const sourceChar = index - padOffset >= 0 ? fromChars[index - padOffset] : "0";
          const fromDigit = sourceChar && /\d/.test(sourceChar) ? Number(sourceChar) : 0;
          const toDigit = Number(targetChar);
          const currentDigit = roll.active ? toDigit : fromDigit;
          const delayMs = delays[index] ?? 0;

          return (
            <span key={`col-${toChars.length - index}`} className="nt-odo-col">
              <span
                className="nt-odo-strip"
                style={{
                  transform: `translateY(${-currentDigit * DIGIT_ROW_HEIGHT_PX}px)`,
                  transition:
                    roll.active && fromDigit !== toDigit
                      ? `transform ${ODOMETER_DURATION_MS}ms cubic-bezier(0.22, 1.18, 0.36, 1) ${delayMs}ms`
                      : "none",
                }}
              >
                {Array.from({ length: 10 }, (_, digit) => (
                  <span key={digit}>{digit}</span>
                ))}
              </span>
            </span>
          );
        })}
      </span>
    </span>
  );
}
