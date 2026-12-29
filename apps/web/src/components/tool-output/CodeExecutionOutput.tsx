import { Show, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { buildHighlightPattern, matchesHighlightPattern } from "../../lib/search-highlight";
import { CopyButton } from "../nodes/CopyButton";
import { ScrollArea } from "../ui/scroll-area";
import { CodeHighlighter } from "./CodeHighlighter";
import type { CodeExecutionToolOutputContent } from "./types";

export function CodeExecutionOutput(props: {
  content: CodeExecutionToolOutputContent;
  highlightQuery?: string;
  children: JSX.Element;
}): JSX.Element {
  const sourceMatches = Boolean(
    props.content.source &&
    matchesHighlightPattern(props.content.source, buildHighlightPattern(props.highlightQuery)),
  );
  const [open, setOpen] = createSignal(props.content.failed || sourceMatches);

  return (
    <div class="min-w-0 space-y-3">
      {props.children}
      <Show when={props.content.source}>
        {(source) => (
          <details
            open={open()}
            onToggle={(event) => setOpen(event.currentTarget.open)}
            class="min-w-0 border-t border-[var(--console-border)] pt-1"
          >
            <summary class="cursor-pointer rounded-sm py-2 text-xs font-semibold text-[var(--console-muted)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand)]">
              {t("Source code")} ·{" "}
              {props.content.language === "javascript" ? "JavaScript" : "TypeScript"}
            </summary>
            <Show when={open()}>
              <div class="space-y-2">
                <div class="flex justify-end">
                  <CopyButton value={source()} label={t("Copy source")} />
                </div>
                <ScrollArea
                  capThumb
                  class="rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-sunken)]"
                  viewportClassName="max-h-[420px] overflow-auto"
                >
                  <CodeHighlighter
                    language={props.content.language}
                    text={source()}
                    highlightQuery={props.highlightQuery}
                  />
                </ScrollArea>
              </div>
            </Show>
          </details>
        )}
      </Show>
    </div>
  );
}
