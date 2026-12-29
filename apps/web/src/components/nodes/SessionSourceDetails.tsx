import { Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import { useNodes, useNodeClock } from "../../hooks/useNodes";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { sourceName } from "./SourceBadge";
import { nodeStatus } from "./node-status";

const MESSAGES = {
  "Run this command on {0}, in a POSIX-compatible shell.": [
    "请在来源机器 {0} 上使用兼容 POSIX 的终端执行此命令。",
    "接続元の {0} で、POSIX 互換シェルを使用してこのコマンドを実行してください。",
  ],
  "Run this command on the machine running CodeSesh, in a POSIX-compatible shell.": [
    "请在运行 CodeSesh 的机器上使用兼容 POSIX 的终端执行此命令。",
    "CodeSesh を実行しているマシンで、POSIX 互換シェルを使用してこのコマンドを実行してください。",
  ],
  "Source last synced: {0}": ["来源最近同步：{0}", "接続元の最終同期：{0}"],
  "No source sync confirmed yet": ["尚无已确认的来源同步", "接続元の同期はまだ確認されていません"],
} as const;

export function SessionSourceDetails(props: {
  sourceNodeId: string;
  canResume: boolean;
  resumeDescriptionId: string;
}): JSX.Element {
  const locale = useLocale();
  const remote = createMemo(() => props.sourceNodeId !== "local");
  const nodes = useNodes(remote);
  const now = useNodeClock(remote);
  const node = createMemo(() => nodes.data?.nodes.find((item) => item.id === props.sourceNodeId));
  const statusLabel = createMemo(() => {
    const resolved = node();
    return nodes.isError || !resolved ? t("Node status unavailable") : nodeStatus(resolved, now());
  });
  const syncedLabel = createMemo(() => {
    const resolved = node();
    if (!resolved) return null;
    const currentLocale = locale();
    return resolved.lastConfirmedAt != null
      ? t(
          "Source last synced: {0}",
          [new Date(resolved.lastConfirmedAt).toLocaleString(currentLocale)],
          currentLocale,
          MESSAGES,
        )
      : t("No source sync confirmed yet", [], currentLocale, MESSAGES);
  });

  return (
    <Show
      when={remote()}
      fallback={
        // The hero eyebrow already names the local source; the hint only describes the resume button.
        <Show when={props.canResume}>
          <p id={props.resumeDescriptionId} class="sr-only">
            {t(
              "Run this command on the machine running CodeSesh, in a POSIX-compatible shell.",
              [],
              locale(),
              MESSAGES,
            )}
          </p>
        </Show>
      }
    >
      <div class="mt-2 space-y-1 text-xs leading-5 text-[var(--console-muted)]">
        <Show when={props.canResume}>
          <p id={props.resumeDescriptionId} class="break-words">
            {t(
              "Run this command on {0}, in a POSIX-compatible shell.",
              [sourceName(props.sourceNodeId, nodes.data?.nodes)],
              locale(),
              MESSAGES,
            )}
          </p>
        </Show>
        <p>{t("Paths belong to the source machine. Files are not transferred.")}</p>
        <p>
          {statusLabel()}
          <Show when={syncedLabel()}>
            {(label) => (
              <>
                {" · "}
                {label()}
              </>
            )}
          </Show>
        </p>
      </div>
    </Show>
  );
}
