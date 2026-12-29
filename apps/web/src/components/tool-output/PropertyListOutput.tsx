import { For, Match, Show, Switch, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { INITIAL_CONTENT_RENDER_BUDGETS } from "../../lib/content-render-budget";
import { renderHighlightedText } from "../HighlightedText";
import { buildHighlightPattern, valueMatchesHighlight } from "../../lib/search-highlight";
import { ProgressiveText } from "../ProgressiveContent";
import { toDisplayText } from "../session-detail/tool-normalize";
import { ScrollArea } from "../ui/scroll-area";
import type { PropertyItem } from "./types";

function displayScalar(value: unknown) {
  if (value == null || value === "") return "—";
  if (typeof value === "boolean") return value ? t("Yes") : t("No");
  if (typeof value === "string" || typeof value === "number" || typeof value === "bigint") {
    return String(value);
  }
  return null;
}

function NestedJson(props: {
  value: unknown;
  highlightQuery?: string;
  children: JSX.Element;
}): JSX.Element {
  const matches = createMemo(() =>
    valueMatchesHighlight(props.value, buildHighlightPattern(props.highlightQuery)),
  );
  const [toggle, setToggle] = createSignal<{ query?: string; open: boolean } | null>(null);
  const open = createMemo(() => {
    const current = toggle();
    return current && current.query === props.highlightQuery ? current.open : matches();
  });

  return (
    <details
      open={open()}
      onToggle={(event) => {
        const nextOpen = event.currentTarget.open;
        if (nextOpen !== open()) {
          setToggle({ query: props.highlightQuery, open: nextOpen });
        }
      }}
      class="min-w-0"
    >
      <summary class="cursor-pointer rounded-sm text-[var(--console-muted)] hover:text-[var(--console-text)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)]">
        {props.children}
      </summary>
      <Show when={open()}>
        <ProgressiveText
          text={toDisplayText(props.value)}
          highlightQuery={props.highlightQuery}
          initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.plain}
        >
          {(text) => (
            <ScrollArea
              as="pre"
              capThumb
              class="mt-1"
              viewportClassName="console-mono max-h-[420px] overflow-auto whitespace-pre-wrap break-words"
            >
              {renderHighlightedText(text, props.highlightQuery)}
            </ScrollArea>
          )}
        </ProgressiveText>
      </Show>
    </details>
  );
}

function PropertyValue(props: {
  value: unknown;
  depth?: number;
  highlightQuery?: string;
}): JSX.Element {
  const depth = () => props.depth ?? 0;
  const scalar = createMemo(() => displayScalar(props.value));
  const arrayValue = createMemo<unknown[] | null>(() =>
    Array.isArray(props.value) ? props.value : null,
  );
  const objectEntries = createMemo<[string, unknown][] | null>(() =>
    scalar() === null &&
    !Array.isArray(props.value) &&
    typeof props.value === "object" &&
    props.value !== null
      ? Object.entries(props.value)
      : null,
  );

  return (
    <Switch
      fallback={<span>{renderHighlightedText(String(props.value), props.highlightQuery)}</span>}
    >
      <Match when={scalar()}>
        {(text) => (
          <span class="whitespace-pre-wrap break-words">
            {renderHighlightedText(text(), props.highlightQuery)}
          </span>
        )}
      </Match>
      <Match when={arrayValue()}>
        {(items) => (
          <Show
            when={depth() < 2}
            fallback={
              <NestedJson value={items()} highlightQuery={props.highlightQuery}>
                {items().length} {t("items")}
              </NestedJson>
            }
          >
            <div class="flex flex-wrap gap-1.5">
              <For each={items()} keyed={false}>
                {(item) => (
                  <span class="rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-1.5 py-0.5">
                    <PropertyValue
                      value={item()}
                      depth={depth() + 1}
                      highlightQuery={props.highlightQuery}
                    />
                  </span>
                )}
              </For>
            </div>
          </Show>
        )}
      </Match>
      <Match when={objectEntries()}>
        {(entries) => (
          <Show
            when={depth() < 2}
            fallback={
              <NestedJson value={props.value} highlightQuery={props.highlightQuery}>
                {entries().length} {t("fields")}
              </NestedJson>
            }
          >
            <dl class="space-y-1.5">
              <For each={entries()}>
                {(entry) => (
                  <div class="grid grid-cols-[minmax(80px,auto)_1fr] gap-2">
                    <dt class="text-[var(--console-muted)]">
                      {renderHighlightedText(entry[0], props.highlightQuery)}
                    </dt>
                    <dd class="min-w-0">
                      <PropertyValue
                        value={entry[1]}
                        depth={depth() + 1}
                        highlightQuery={props.highlightQuery}
                      />
                    </dd>
                  </div>
                )}
              </For>
            </dl>
          </Show>
        )}
      </Match>
    </Switch>
  );
}

const COMPACT_SCALAR_MAX_LENGTH = 24;
const COMPACT_LABEL_MAX_LENGTH = 20;

function isCompactScalarItem(item: PropertyItem): boolean {
  if (item.label.length > COMPACT_LABEL_MAX_LENGTH) return false;
  const scalar = displayScalar(item.value);
  return scalar !== null && scalar.length <= COMPACT_SCALAR_MAX_LENGTH && !scalar.includes("\n");
}

type PropertySegment =
  | { kind: "compact"; items: PropertyItem[] }
  | { kind: "row"; item: PropertyItem };

function partitionPropertyItems(items: PropertyItem[]): PropertySegment[] {
  const segments: PropertySegment[] = [];
  let compactRun: PropertyItem[] = [];

  const flushCompact = () => {
    if (compactRun.length >= 2) {
      segments.push({ kind: "compact", items: compactRun });
    } else if (compactRun.length === 1) {
      segments.push({ kind: "row", item: compactRun[0]! });
    }
    compactRun = [];
  };

  for (const item of items) {
    if (isCompactScalarItem(item)) {
      compactRun.push(item);
    } else {
      flushCompact();
      segments.push({ kind: "row", item });
    }
  }
  flushCompact();
  return segments;
}

export function PropertyListOutput(props: {
  items: PropertyItem[];
  highlightQuery?: string;
}): JSX.Element {
  const segments = createMemo(() => partitionPropertyItems(props.items));

  return (
    <div class="@container/props overflow-hidden rounded-md border border-[var(--console-border)] bg-[var(--console-surface)]">
      <For each={segments()}>
        {(segment) =>
          segment.kind === "compact" ? (
            <dl
              data-property-layout="compact-grid"
              class="grid grid-cols-1 gap-x-4 gap-y-2.5 border-b border-[var(--console-border)] bg-[var(--console-surface-muted)] px-3.5 py-3 last:border-b-0 @[260px]/props:grid-cols-2 @[420px]/props:grid-cols-3"
            >
              <For each={segment.items}>
                {(item) => (
                  <div class="min-w-0">
                    <dt class="console-mono text-[10px] font-semibold tracking-wide text-[var(--console-muted)] uppercase">
                      {renderHighlightedText(item.label, props.highlightQuery)}
                    </dt>
                    <dd class="console-mono mt-0.5 min-w-0 text-xs leading-snug font-medium text-[var(--console-text)]">
                      <PropertyValue value={item.value} highlightQuery={props.highlightQuery} />
                    </dd>
                  </div>
                )}
              </For>
            </dl>
          ) : (
            <dl
              data-property-layout="full-row"
              class="border-b border-[var(--console-border)] px-3.5 py-2.5 last:border-b-0"
            >
              <dt class="console-mono text-[10px] font-semibold tracking-wide text-[var(--console-muted)] uppercase">
                {renderHighlightedText(segment.item.label, props.highlightQuery)}
              </dt>
              <dd class="console-mono mt-1 min-w-0 text-xs leading-relaxed text-[var(--console-text)]">
                <PropertyValue value={segment.item.value} highlightQuery={props.highlightQuery} />
              </dd>
            </dl>
          )
        }
      </For>
    </div>
  );
}
