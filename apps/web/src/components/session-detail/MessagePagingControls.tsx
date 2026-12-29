import { Show, createEffect, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { useLocale } from "../../hooks/useLocale";
import type { SessionMessagePaging } from "../../hooks/useSessionDetail";
import { t } from "../../i18n/translate";
import { BusyButtonLabel } from "../ui/stable-button-label";

const MESSAGES = {
  "Loaded {0} of {1} messages": [
    "已加载 {0} / {1} 条消息",
    "{1} 件中 {0} 件のメッセージを読み込みました",
  ],
  "Filters and navigation apply to loaded messages.": [
    "筛选和消息导航仅作用于已加载的消息。",
    "フィルターとメッセージナビゲーションは読み込み済みの内容に適用されます。",
  ],
  "Load more messages": ["加载更多消息", "さらにメッセージを読み込む"],
  "Load from beginning": ["从头加载消息", "先頭から読み込む"],
  "Load all messages": ["加载全部消息", "すべてのメッセージを読み込む"],
  "Loading all messages…": ["正在加载全部消息…", "すべてのメッセージを読み込み中…"],
  "Loading search match…": ["正在加载搜索命中位置…", "検索結果の位置を読み込み中…"],
  "Couldn’t load more messages. Try again.": [
    "无法加载更多消息，请重试。",
    "追加のメッセージを読み込めませんでした。再試行してください。",
  ],
} as const;

const BUTTON_CLASS =
  "rounded-sm border border-[var(--console-border)] px-3 py-1.5 text-[var(--console-text)] hover:bg-[var(--console-surface-muted)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)] disabled:opacity-50";

export function MessagePagingControls(props: {
  loaded: number;
  total: number;
  paging: SessionMessagePaging;
  searchMatchPending?: boolean;
  showLoadAll?: boolean;
}): JSX.Element {
  const locale = useLocale();
  const [loadAll, setLoadAll] = createSignal(false);

  const hasMoreAfter = () => props.paging.hasMoreAfter ?? true;
  const hasEarlier = () => props.paging.hasEarlier ?? false;

  createEffect(
    () => ({
      active: loadAll(),
      failed: props.paging.failed,
      more: hasMoreAfter(),
      loading: props.paging.loading,
      loaded: props.loaded,
      loadMore: props.paging.loadMore,
    }),
    ({ active, failed, more, loading, loadMore }) => {
      if (!active) return;
      if (failed || !more) {
        setLoadAll(false);
        return;
      }
      if (!loading) {
        loadMore();
      }
    },
  );

  return (
    <div class="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-4 text-xs leading-5 text-[var(--console-muted)]">
      <p role="status" class="tabular-nums">
        {t("Loaded {0} of {1} messages", [props.loaded, props.total], locale(), MESSAGES)}
        {props.searchMatchPending && !props.paging.failed
          ? ` · ${t("Loading search match…", [], locale(), MESSAGES)}`
          : ""}
      </p>
      <p
        class={props.paging.failed ? "text-[var(--console-error)]" : undefined}
        role={props.paging.failed ? "alert" : undefined}
      >
        {props.paging.failed
          ? t("Couldn’t load more messages. Try again.", [], locale(), MESSAGES)
          : t("Filters and navigation apply to loaded messages.", [], locale(), MESSAGES)}
      </p>
      <div class="mt-2 flex flex-wrap gap-2">
        <Show when={hasEarlier() && props.paging.loadFromBeginning}>
          <button
            type="button"
            disabled={props.paging.loading}
            onClick={() => props.paging.loadFromBeginning?.()}
            class={BUTTON_CLASS}
          >
            {t("Load from beginning", [], locale(), MESSAGES)}
          </button>
        </Show>
        <Show when={hasMoreAfter()}>
          <button
            type="button"
            disabled={props.paging.loading}
            onClick={() => props.paging.loadMore()}
            class={BUTTON_CLASS}
          >
            <BusyButtonLabel busy={props.paging.loading} busyLabel={t("Loading…")}>
              {t("Load more messages", [], locale(), MESSAGES)}
            </BusyButtonLabel>
          </button>
        </Show>
        <Show when={props.showLoadAll && hasMoreAfter()}>
          <button
            type="button"
            disabled={props.paging.loading || loadAll()}
            onClick={() => {
              setLoadAll(true);
              if (props.paging.failed) props.paging.loadMore();
            }}
            class={BUTTON_CLASS}
          >
            <BusyButtonLabel
              busy={loadAll()}
              busyLabel={t("Loading all messages…", [], locale(), MESSAGES)}
            >
              {t("Load all messages", [], locale(), MESSAGES)}
            </BusyButtonLabel>
          </button>
        </Show>
      </div>
    </div>
  );
}
