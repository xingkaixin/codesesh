import type { JSX } from "@solidjs/web";
import type { SourceNode } from "@codesesh/contract";
import { t } from "../../i18n/translate";

export function sourceName(sourceNodeId: string, nodes?: SourceNode[]): string {
  return sourceNodeId === "local"
    ? t("Local source")
    : (nodes?.find((node) => node.id === sourceNodeId)?.name ?? sourceNodeId);
}

export function SourceBadge(props: { sourceNodeId: string; nodes?: SourceNode[] }): JSX.Element {
  return (
    <span
      class="break-all text-xs text-[var(--console-muted)]"
      title={props.sourceNodeId === "local" ? undefined : props.sourceNodeId}
    >
      {t("Source: {0}", [sourceName(props.sourceNodeId, props.nodes)])}
    </span>
  );
}
