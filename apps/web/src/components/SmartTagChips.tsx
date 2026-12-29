import { For, Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { SmartTag } from "@codesesh/contract";
import { t } from "../i18n/translate";
import { cn } from "../lib/utils";

const CHIP_CLASS =
  "inline-flex h-5 items-center gap-[5px] rounded-md bg-[var(--console-surface-muted)] px-[7px] text-[11px] font-medium whitespace-nowrap text-[var(--console-text-secondary)] shadow-[inset_0_0_0_1px_var(--console-border)]";

export function SmartTagChips(props: {
  tags?: SmartTag[];
  limit?: number;
  class?: string;
}): JSX.Element {
  const limit = () => props.limit ?? 4;
  const visible = createMemo(() => (props.tags ?? []).slice(0, limit()));
  const hidden = createMemo(() => (props.tags ?? []).slice(limit()));
  const hiddenLabel = () =>
    hidden()
      .map((tag) => t(tag))
      .join(", ");

  return (
    <Show when={props.tags && props.tags.length > 0}>
      <div class={`flex flex-wrap gap-1 ${props.class ?? ""}`}>
        <For each={visible()}>
          {(tag) => (
            <span class={CHIP_CLASS}>
              {/* SmartTag values double as the --tag-{tag}-bar color names in index.css. */}
              <span
                aria-hidden="true"
                class="size-1.5 shrink-0 rounded-[2px]"
                style={{ background: `var(--tag-${tag}-bar)` }}
              />
              {t(tag)}
            </span>
          )}
        </For>
        <Show when={hidden().length > 0}>
          <span
            title={hiddenLabel()}
            aria-label={hiddenLabel()}
            class={cn(CHIP_CLASS, "console-mono text-[var(--console-muted)]")}
          >
            +{hidden().length}
          </span>
        </Show>
      </div>
    </Show>
  );
}
