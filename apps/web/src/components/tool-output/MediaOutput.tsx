import { For, Show, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import type { MediaItem } from "./types";
import { renderHighlightedText } from "../HighlightedText";
import { ProgressiveText } from "../ProgressiveContent";
import { INITIAL_CONTENT_RENDER_BUDGETS } from "../../lib/content-render-budget";
import { extractInlineImageDimensions } from "../../lib/local-media-policy";

function MediaFigure(props: { item: MediaItem; highlightQuery?: string }): JSX.Element {
  const [loaded, setLoaded] = createSignal(false);
  const intrinsic = createMemo(() => extractInlineImageDimensions(props.item.src));

  return (
    <figure class="overflow-hidden rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-muted)]">
      <Show
        when={intrinsic()}
        fallback={
          <img
            src={props.item.src}
            alt={props.item.alt}
            class="max-h-[520px] w-full object-contain"
            loading="lazy"
          />
        }
      >
        {(dims) => (
          <div class="flex w-full justify-center">
            <div
              class="relative max-h-[520px] max-w-full overflow-hidden"
              style={{
                "aspect-ratio": `${dims().width} / ${dims().height}`,
                width: `${Math.min(dims().width, Math.max(1, Math.round((520 * dims().width) / dims().height)))}px`,
              }}
            >
              <Show when={!loaded()}>
                <div aria-hidden="true" class="skeleton-shimmer absolute inset-0" />
              </Show>
              <img
                src={props.item.src}
                alt={props.item.alt}
                width={dims().width}
                height={dims().height}
                onLoad={() => setLoaded(true)}
                onError={() => setLoaded(true)}
                class={`h-full w-full object-contain transition-opacity duration-200 motion-reduce:transition-none ${
                  loaded() ? "opacity-100" : "opacity-0"
                }`}
                loading="lazy"
              />
            </div>
          </div>
        )}
      </Show>
      <Show when={props.item.caption}>
        {(caption) => (
          <figcaption class="console-mono border-t border-[var(--console-border)] px-3 py-2 text-[11px] text-[var(--console-muted)]">
            {renderHighlightedText(caption(), props.highlightQuery)}
          </figcaption>
        )}
      </Show>
    </figure>
  );
}

export function MediaOutput(props: {
  items: MediaItem[];
  text?: string;
  highlightQuery?: string;
}): JSX.Element {
  return (
    <div class="space-y-3">
      <div class={`grid gap-3 ${props.items.length > 1 ? "sm:grid-cols-2" : ""}`}>
        <For each={props.items}>
          {(item) => <MediaFigure item={item} highlightQuery={props.highlightQuery} />}
        </For>
      </div>
      <Show when={props.text}>
        {(text) => (
          <ProgressiveText text={text()} initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.plain}>
            {(visibleText) => (
              <pre class="console-mono whitespace-pre-wrap break-words rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-sunken)] p-3 text-xs leading-relaxed text-[var(--console-text)]">
                {renderHighlightedText(visibleText, props.highlightQuery)}
              </pre>
            )}
          </ProgressiveText>
        )}
      </Show>
    </div>
  );
}
