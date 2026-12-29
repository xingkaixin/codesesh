import { Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import { useNodeClock, useNodes } from "../../hooks/useNodes";
import { t } from "../../i18n/translate";
import { cn } from "../../lib/utils";
import { summarizeHubNodes } from "./node-status";

/**
 * Surfaces degraded, offline, or unreachable Hub worker status in the main view
 * whenever the sidebar footer is hidden (collapsed desktop sidebar or narrow viewport).
 */
export function HubStatusNotice(props: {
  sidebarCollapsed: boolean;
  onManage: () => void;
}): JSX.Element {
  const nodes = useNodes();
  const now = useNodeClock();
  const summary = createMemo(() => summarizeHubNodes(nodes.data?.nodes, now(), nodes.isError));
  const visible = createMemo(() => {
    const current = summary();
    return current.health !== "healthy" && current.health !== "loading";
  });
  const isErrorTone = createMemo(() => {
    const health = summary().health;
    return health === "error" || health === "offline";
  });
  const label = createMemo(() => {
    const current = summary();
    return current.health === "error"
      ? t("Node status unavailable")
      : t("Source nodes {0}/{1} online", [current.onlineCount, current.activeCount]);
  });

  return (
    <Show when={visible()}>
      <div
        role={isErrorTone() ? "alert" : "status"}
        class={cn(
          "inline-flex w-fit max-w-full flex-wrap items-center gap-2 rounded-[10px] border px-2.5 py-1.5 text-xs shadow-[var(--shadow-overlay)]",
          isErrorTone()
            ? "border-[var(--console-error-border)] bg-[var(--console-error-bg)] text-[var(--console-error)]"
            : "border-[var(--console-warning-border)] bg-[var(--console-warning-bg)] text-[var(--console-warning)]",
          !props.sidebarCollapsed && "min-[1025px]:hidden",
        )}
      >
        <span class="console-mono font-medium">{label()}</span>
        <Show when={summary().attentionCount > 0}>
          <span class="tabular-nums">{t("{0} need attention", [summary().attentionCount])}</span>
        </Show>
        <button
          type="button"
          onClick={() => props.onManage()}
          aria-haspopup="dialog"
          class="font-medium underline underline-offset-2 hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          {t("Manage")}
        </button>
      </div>
    </Show>
  );
}
