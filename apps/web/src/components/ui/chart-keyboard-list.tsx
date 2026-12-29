import { For, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";

import { cn } from "../../lib/utils";

function nextItemIndex(key: string, index: number, lastIndex: number): number | null {
  if (key === "ArrowLeft") return Math.max(0, index - 1);
  if (key === "ArrowRight") return Math.min(lastIndex, index + 1);
  if (key === "Home") return 0;
  if (key === "End") return lastIndex;
  return null;
}

export function ChartKeyboardList(props: {
  label: string;
  itemLabels: readonly string[];
  activeIndex: number | null;
  onActiveIndexChange: (index: number | null) => void;
  onActivate?: (index: number) => void;
  layout: "columns" | "surface";
}): JSX.Element {
  const itemEls: Array<HTMLDivElement | undefined> = [];
  const [rovingIndex, setRovingIndex] = createSignal(0);
  const lastIndex = () => props.itemLabels.length - 1;
  const tabIndex = () => Math.min(rovingIndex(), Math.max(0, lastIndex()));

  const handleKeyDown = (event: KeyboardEvent, index: number) => {
    if (event.key === "Escape") {
      event.preventDefault();
      props.onActiveIndexChange(null);
      return;
    }
    if (props.onActivate && (event.key === "Enter" || event.key === " ")) {
      event.preventDefault();
      props.onActivate(index);
      return;
    }
    const nextIndex = nextItemIndex(event.key, index, lastIndex());
    if (nextIndex === null) return;

    event.preventDefault();
    setRovingIndex(nextIndex);
    itemEls[nextIndex]?.focus();
  };

  return (
    <>
      <div
        role="listbox"
        aria-label={props.label}
        aria-orientation="horizontal"
        class={cn(
          "pointer-events-none absolute inset-0 z-[1]",
          props.layout === "columns" ? "flex" : null,
        )}
        onBlur={(event) => {
          if (
            !(event.relatedTarget instanceof Node) ||
            !event.currentTarget.contains(event.relatedTarget)
          ) {
            props.onActiveIndexChange(null);
          }
        }}
      >
        <For each={props.itemLabels} keyed={false}>
          {(itemLabel, index) => (
            <div
              ref={(element) => {
                itemEls[index] = element;
              }}
              role="option"
              aria-label={itemLabel()}
              aria-selected={props.activeIndex === index ? "true" : "false"}
              tabindex={index === tabIndex() ? 0 : -1}
              class={cn(
                "pointer-events-none focus-visible:outline-2 focus-visible:outline-offset-[-2px] focus-visible:outline-[var(--brand)]",
                props.layout === "columns"
                  ? "h-full min-w-0 flex-1 rounded-sm"
                  : "absolute inset-0 rounded-full",
              )}
              onFocus={() => {
                setRovingIndex(index);
                props.onActiveIndexChange(index);
              }}
              onKeyDown={(event) => handleKeyDown(event, index)}
            />
          )}
        </For>
      </div>
      <span role="status" aria-live="polite" aria-atomic="true" class="sr-only">
        {props.activeIndex === null ? "" : (props.itemLabels[props.activeIndex] ?? "")}
      </span>
    </>
  );
}
