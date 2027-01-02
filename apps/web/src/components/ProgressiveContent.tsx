import { Show, createEffect, createMemo, createSignal, type Accessor } from "solid-js";
import type { JSX } from "@solidjs/web";
import { buildHighlightPattern } from "../lib/search-highlight";
import { formatNumber } from "../lib/format";
import { t } from "../i18n/translate";
import { Check, Copy } from "./ui/icons";
import { StableSwapLabel } from "./ui/stable-button-label";
import { writeToClipboard } from "../lib/clipboard";
import {
  buildTextRenderPreview,
  growContentRenderBudget,
  type ContentRenderBudget,
} from "../lib/content-render-budget";

type CopySource = string | (() => string);

interface ContentRenderControlsProps {
  copySource: CopySource;
  onRenderMore: () => void;
  rendered: number;
  total: number;
  unit: "characters" | "lines";
}

export function ContentRenderControls(props: ContentRenderControlsProps): JSX.Element {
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
    <div class="console-mono mt-2 flex flex-wrap items-center gap-2 rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-muted)] px-2.5 py-2 text-[11px] text-[var(--console-muted)]">
      <span class="mr-auto tabular-nums">
        {t("Showing {0} of {1}", [formatNumber(props.rendered), formatNumber(props.total)])}{" "}
        {t(props.unit)}
      </span>
      <button
        type="button"
        onClick={() => props.onRenderMore()}
        aria-label={t("Render more content")}
        class="motion-hover motion-press rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-2 py-1 font-semibold text-[var(--console-text)] hover:border-[var(--console-border-strong)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)]"
      >
        {t("Render more")}
      </button>
      <button
        type="button"
        onClick={() => {
          const text =
            typeof props.copySource === "function" ? props.copySource() : props.copySource;
          void writeToClipboard(text).then((ok) => {
            if (ok) setCopied(true);
          });
        }}
        aria-label={copied() ? t("Full content copied") : t("Copy full content")}
        class="motion-hover motion-press inline-flex items-center gap-1 rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-2 py-1 font-semibold text-[var(--console-text)] hover:border-[var(--console-border-strong)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)]"
      >
        <Show when={copied()} fallback={<Copy class="size-3 shrink-0" />}>
          <Check class="size-3 shrink-0" />
        </Show>
        <StableSwapLabel
          active={copied()}
          activeLabel={t("Copied")}
          inactiveLabel={t("Copy full")}
        />
      </button>
      <span class="sr-only" aria-live="polite">
        {copied() ? t("Full content copied") : ""}
      </span>
    </div>
  );
}

interface ProgressiveTextProps {
  text: string;
  initialBudget: ContentRenderBudget;
  highlightQuery?: string;
  children: (visibleText: string) => JSX.Element;
}

interface ProgressiveRenderTotals {
  characters?: number;
  lines?: number;
}

export function useProgressiveRenderBudget(
  source: Accessor<unknown>,
  initialBudget: ContentRenderBudget | Accessor<ContentRenderBudget>,
  totals: Accessor<ProgressiveRenderTotals>,
) {
  const [expanded, setExpanded] = createSignal<{
    source: unknown;
    budget: ContentRenderBudget;
  } | null>(null);

  const resolvedInitial = () =>
    typeof initialBudget === "function" ? initialBudget() : initialBudget;

  const budget = createMemo(() => {
    const current = expanded();
    return current && Object.is(current.source, source()) ? current.budget : resolvedInitial();
  });

  return {
    get budget() {
      return budget();
    },
    renderMore: () => {
      const currentTotals = totals();
      setExpanded({
        source: source(),
        budget: growContentRenderBudget(
          budget(),
          currentTotals.characters ?? Number.MAX_SAFE_INTEGER,
          currentTotals.lines ?? Number.MAX_SAFE_INTEGER,
        ),
      });
    },
  };
}

function previewMatchPosition(root: HTMLDivElement | undefined) {
  const mark = root?.querySelector("mark");
  if (!root || !mark) return;
  // The transcript owns its own search jump. Scroll only the bounded output pane.
  for (
    let pane = mark.parentElement;
    pane && pane !== root.parentElement?.parentElement;
    pane = pane.parentElement
  ) {
    if (
      pane.scrollHeight > pane.clientHeight &&
      /^(auto|scroll)$/.test(getComputedStyle(pane).overflowY)
    ) {
      const rect = mark.getBoundingClientRect();
      return { pane, offset: rect.top - pane.getBoundingClientRect().top, height: rect.height };
    }
  }
}

export function ProgressiveText(props: ProgressiveTextProps): JSX.Element {
  const budgetState = useProgressiveRenderBudget(
    () => props.text,
    () => props.initialBudget,
    () => ({
      characters: props.text.length,
      lines: props.text.length + 1,
    }),
  );

  const match = createMemo(
    () => buildHighlightPattern(props.highlightQuery)?.exec(props.text) ?? null,
  );
  const prefix = createMemo(() => buildTextRenderPreview(props.text, budgetState.budget));
  const preview = createMemo(
    () => {
      const base = prefix();
      if (!base.truncated) return base;
      const m = match();
      if (!m || m.index + m[0].length <= base.renderedCharacters) {
        return base;
      }
      const currentBudget = budgetState.budget;
      const text = props.text;
      const earliest = Math.max(0, m.index - Math.floor(currentBudget.maxCharacters / 2));
      let start = m.index;
      let lines = 0;
      while (start > earliest) {
        if (text.charAt(start - 1) === "\n" && ++lines >= Math.ceil(currentBudget.maxLines / 2)) {
          break;
        }
        start--;
      }
      if (start > 0 && text.charCodeAt(start) >= 0xdc00 && text.charCodeAt(start) <= 0xdfff) {
        start++;
      }
      const excerpt = buildTextRenderPreview(text.slice(start), currentBudget);
      return {
        ...excerpt,
        text: (start > 0 ? "…" : "") + excerpt.text,
        truncated: start > 0 || excerpt.truncated,
      };
    },
    {
      equals: (prev, next) =>
        prev.text === next.text &&
        prev.renderedCharacters === next.renderedCharacters &&
        prev.truncated === next.truncated,
    },
  );

  let previewEl: HTMLDivElement | undefined;
  let readingOffset: number | null = null;

  createEffect(
    () => [match(), budgetState.budget] as const,
    ([m]) => {
      if (!m) return;
      const previous = readingOffset;
      readingOffset = null;
      if (previous !== null) {
        const position = previewMatchPosition(previewEl);
        if (position) position.pane.scrollBy({ top: position.offset - previous });
        return;
      }
      const frame = requestAnimationFrame(() => {
        const position = previewMatchPosition(previewEl);
        if (!position) return;
        const { pane, offset, height } = position;
        if (offset < 0 || offset + height > pane.clientHeight) {
          pane.scrollBy({ top: offset - pane.clientHeight / 2 });
        }
      });
      return () => cancelAnimationFrame(frame);
    },
  );

  return (
    <div ref={(el) => (previewEl = el)} class="contents">
      {props.children(preview().text)}
      <Show when={preview().truncated}>
        <ContentRenderControls
          copySource={props.text}
          onRenderMore={() => {
            readingOffset = match() ? (previewMatchPosition(previewEl)?.offset ?? null) : null;
            budgetState.renderMore();
          }}
          rendered={preview().renderedCharacters}
          total={props.text.length}
          unit="characters"
        />
      </Show>
    </div>
  );
}
