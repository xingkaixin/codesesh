import { For, Match, Show, Switch, createEffect, createMemo, createSignal } from "solid-js";
import { Dynamic, type JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import {
  Bot,
  CalendarRange,
  Check,
  CheckCircle2,
  ChevronDown,
  CircleDashed,
  CircleHelp,
  Copy,
  Lightbulb,
  LoaderCircle,
  MessageCircleX,
  UserRound,
  XCircle,
} from "../ui/icons";
import type {
  AgentInfo,
  Message,
  PlanPart,
  ReasoningPart,
  ToolPart,
  SessionHead,
} from "@codesesh/contract";
import { writeToClipboard } from "../../lib/clipboard";
import {
  formatMessageDate,
  formatMessageDateTime,
  formatMessageIsoTime,
  getMessageLocalDayKey,
} from "../../lib/format";
import { Link } from "../../lib/router-link";
import { getSessionRoutePath } from "../../lib/session-indexes";
import { formatMessageAsMarkdown } from "../../lib/session-markdown";
import { AgentIcon } from "../AgentIcon";
import { renderHighlightedText } from "../HighlightedText";
import { MarkdownContent } from "../MarkdownContent";
import { ProgressiveText } from "../ProgressiveContent";
import { ToolOutputRenderer } from "../tool-output/ToolOutputRenderer";
import { Collapsible } from "../ui/collapsible";
import { OverflowTooltip } from "../ui/overflow-tooltip";
import { StableSwapLabel } from "../ui/stable-button-label";
import type { MessageBlock } from "./blocks";
import { isCodexTurnAbortedMessage } from "./codex-abort";
import { buildCodexPlanDisplay } from "./codex-plan";
import { toDisplayText } from "./tool-normalize";
import { getDisplayTextWithRelativePaths } from "./path-extract";
import { buildBlockTimelineAnchorId, buildMessageTimelineAnchorId } from "./timeline";
import { useTimelineAnchorRef } from "./TimelineAnchorRegistry";
import {
  buildPlanItemKey,
  buildReasoningItemKey,
  buildToolItemKey,
  useExpandedItem,
} from "./ExpandedItemsRegistry";
import { INITIAL_CONTENT_RENDER_BUDGETS } from "../../lib/content-render-budget";
import {
  type ToolStatus,
  getAssistantDisplayLabel,
  getToolDisplayStrategy,
  normalizeToolState,
} from "./tool-strategy";

const STATUS_CHIP_CLASS =
  "inline-flex h-5 shrink-0 items-center gap-1 rounded-full px-2 text-[11px] font-medium whitespace-nowrap";

const TOOL_STATUS_META: Record<
  ToolStatus,
  { label: string; class: string; icon: typeof LoaderCircle }
> = {
  unknown: {
    label: "Unknown",
    class: "bg-[var(--console-surface-muted)] text-[var(--console-muted)]",
    icon: CircleHelp,
  },
  completed: {
    label: "Completed",
    class: "bg-[var(--positive-soft)] text-[var(--positive)]",
    icon: CheckCircle2,
  },
  error: {
    label: "Failed",
    class: "bg-[var(--console-error-bg)] text-[var(--console-error)]",
    icon: XCircle,
  },
  running: {
    label: "Running",
    class: "bg-[var(--console-warning-bg)] text-[var(--console-warning)]",
    icon: LoaderCircle,
  },
};

const PLAN_STATUS_META: Record<PlanPart["approval_status"], (typeof TOOL_STATUS_META)[ToolStatus]> =
  {
    pending: {
      label: "Pending",
      class: "bg-[var(--console-surface-muted)] text-[var(--console-muted)]",
      icon: CircleDashed,
    },
    success: { ...TOOL_STATUS_META.completed, label: "Success" },
    fail: TOOL_STATUS_META.error,
  };

function MessageMarkdown(props: { text: string; highlightQuery?: string }): JSX.Element {
  return <MarkdownContent text={props.text} highlightQuery={props.highlightQuery} />;
}

function CopyMessageButton(props: { msg: Message }): JSX.Element {
  const [copied, setCopied] = createSignal(false);

  createEffect(
    () => copied(),
    (isCopied) => {
      if (!isCopied) return;
      const timer = window.setTimeout(() => setCopied(false), 1_500);
      return () => window.clearTimeout(timer);
    },
  );

  return (
    <button
      type="button"
      onClick={() => {
        const markdown = formatMessageAsMarkdown(props.msg);
        if (!markdown) return;
        void writeToClipboard(markdown).then((ok) => {
          if (ok) setCopied(true);
        });
      }}
      aria-label={copied() ? t("Message copied") : t("Copy message")}
      title={copied() ? t("Message copied") : t("Copy message")}
      class={`motion-hover motion-press inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-[11px] font-medium focus-visible:opacity-100 focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none ${
        copied()
          ? "opacity-100 text-[var(--positive)]"
          : "hover-reveal-control text-[var(--console-muted)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)]"
      }`}
    >
      <Show when={copied()} fallback={<Copy class="size-3 shrink-0" aria-hidden="true" />}>
        <Check class="size-3 shrink-0" aria-hidden="true" />
      </Show>
      <StableSwapLabel active={copied()} activeLabel={t("Copied")} inactiveLabel={t("Copy")} />
      <span class="sr-only" aria-live="polite">
        {copied() ? t("Message copied") : ""}
      </span>
    </button>
  );
}

export function MessageItem(props: {
  messageIndex: number;
  previousMessageTime?: Message["time_created"];
  msg: Message;
  blocks: MessageBlock[];
  formatTokens: (n: number) => string;
  sessionAgentKey: string;
  agent?: AgentInfo;
  baseDirectory: string;
  highlightQuery?: string;
  childSessionById?: ReadonlyMap<string, SessionHead>;
}): JSX.Element {
  const isUser = () => props.msg.role === "user";
  const isAbortMessage = createMemo(() =>
    isCodexTurnAbortedMessage(props.msg, props.sessionAgentKey),
  );
  const messageAnchorId = () =>
    isUser() ? buildMessageTimelineAnchorId(props.messageIndex) : undefined;
  const messageAnchorRef = useTimelineAnchorRef(messageAnchorId);

  const modeLabel = () => (props.msg.mode ? props.msg.mode.toUpperCase() : null);
  const modelLabel = () => props.msg.model || null;
  const roleLabel = () => getAssistantDisplayLabel(props.msg);
  const time = () => formatMessageDateTime(props.msg.time_created);
  const timeIso = () => formatMessageIsoTime(props.msg.time_created);
  const date = () => formatMessageDate(props.msg.time_created);
  const startsDay = () => {
    const dayKey = getMessageLocalDayKey(props.msg.time_created);
    return dayKey !== null && dayKey !== getMessageLocalDayKey(props.previousMessageTime);
  };
  const childSession = () =>
    props.msg.subagent_id ? props.childSessionById?.get(props.msg.subagent_id) : undefined;

  return (
    <div data-message-id={props.msg.id}>
      <Show when={startsDay()}>
        <p class="console-mono mb-5 flex items-center gap-3 text-[11px] text-[var(--console-muted)] before:h-px before:flex-1 before:bg-[var(--console-border)] after:h-px after:flex-1 after:bg-[var(--console-border)]">
          {date()}
        </p>
      </Show>
      <article
        ref={messageAnchorRef}
        id={messageAnchorId()}
        class="group relative grid w-full scroll-mt-20 grid-cols-[28px_minmax(0,1fr)] gap-x-3.5 pb-[22px] before:absolute before:top-[34px] before:bottom-1.5 before:left-[13.5px] before:w-px before:bg-[var(--console-border)]"
      >
        <span
          class={
            isUser()
              ? "flex size-7 items-center justify-center rounded-full bg-[var(--console-text)] text-[var(--console-surface)]"
              : "flex size-7 items-center justify-center rounded-full bg-[var(--console-surface)] text-[var(--console-muted)] shadow-[0_0_0_1px_var(--console-border)]"
          }
        >
          <Show
            when={isUser()}
            fallback={
              <Show
                when={props.agent?.icon}
                fallback={<Bot class="size-4 text-[var(--console-muted)]" />}
              >
                {(icon) => (
                  <AgentIcon
                    icon={icon()}
                    iconColored={props.agent?.iconColored}
                    alt={props.agent?.displayName ?? props.sessionAgentKey}
                    class="size-4 rounded-sm object-cover"
                  />
                )}
              </Show>
            }
          >
            <UserRound class="size-3.5" />
          </Show>
        </span>
        <div class="flex min-w-0 flex-col gap-2.5">
          <div class="flex min-h-7 flex-wrap items-center gap-2 text-xs text-[var(--console-muted)]">
            <span class="text-[13px] font-semibold text-[var(--console-text)]">{roleLabel()}</span>
            <Show when={time()}>
              {(formattedTime) => (
                <time datetime={timeIso()} class="console-mono whitespace-nowrap text-[11px]">
                  {formattedTime()}
                </time>
              )}
            </Show>
            <Show when={modeLabel()}>
              {(label) => (
                <span class="inline-flex h-5 items-center rounded-md bg-[var(--console-surface-muted)] px-[7px] text-[10px] text-[var(--console-muted)] font-semibold tracking-[0.05em]">
                  {label()}
                </span>
              )}
            </Show>
            <Show when={modelLabel()}>
              {(label) => (
                <span class="console-mono inline-flex h-5 items-center rounded-md bg-[var(--console-surface-muted)] px-[7px] text-[10px] text-[var(--console-muted)] font-medium">
                  {label()}
                </span>
              )}
            </Show>
            <div class="ml-auto flex items-center gap-2">
              <Show when={childSession()}>
                {(child) => (
                  <Link
                    to={getSessionRoutePath(child())}
                    class="text-xs text-[var(--brand)] hover:text-[var(--brand-hover)] hover:underline"
                  >
                    {t("Open sub-session ↗")}
                  </Link>
                )}
              </Show>
              <Show when={!isAbortMessage() && props.msg.parts.length > 0}>
                <CopyMessageButton msg={props.msg} />
              </Show>
            </div>
          </div>

          <Show when={!isAbortMessage()} fallback={<AbortToolItem />}>
            <For each={props.blocks} keyed={false}>
              {(block, index) => {
                const timelineAnchorId = () =>
                  block().anchorIds?.[0] ?? buildBlockTimelineAnchorId(props.messageIndex, index);
                const reasoningBlock = () => {
                  const current = block();
                  return current.type === "reasoning" ? current : null;
                };
                const planBlock = () => {
                  const current = block();
                  return current.type === "plan" ? current : null;
                };
                const toolBlock = () => {
                  const current = block();
                  return current.type === "tool" ? current : null;
                };
                const textBlock = () => {
                  const current = block();
                  return current.type === "text" ? current : null;
                };

                return (
                  <Switch>
                    <Match when={reasoningBlock()}>
                      {(reasoning) => (
                        <ReasoningSection
                          anchorId={timelineAnchorId()}
                          parts={reasoning().parts}
                          highlightQuery={props.highlightQuery}
                        />
                      )}
                    </Match>
                    <Match when={planBlock()}>
                      {(plan) => (
                        <PlansSection
                          anchorId={timelineAnchorId()}
                          parts={plan().parts}
                          highlightQuery={props.highlightQuery}
                        />
                      )}
                    </Match>
                    <Match when={toolBlock()}>
                      {(tool) => (
                        <ToolsSection
                          messageIndex={props.messageIndex}
                          blockIndex={index}
                          parts={tool().parts}
                          anchorIds={tool().anchorIds}
                          sessionAgentKey={props.sessionAgentKey}
                          baseDirectory={props.baseDirectory}
                          highlightQuery={props.highlightQuery}
                        />
                      )}
                    </Match>
                    <Match when={textBlock()}>
                      {(text) => (
                        <MessageTextSection
                          anchorId={timelineAnchorId()}
                          parts={text().parts}
                          highlightQuery={props.highlightQuery}
                          bubble={isUser()}
                        />
                      )}
                    </Match>
                  </Switch>
                );
              }}
            </For>
          </Show>

          <Show when={!isUser() && (props.msg.tokens || props.msg.cost)}>
            <div class="flex flex-wrap gap-1.5">
              <Show when={props.msg.tokens?.input}>
                {(input) => (
                  <span class="console-mono inline-flex h-5 items-center rounded-md bg-[var(--console-surface-muted)] px-[7px] text-[10px] text-[var(--console-muted)] font-medium">
                    {t("INPUT")} {props.formatTokens(input())}
                  </span>
                )}
              </Show>
              <Show when={props.msg.tokens?.output}>
                {(output) => (
                  <span class="console-mono inline-flex h-5 items-center rounded-md bg-[var(--console-surface-muted)] px-[7px] text-[10px] text-[var(--console-muted)] font-medium">
                    {t("OUTPUT")} {props.formatTokens(output())}
                  </span>
                )}
              </Show>
              <Show when={props.msg.tokens?.reasoning}>
                {(reasoning) => (
                  <span class="console-mono inline-flex h-5 items-center rounded-md bg-[var(--console-surface-muted)] px-[7px] text-[10px] text-[var(--console-muted)] font-medium">
                    {t("REASONING")} {props.formatTokens(reasoning())}
                  </span>
                )}
              </Show>
              <Show when={props.msg.cost}>
                {(cost) => (
                  <span class="console-mono inline-flex h-5 items-center rounded-md bg-[var(--console-surface-muted)] px-[7px] text-[10px] text-[var(--console-muted)] font-medium">
                    {props.msg.cost_source === "estimated" ? t("EST COST") : t("COST")} $
                    {cost().toFixed(4)}
                  </span>
                )}
              </Show>
            </div>
          </Show>
        </div>
      </article>
    </div>
  );
}

function MessageTextSection(props: {
  anchorId: string;
  parts: Array<{ text: string }>;
  highlightQuery?: string;
  bubble: boolean;
}): JSX.Element {
  const anchorRef = useTimelineAnchorRef(() => props.anchorId);

  return (
    <div
      ref={anchorRef}
      id={props.anchorId}
      class={
        props.bubble
          ? "max-w-[760px] scroll-mt-20 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-4 py-3 shadow-[var(--shadow-raised)]"
          : "max-w-[760px] scroll-mt-20"
      }
    >
      <div class="console-markdown text-[13px] leading-[1.75] text-[var(--console-text)]">
        <For each={props.parts} keyed={false}>
          {(part) => <MessageMarkdown text={part().text} highlightQuery={props.highlightQuery} />}
        </For>
      </div>
    </div>
  );
}

function AbortToolItem(): JSX.Element {
  return (
    <div class="space-y-2">
      <div class="flex flex-wrap items-start gap-2">
        <div class="w-full rounded-lg border border-[var(--console-border-strong)] bg-[var(--console-surface)] px-3 py-2 text-left shadow-[var(--shadow-raised)] md:w-[560px]">
          <div class="flex items-start gap-2">
            <MessageCircleX class="mt-0.5 size-3.5 shrink-0 text-[var(--console-accent)]" />
            <span class="min-w-0 flex-1">
              <span class="console-mono block text-xs font-semibold text-[var(--console-text)]">
                {t("abort")}
              </span>
            </span>
          </div>
        </div>
      </div>
    </div>
  );
}

function ReasoningSection(props: {
  anchorId: string;
  parts: ReasoningPart[];
  highlightQuery?: string;
}): JSX.Element {
  const [expanded, toggleExpanded] = useExpandedItem(() => buildReasoningItemKey(props.anchorId));
  const anchorRef = useTimelineAnchorRef(() => props.anchorId);
  const fullText = createMemo(() =>
    props.parts
      .map((part) => part.text)
      .filter(Boolean)
      .join("\n\n"),
  );

  return (
    <div ref={anchorRef} id={props.anchorId} class="max-w-[760px] scroll-mt-20">
      <button
        type="button"
        class="motion-hover inline-flex h-8 items-center gap-2 rounded-lg border border-dashed border-[var(--console-border-strong)] px-3 text-xs text-[var(--console-muted)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        onClick={() => toggleExpanded()}
        aria-expanded={expanded() ? "true" : "false"}
      >
        <Lightbulb class="size-3.5" />
        {t("Thinking")}
        <ChevronDown class="motion-chevron size-3.5" data-open={expanded() || undefined} />
      </button>
      <Collapsible open={expanded()}>
        {() => (
          <div class="mt-2 rounded-lg border border-dashed border-[var(--console-border-strong)] px-4 py-3">
            <ProgressiveText text={fullText()} initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.plain}>
              {(visibleText) => (
                <div class="console-mono whitespace-pre-wrap text-xs leading-relaxed text-[var(--console-muted)]">
                  {renderHighlightedText(visibleText, props.highlightQuery)}
                </div>
              )}
            </ProgressiveText>
          </div>
        )}
      </Collapsible>
    </div>
  );
}

function ToolsSection(props: {
  messageIndex: number;
  blockIndex: number;
  parts: ToolPart[];
  anchorIds?: string[];
  sessionAgentKey: string;
  baseDirectory: string;
  highlightQuery?: string;
}): JSX.Element {
  return (
    <div class="space-y-2">
      <div class="space-y-2">
        <For each={props.parts} keyed={false}>
          {(tool, index) => (
            <ToolItem
              itemKey={buildToolItemKey(
                props.anchorIds?.[index],
                props.messageIndex,
                props.blockIndex,
                index,
              )}
              tool={tool()}
              anchorId={props.anchorIds?.[index]}
              sessionAgentKey={props.sessionAgentKey}
              baseDirectory={props.baseDirectory}
              highlightQuery={props.highlightQuery}
            />
          )}
        </For>
      </div>
    </div>
  );
}

function PlansSection(props: {
  anchorId: string;
  parts: PlanPart[];
  highlightQuery?: string;
}): JSX.Element {
  const anchorRef = useTimelineAnchorRef(() => props.anchorId);

  return (
    <div ref={anchorRef} id={props.anchorId} class="scroll-mt-20 space-y-2">
      <For each={props.parts} keyed={false}>
        {(plan, i) => (
          <PlanItem
            itemKey={buildPlanItemKey(props.anchorId, i)}
            part={plan()}
            highlightQuery={props.highlightQuery}
          />
        )}
      </For>
    </div>
  );
}

function PlanItem(props: {
  itemKey: string;
  part: PlanPart;
  highlightQuery?: string;
}): JSX.Element {
  const [expanded, toggleExpanded] = useExpandedItem(() => props.itemKey);
  const display = createMemo(() => buildCodexPlanDisplay(props.part));
  const statusMeta = () => PLAN_STATUS_META[display().approvalStatus];

  const renderTitle = () => (
    <>
      <span class="inline-flex size-[22px] shrink-0 items-center justify-center rounded-md bg-[var(--console-surface-muted)] text-[var(--console-text-secondary)]">
        <CalendarRange class="size-3.5" />
      </span>
      <span class="console-mono min-w-0 flex-1 truncate text-xs font-medium text-[var(--console-text)]">
        {t(display().title)}
      </span>
    </>
  );

  return (
    <div class="@container/tool-header max-w-[760px] overflow-hidden rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-raised)]">
      <div class="flex min-h-10 items-center gap-2.5 py-2 pr-2.5 pl-3">
        <Show when={display().expandable} fallback={renderTitle()}>
          <button
            type="button"
            class="flex min-w-0 flex-1 items-center gap-2.5 rounded-sm text-left focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
            onClick={() => toggleExpanded()}
            aria-expanded={expanded() ? "true" : "false"}
          >
            {renderTitle()}
            <ChevronDown
              class="motion-chevron size-3.5 shrink-0 text-[var(--console-muted)]"
              data-open={expanded() || undefined}
            />
          </button>
        </Show>
        <span
          title={t(statusMeta().label)}
          class={`${STATUS_CHIP_CLASS} ${statusMeta().class} @max-[420px]/tool-header:size-5 @max-[420px]/tool-header:justify-center @max-[420px]/tool-header:px-0`}
        >
          <Dynamic component={statusMeta().icon} class="size-3 shrink-0" />
          <span class="@max-[420px]/tool-header:sr-only">{t(statusMeta().label)}</span>
        </span>
      </div>

      <Collapsible open={display().expandable && expanded()}>
        {() => (
          <div class="space-y-2 border-t border-[var(--console-border)] bg-[var(--console-bg)] p-3">
            <span class="block text-[11px] font-medium text-[var(--console-muted)]">
              {display().contentLabel}
            </span>
            <div class="console-markdown text-sm leading-relaxed text-[var(--console-text)]">
              <MessageMarkdown
                text={display().contentMarkdown}
                highlightQuery={props.highlightQuery}
              />
            </div>
          </div>
        )}
      </Collapsible>
    </div>
  );
}

function ToolItem(props: {
  itemKey: string;
  tool: ToolPart;
  anchorId?: string;
  sessionAgentKey: string;
  baseDirectory?: string;
  highlightQuery?: string;
}): JSX.Element {
  const [expanded, toggleExpanded] = useExpandedItem(() => props.itemKey);
  const anchorRef = useTimelineAnchorRef(() => props.anchorId);
  const state = createMemo(() => normalizeToolState(props.tool));
  const [rawOutputExpanded, setRawOutputExpanded] = createSignal(false);
  const strategy = createMemo(() =>
    getToolDisplayStrategy(props.sessionAgentKey, props.tool, state(), props.baseDirectory, {
      includeOutput: expanded(),
    }),
  );
  const inputPreviewText = createMemo(() =>
    expanded() && strategy().showInputPreview
      ? getDisplayTextWithRelativePaths(state().inputText || "{}", props.baseDirectory)
      : "",
  );
  const statusMeta = () => TOOL_STATUS_META[state().status];

  const renderHeader = () => (
    <>
      <span class="inline-flex size-[22px] shrink-0 items-center justify-center rounded-md bg-[var(--console-surface-muted)] text-[var(--console-text-secondary)]">
        <Dynamic component={strategy().Icon} class="size-3.5" />
      </span>
      <span
        class={
          strategy().secondaryText
            ? "console-mono max-w-[45%] min-w-0 shrink-0 truncate text-xs font-medium text-[var(--console-text)]"
            : "console-mono min-w-0 flex-1 truncate text-xs font-medium text-[var(--console-text)]"
        }
      >
        {strategy().title}
      </span>
      <Show when={strategy().secondaryText}>
        {(secondaryText) => (
          <OverflowTooltip text={secondaryText()} class="min-w-0 flex-1">
            <span class="console-mono min-w-0 flex-1 truncate text-[11px] text-[var(--console-muted)]">
              {renderHighlightedText(secondaryText(), props.highlightQuery)}
            </span>
          </OverflowTooltip>
        )}
      </Show>
      <span
        title={t(statusMeta().label)}
        class={`${STATUS_CHIP_CLASS} ${statusMeta().class} @max-[420px]/tool-header:size-5 @max-[420px]/tool-header:justify-center @max-[420px]/tool-header:px-0`}
      >
        <Dynamic
          component={statusMeta().icon}
          class={`size-3 shrink-0 ${state().status === "running" ? "animate-spin motion-reduce:animate-none" : ""}`}
        />
        <span class="@max-[420px]/tool-header:sr-only">{t(statusMeta().label)}</span>
      </span>
    </>
  );

  return (
    <div
      ref={anchorRef}
      id={props.anchorId}
      class="@container/tool-header max-w-[760px] scroll-mt-20 overflow-hidden rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] shadow-[var(--shadow-raised)]"
    >
      <Show
        when={strategy().expandable}
        fallback={
          <div class="flex min-h-10 items-center gap-2.5 py-2 pr-2.5 pl-3">{renderHeader()}</div>
        }
      >
        <button
          type="button"
          class="motion-hover flex min-h-10 w-full items-center gap-2.5 py-2 pr-2.5 pl-3 text-left hover:bg-[var(--console-surface-muted)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none focus-visible:ring-inset"
          onClick={() => toggleExpanded()}
          aria-expanded={expanded() ? "true" : "false"}
        >
          {renderHeader()}
          <ChevronDown
            class="motion-chevron size-3.5 shrink-0 text-[var(--console-muted)]"
            data-open={expanded() || undefined}
          />
        </button>
      </Show>

      <Collapsible open={strategy().expandable && expanded()}>
        {() => (
          <div class="border-t border-[var(--console-border)] bg-[var(--console-bg)]">
            <div class="space-y-2 p-3">
              <span class="block text-[11px] font-medium text-[var(--console-muted)]">
                {strategy().contentLabel ?? t("Output")}
              </span>
              <Show when={strategy().details.length > 0}>
                <div class="rounded-md border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2">
                  <div class="space-y-2">
                    <For
                      each={strategy().details}
                      keyed={(detail) => `${detail.label}:${detail.value}`}
                    >
                      {(detail) => (
                        <div class="flex flex-col gap-1 md:flex-row md:items-start md:gap-3">
                          <span class="console-mono shrink-0 text-[11px] font-semibold uppercase tracking-wide text-[var(--console-muted)] md:w-24">
                            {detail().label}
                          </span>
                          <div class="min-w-0 flex-1">
                            <ProgressiveText
                              text={detail().value}
                              initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.plain}
                            >
                              {(visibleText) => (
                                <span class="console-mono whitespace-pre-wrap break-words text-xs leading-relaxed text-[var(--console-text)]">
                                  {renderHighlightedText(visibleText, props.highlightQuery)}
                                </span>
                              )}
                            </ProgressiveText>
                          </div>
                        </div>
                      )}
                    </For>
                  </div>
                </div>
              </Show>
              <ToolOutputRenderer
                outputContent={strategy().outputContent}
                highlightQuery={props.highlightQuery}
              />
              <Show when={strategy().rawOutput != null}>
                <details
                  onToggle={(event) => setRawOutputExpanded(event.currentTarget.open)}
                  class="min-w-0"
                >
                  <summary class="cursor-pointer rounded-sm py-2 text-xs font-semibold text-[var(--console-muted)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)]">
                    {t("Raw output")}
                  </summary>
                  <Show when={rawOutputExpanded()}>
                    <ToolOutputRenderer
                      outputContent={{
                        kind: "plain",
                        text: toDisplayText(strategy().rawOutput),
                        language: "text",
                        isCode: false,
                      }}
                      highlightQuery={props.highlightQuery}
                    />
                  </Show>
                </details>
              </Show>
            </div>
            <Show when={strategy().showInputPreview}>
              <div class="border-t border-[var(--console-border)] px-3 py-2">
                <span class="console-mono text-[11px] text-[var(--console-muted)]">
                  {t("Input Preview")}
                </span>
                <ProgressiveText
                  text={inputPreviewText()}
                  initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.plain}
                >
                  {(visibleText) => (
                    <pre class="console-mono mt-1 max-h-[200px] overflow-x-auto whitespace-pre-wrap break-words text-xs leading-relaxed text-[var(--console-muted)]">
                      {renderHighlightedText(visibleText, props.highlightQuery)}
                    </pre>
                  )}
                </ProgressiveText>
              </div>
            </Show>
          </div>
        )}
      </Collapsible>
    </div>
  );
}
