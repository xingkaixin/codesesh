import { For, Show } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { renderHighlightedText } from "../HighlightedText";
import { Check, Circle, CircleDashed, X } from "../ui/icons";
import type { TaskListItem } from "./types";

const STATUS_META = {
  completed: { Icon: Check, label: "Done", toneClass: "text-[var(--console-success)]" },
  error: { Icon: X, label: "Failed", toneClass: "text-[var(--console-error)]" },
  in_progress: {
    Icon: CircleDashed,
    label: "In progress",
    toneClass: "text-[var(--console-warning)]",
  },
  pending: { Icon: Circle, label: "Pending", toneClass: "text-[var(--console-muted)]" },
} as const;

export function TaskListOutput(props: {
  items: TaskListItem[];
  highlightQuery?: string;
}): JSX.Element {
  return (
    <ol class="overflow-hidden rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)]">
      <For each={props.items}>
        {(item) => {
          const meta = STATUS_META[item.status];
          return (
            <li class="flex gap-3 border-b border-[var(--console-border)] px-3 py-2.5 last:border-b-0">
              <meta.Icon class={`mt-0.5 size-3.5 shrink-0 ${meta.toneClass}`} />
              <div class="min-w-0 flex-1">
                <div class="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
                  <span class="text-xs font-medium leading-relaxed text-[var(--console-text)]">
                    {renderHighlightedText(item.label, props.highlightQuery)}
                  </span>
                  <span
                    class={`console-mono text-[10px] uppercase tracking-wide ${meta.toneClass}`}
                  >
                    {t(meta.label)}
                  </span>
                </div>
                <Show when={item.detail}>
                  {(detail) => (
                    <p class="mt-1 text-xs leading-relaxed text-[var(--console-muted)]">
                      {renderHighlightedText(detail(), props.highlightQuery)}
                    </p>
                  )}
                </Show>
              </div>
            </li>
          );
        }}
      </For>
    </ol>
  );
}
