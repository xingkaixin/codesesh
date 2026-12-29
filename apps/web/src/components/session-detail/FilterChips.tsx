/**
 * The active-filter row above the message stream. Chips are the deviation from
 * "everything on", so the row disappears once no tool is filtered out.
 */
import { For, Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { X } from "../ui/icons";
import { deriveActiveChips, type SessionFilterState } from "./filter-state";
import { TOC_CONTENT_FILTER_IDS, type SessionDetailToc, type TocContentFilterId } from "./toc";
import type { SessionFilterActions } from "./useSessionFilters";

const CONTENT_SHORT_LABEL: Record<TocContentFilterId, string> = {
  user: "You",
  agent_message: "Reply",
  thinking: "Thinking",
  plan: "Plan",
};

export function countActiveFilterChips(toc: SessionDetailToc, state: SessionFilterState) {
  return deriveActiveChips(toc, state).length;
}

export function SessionFilterChips(props: {
  toc: SessionDetailToc;
  state: SessionFilterState;
  actions: SessionFilterActions;
}): JSX.Element {
  const chips = createMemo(() => deriveActiveChips(props.toc, props.state));
  const contentSummary = createMemo(() =>
    TOC_CONTENT_FILTER_IDS.filter(
      (id) => props.toc.counts[id] > 0 && !props.state.excluded.has(id),
    ).map((id) => t(CONTENT_SHORT_LABEL[id])),
  );

  return (
    <Show when={chips().length > 0}>
      <div class="hidden flex-wrap items-center gap-1.5 min-[1025px]:flex">
        <For each={chips()} keyed={(chip) => chip.id}>
          {(chip) => (
            <span class="inline-flex h-[26px] items-center gap-1 rounded-full border border-[var(--console-border)] bg-[var(--console-surface)] pr-1 pl-2.5 text-xs whitespace-nowrap text-[var(--console-muted)]">
              {t("Tool ·")}{" "}
              <b class="console-mono font-medium text-[var(--console-text)]">{chip().label}</b>
              <button
                type="button"
                aria-label={t("Remove filter {0}", [chip().label])}
                onClick={() => props.actions.toggleTool(chip().id)}
                class="motion-hover inline-flex size-[18px] items-center justify-center rounded-full hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
              >
                <X class="size-3" />
              </button>
            </span>
          )}
        </For>
        <Show when={contentSummary().length > 0}>
          <span class="inline-flex h-[26px] items-center rounded-full border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 text-xs whitespace-nowrap text-[var(--console-muted)]">
            + {contentSummary().join(" / ")}
          </span>
        </Show>
      </div>
    </Show>
  );
}
