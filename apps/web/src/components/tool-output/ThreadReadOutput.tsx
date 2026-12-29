import { For, Show, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { formatMessageDateTime, formatMessageIsoTime } from "../../lib/format";
import { INITIAL_CONTENT_RENDER_BUDGETS } from "../../lib/content-render-budget";
import { renderHighlightedText } from "../HighlightedText";
import { MarkdownContent } from "../MarkdownContent";
import { ProgressiveText } from "../ProgressiveContent";
import { toDisplayText, toPlainText, toRecord } from "../session-detail/tool-normalize";
import { PropertyListOutput } from "./PropertyListOutput";
import { ScrollArea } from "../ui/scroll-area";
import type { ThreadReadToolOutputContent } from "./types";

function isReply(item: Record<string, unknown>): boolean {
  return (
    item.type === "userMessage" || (item.type === "agentMessage" && item.phase === "final_answer")
  );
}

function ExcerptDetails(props: {
  label: string;
  children: JSX.Element;
  initiallyOpen?: boolean;
}): JSX.Element {
  const [open, setOpen] = createSignal(props.initiallyOpen ?? false);

  return (
    <details open={open()} onToggle={(event) => setOpen(event.currentTarget.open)} class="min-w-0">
      <summary class="cursor-pointer rounded-sm py-2 text-xs font-semibold text-[var(--console-muted)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)]">
        {props.label}
      </summary>
      <Show when={open()}>{props.children}</Show>
    </details>
  );
}

function RawExcerpt(props: { value: unknown; highlightQuery?: string }): JSX.Element {
  return (
    <ProgressiveText
      text={toDisplayText(props.value)}
      highlightQuery={props.highlightQuery}
      initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.plain}
    >
      {(text) => (
        <ScrollArea
          as="pre"
          capThumb
          viewportClassName="console-mono max-h-[420px] overflow-auto whitespace-pre-wrap break-words text-xs leading-relaxed text-[var(--console-text)]"
        >
          {renderHighlightedText(text, props.highlightQuery)}
        </ScrollArea>
      )}
    </ProgressiveText>
  );
}

function ExcerptItem(props: {
  item: Record<string, unknown>;
  highlightQuery?: string;
}): JSX.Element {
  const type = () => toPlainText(props.item.type);
  const isUser = () => type() === "userMessage";
  const isAgent = () => type() === "agentMessage";
  const text = createMemo(() => {
    const rawText = isUser()
      ? (Array.isArray(props.item.content) ? props.item.content : [])
          .map((part) => toPlainText(toRecord(part).text))
          .filter(Boolean)
          .join("\n")
      : toPlainText(props.item.text);
    return isUser()
      ? rawText
          .replace(/<in-app-browser-context\b[^>]*>[\s\S]*?<\/in-app-browser-context>/g, "")
          .trim()
      : rawText;
  });
  const label = () =>
    isUser()
      ? t("User")
      : isAgent()
        ? props.item.phase === "final_answer"
          ? t("Final reply")
          : t("Progress update")
        : type() === "reasoning"
          ? t("Reasoning")
          : toPlainText(props.item.tool) || toPlainText(props.item.command).slice(0, 100) || type();

  return (
    <ExcerptDetails
      label={label()}
      initiallyOpen={isUser() || (isAgent() && props.item.phase === "final_answer")}
    >
      <Show
        when={text()}
        fallback={<RawExcerpt value={props.item} highlightQuery={props.highlightQuery} />}
      >
        {(content) => (
          <div class="console-markdown break-words pb-3 text-sm leading-relaxed text-[var(--console-text)]">
            <MarkdownContent text={content()} highlightQuery={props.highlightQuery} />
          </div>
        )}
      </Show>
    </ExcerptDetails>
  );
}

export function ThreadReadOutput(props: {
  content: ThreadReadToolOutputContent;
  highlightQuery?: string;
}): JSX.Element {
  const [expanded, setExpanded] = createSignal<{
    source: ThreadReadToolOutputContent;
    count: number;
  } | null>(null);
  const count = createMemo(() => {
    const current = expanded();
    return current?.source === props.content ? current.count : 5;
  });
  const visibleTurns = createMemo(() => props.content.turns.slice(0, count()));

  return (
    <div class="min-w-0 space-y-3">
      <div class="flex flex-wrap items-baseline justify-between gap-2">
        <span class="text-sm font-semibold text-[var(--console-text)]">{props.content.title}</span>
        <span class="console-mono text-xs text-[var(--console-muted)]">
          {t("{0} turns", [props.content.turns.length])}
          {props.content.newestFirst ? ` · ${t("Newest first")}` : ""}
        </span>
      </div>
      <Show when={props.content.turns.length === 0}>
        <p class="text-sm text-[var(--console-muted)]">{t("No turns recorded")}</p>
      </Show>
      <For each={visibleTurns()}>
        {(turn, index) => {
          const replies = turn.items.filter(isReply);
          const activity = turn.items.filter((item) => !isReply(item));
          const startedAtMs = turn.startedAt ? turn.startedAt * 1000 : null;
          const startedAt = formatMessageDateTime(startedAtMs);
          const status = () =>
            turn.status === "completed"
              ? t("Done")
              : turn.status === "failed"
                ? t("Failed")
                : turn.status === "inProgress"
                  ? t("In progress")
                  : turn.status;

          return (
            <section class="min-w-0 rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)]">
              <div class="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--console-border)] px-3 py-2 text-xs text-[var(--console-muted)]">
                <Show when={startedAt} fallback={<span>{t("Turn {0}", [index() + 1])}</span>}>
                  {(formatted) => (
                    <time datetime={formatMessageIsoTime(startedAtMs)} class="console-mono">
                      {formatted()}
                    </time>
                  )}
                </Show>
                <span class={turn.status === "failed" ? "text-[var(--console-error)]" : ""}>
                  {status()}
                </span>
              </div>
              <div class="divide-y divide-[var(--console-border)] px-3">
                <Show when={turn.items.length === 0}>
                  <p class="py-3 text-xs text-[var(--console-muted)]">
                    {t("No messages recorded")}
                  </p>
                </Show>
                <For each={replies}>
                  {(item) => <ExcerptItem item={item} highlightQuery={props.highlightQuery} />}
                </For>
                <Show when={activity.length > 0}>
                  <ExcerptDetails label={t("Other activity ({0})", [activity.length])}>
                    <For each={activity}>
                      {(item) => <ExcerptItem item={item} highlightQuery={props.highlightQuery} />}
                    </For>
                  </ExcerptDetails>
                </Show>
                <Show when={turn.error}>
                  {(error) => (
                    <div class="py-3">
                      <RawExcerpt value={error()} highlightQuery={props.highlightQuery} />
                    </div>
                  )}
                </Show>
              </div>
            </section>
          );
        }}
      </For>
      <Show when={count() < props.content.turns.length}>
        <button
          type="button"
          onClick={() => setExpanded({ source: props.content, count: count() + 5 })}
          class="rounded-sm border border-[var(--console-border)] px-3 py-2 text-xs font-semibold text-[var(--console-text)] hover:bg-[var(--console-surface-muted)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)]"
        >
          {t("Show more turns")}
        </button>
      </Show>
      <Show when={props.content.hasMore}>
        <p class="text-xs text-[var(--console-muted)]">
          {t("Earlier turns exist outside this tool result")}
        </p>
      </Show>
      <div class="border-t border-[var(--console-border)] pt-1">
        <ExcerptDetails label={t("Request details")}>
          <PropertyListOutput
            items={[
              { label: t("Session"), value: props.content.threadId },
              ...props.content.request,
            ]}
            highlightQuery={props.highlightQuery}
          />
        </ExcerptDetails>
        <ExcerptDetails label={t("Raw output")}>
          <RawExcerpt value={props.content.rawOutput} highlightQuery={props.highlightQuery} />
        </ExcerptDetails>
      </div>
    </div>
  );
}
