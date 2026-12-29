import { Show, createEffect, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { cn } from "../../lib/utils";

type SplitResult = { head: string; tail: string } | null;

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
      if (!headText) return;
      const el = headEl;
      if (!el) return;

      let active = true;
      const measure = () => {
        if (!active) return;
        const width = measureIntrinsicWidth(el);
        if (width !== null) {
          setHeadWidthPx((current) => (current === width ? current : width));
        }
      };

      measure();
      void document.fonts?.ready.then(measure);
      return () => {
        active = false;
      };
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
