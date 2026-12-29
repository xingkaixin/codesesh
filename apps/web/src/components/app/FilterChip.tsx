import type { JSX } from "@solidjs/web";
import { cn } from "../../lib/utils";

export function FilterChip(props: {
  active: boolean;
  mono?: boolean;
  onClick: () => void;
  children: JSX.Element;
}): JSX.Element {
  return (
    <button
      type="button"
      aria-pressed={props.active ? "true" : "false"}
      onClick={() => props.onClick()}
      class={cn(
        "inline-flex h-[26px] items-center gap-1.5 rounded-full border px-2.5 text-[11.5px] whitespace-nowrap motion-hover focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
        props.mono && "console-mono",
        props.active
          ? "border-[var(--brand-line)] bg-[var(--brand-soft)] text-[var(--brand)]"
          : "border-[var(--console-border-strong)] bg-[var(--console-surface)] text-[var(--console-text)] hover:bg-[var(--console-surface-muted)]",
      )}
    >
      {props.children}
    </button>
  );
}
