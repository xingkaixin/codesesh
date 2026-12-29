import type { JSX } from "@solidjs/web";

export function Kbd(props: { children: JSX.Element }): JSX.Element {
  return (
    <kbd class="inline-flex h-[18px] items-center rounded-[4px] border border-b-2 border-[var(--console-border)] bg-[var(--console-surface)] px-[5px] font-sans text-[10px] font-semibold text-[var(--console-muted)]">
      {props.children}
    </kbd>
  );
}
