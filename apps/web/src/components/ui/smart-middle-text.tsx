import { Show, createEffect, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { cn } from "../../lib/utils";

type SplitResult = { head: string; tail: string } | null;

// Heads of 8+ characters are always wider than 2.5ch in both mono and proportional fonts,
// so min(headWidth, 2.5ch) resolves to 2.5ch without DOM measurement.
const SHORT_HEAD_MEASURE_THRESHOLD = 8;

function splitPath(value: string, trailingSegments: 1 | 2): SplitResult {
  const separator = value.includes("/") ? "/" : value.includes("\\") ? "\\" : null;
  if (!separator) return null;

  let index = value.length;
  for (let count = 0; count < trailingSegments; count += 1) {
    const prev = value.lastIndexOf(separator, index - 1);
    if (prev <= 0) break;
    index = prev;
  }

  if (index <= 0 || index >= value.length - 1) return null;
  return { head: value.slice(0, index), tail: value.slice(index) };
}

function splitModelSuffix(value: string): SplitResult {
  if (value.length <= 16) return null;
  const lastDash = value.lastIndexOf("-");
  if (lastDash > 6 && value.length - lastDash <= 10) {
    return { head: value.slice(0, lastDash), tail: value.slice(lastDash) };
  }
  return { head: value.slice(0, -6), tail: value.slice(-6) };
}

function measureIntrinsicWidth(element: HTMLElement): number | null {
  if (element.getClientRects().length === 0) return null;
  if (typeof document.createRange === "function") {
    const range = document.createRange();
    range.selectNodeContents(element);
    return range.getBoundingClientRect().width;
  }
  return element.scrollWidth;
}

const pendingMeasures = new Map<HTMLElement, (width: number) => void>();
const fontReadyTargets = new Map<HTMLElement, (width: number) => void>();
let measureRafId = 0;
let fontsReadyBound = false;

function flushPendingMeasures(): void {
  measureRafId = 0;
  if (pendingMeasures.size === 0) return;

  const entries = Array.from(pendingMeasures.entries());
  pendingMeasures.clear();

  // Phase 1: Batch all DOM reads before any reactive signal writes.
  const results: Array<{ apply: (width: number) => void; width: number }> = [];
  for (let i = 0; i < entries.length; i += 1) {
    const [el, apply] = entries[i]!;
    if (!el.isConnected) continue;
    const width = measureIntrinsicWidth(el);
    if (width !== null) results.push({ apply, width });
  }

  // Phase 2: Apply all writes after reads finish.
  for (let i = 0; i < results.length; i += 1) {
    const item = results[i]!;
    item.apply(item.width);
  }
}

function enqueueBatchedMeasure(el: HTMLElement, apply: (width: number) => void): void {
  pendingMeasures.set(el, apply);
  if (measureRafId || typeof window === "undefined") return;
  measureRafId = window.requestAnimationFrame(flushPendingMeasures);
}

function subscribeShortHeadMeasure(el: HTMLElement, apply: (width: number) => void): () => void {
  enqueueBatchedMeasure(el, apply);

  const waitingForFonts =
    typeof document !== "undefined" &&
    Boolean(document.fonts?.ready) &&
    document.fonts.status !== "loaded";

  if (waitingForFonts) {
    fontReadyTargets.set(el, apply);
    if (!fontsReadyBound) {
      fontsReadyBound = true;
      void document.fonts.ready.then(() => {
        fontsReadyBound = false;
        const targets = Array.from(fontReadyTargets.entries());
        fontReadyTargets.clear();
        for (let i = 0; i < targets.length; i += 1) {
          const [target, cb] = targets[i]!;
          enqueueBatchedMeasure(target, cb);
        }
      });
    }
  }

  return () => {
    pendingMeasures.delete(el);
    fontReadyTargets.delete(el);
  };
}

export function SmartMiddleText(props: {
  value: string;
  mode?: "path" | "suffix";
  trailingSegments?: 1 | 2;
  emphasizeTail?: boolean;
  class?: string;
}): JSX.Element {
  const split = createMemo(() =>
    (props.mode ?? "path") === "path"
      ? splitPath(props.value, props.trailingSegments ?? 1)
      : splitModelSuffix(props.value),
  );
  let headEl: HTMLSpanElement | undefined;
  const [headWidthPx, setHeadWidthPx] = createSignal<number | null>(null);

  createEffect(
    () => ({ headText: split()?.head ?? null, className: props.class }),
    ({ headText }) => {
      if (!headText || headText.length >= SHORT_HEAD_MEASURE_THRESHOLD) {
        setHeadWidthPx(null);
        return;
      }
      const el = headEl;
      if (!el) return;
      return subscribeShortHeadMeasure(el, (width) => {
        setHeadWidthPx((current) => (current === width ? current : width));
      });
    },
  );

  const tailMaxWidth = () => {
    const width = headWidthPx();
    return width !== null ? `calc(100% - min(${width}px, 2.5ch))` : "calc(100% - 2.5ch)";
  };

  return (
    <Show
      when={split()}
      fallback={
        <span data-overflow-check="" class={cn("block min-w-0 truncate", props.class)}>
          {props.value}
        </span>
      }
    >
      {(parts) => (
        <span
          class={cn(
            "flex w-full max-w-full min-w-0 overflow-hidden whitespace-nowrap",
            props.class,
          )}
        >
          <span
            ref={(el) => {
              headEl = el;
            }}
            data-overflow-check=""
            class="min-w-0 flex-initial truncate"
          >
            {parts().head}
          </span>
          <span
            data-overflow-check=""
            style={{ "max-width": tailMaxWidth() }}
            class={cn(
              "min-w-0 shrink-0 truncate whitespace-nowrap",
              props.emphasizeTail && "font-medium text-[var(--console-text)]",
            )}
          >
            {parts().tail}
          </span>
        </span>
      )}
    </Show>
  );
}
