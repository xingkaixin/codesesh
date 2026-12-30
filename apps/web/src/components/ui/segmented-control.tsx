/**
 * The redesign segment switcher (overview scope, chart metric, sub-session mode).
 * A `radiogroup` with roving focus: only the selected segment is tabbable and the
 * arrow keys both move focus and change the selection, per WAI-ARIA radio groups.
 */
import { For, onSettled } from "solid-js";
import type { JSX } from "@solidjs/web";

import { attachFluidHover } from "../../lib/fluid-hover";
import { playSound } from "../../lib/sound";
import { cn } from "../../lib/utils";

export interface SegmentedOption<T extends string> {
  value: T;
  label: JSX.Element;
}

const SIZE_CLASS = {
  sm: "px-2.5 py-[3px] text-[11px]",
  md: "px-3 py-1 text-xs",
} as const;

export function SegmentedControl<T extends string>(props: {
  options: readonly SegmentedOption<T>[];
  value: T;
  onChange: (value: T) => void;
  size?: "sm" | "md";
  fullWidth?: boolean;
  ariaLabel: string;
}): JSX.Element {
  let groupEl: HTMLDivElement | undefined;

  onSettled(() => (groupEl ? attachFluidHover(groupEl) : undefined));

  const size = () => props.size ?? "md";
  const selectedIndex = () => props.options.findIndex((option) => option.value === props.value);
  const focusIndex = () => (selectedIndex() < 0 ? 0 : selectedIndex());

  const selectOption = (index: number) => {
    const nextOption = props.options[index];
    if (!nextOption || nextOption.value === props.value) return;
    playSound("segment.tick", { index });
    props.onChange(nextOption.value);
  };

  const move = (from: number, step: number) => {
    const length = props.options.length;
    if (length === 0) return;
    const next = (from + step + length) % length;
    selectOption(next);
    groupEl?.querySelectorAll<HTMLButtonElement>('[role="radio"]')[next]?.focus();
  };

  return (
    <div
      ref={(el) => {
        groupEl = el;
      }}
      data-fluid-hover="x"
      role="radiogroup"
      aria-label={props.ariaLabel}
      style={
        props.fullWidth
          ? { "grid-template-columns": `repeat(${props.options.length}, minmax(0, 1fr))` }
          : undefined
      }
      class={cn(
        "gap-0.5 rounded-[10px] border border-[var(--console-border)] bg-[var(--console-surface-muted)] p-[3px]",
        props.fullWidth ? "grid w-full" : "inline-flex",
      )}
    >
      <For each={props.options}>
        {(option, index) => {
          const selected = () => index() === selectedIndex();
          return (
            <button
              data-fluid-item=""
              type="button"
              role="radio"
              aria-checked={selected() ? "true" : "false"}
              tabindex={index() === focusIndex() ? 0 : -1}
              onClick={() => selectOption(index())}
              onKeyDown={(event) => {
                if (event.key === "ArrowRight" || event.key === "ArrowDown") {
                  event.preventDefault();
                  move(index(), 1);
                } else if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
                  event.preventDefault();
                  move(index(), -1);
                }
              }}
              class={cn(
                "motion-hover rounded-[7px] font-medium whitespace-nowrap focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                props.fullWidth && "inline-flex min-h-8 w-full items-center justify-center gap-1.5",
                SIZE_CLASS[size()],
                selected()
                  ? "bg-[var(--console-surface)] text-[var(--console-text)] shadow-[var(--shadow-raised)]"
                  : "text-[var(--console-muted)] hover:text-[var(--console-text)]",
              )}
            >
              {option.label}
            </button>
          );
        }}
      </For>
    </div>
  );
}
