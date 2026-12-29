import { For, Match, Switch } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { CodeHighlighter } from "./CodeHighlighter";
import type { FileSectionItem } from "./types";
import { UnifiedDiffOutput } from "./UnifiedDiffOutput";
import { ProgressiveText } from "../ProgressiveContent";
import { INITIAL_CONTENT_RENDER_BUDGETS } from "../../lib/content-render-budget";
import { renderHighlightedText } from "../HighlightedText";
import { ScrollArea } from "../ui/scroll-area";

interface FileSectionsOutputProps {
  sections: FileSectionItem[];
  highlightQuery?: string;
}

function FileSectionContent(props: {
  section: FileSectionItem;
  highlightQuery?: string;
}): JSX.Element {
  const hasText = () => Boolean(props.section.text);
  const outputText = () => props.section.text || t("No output captured.");
  const activeHighlight = () => (hasText() ? props.highlightQuery : undefined);

  return (
    <Switch
      fallback={
        <ScrollArea
          capThumb
          class="bg-[var(--console-surface-sunken)]"
          viewportClassName="max-h-[420px] overflow-auto"
        >
          <CodeHighlighter
            language={props.section.language}
            text={outputText()}
            highlightQuery={activeHighlight()}
          />
        </ScrollArea>
      }
    >
      <Match when={!props.section.isCode || props.section.language === "text"}>
        <ProgressiveText
          text={outputText()}
          highlightQuery={activeHighlight()}
          initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.plain}
        >
          {(visibleText) => (
            <ScrollArea
              as="pre"
              capThumb
              viewportClassName="console-mono max-h-[420px] overflow-auto whitespace-pre-wrap break-all p-3 text-xs leading-relaxed text-[var(--console-text)]"
            >
              {renderHighlightedText(visibleText, activeHighlight())}
            </ScrollArea>
          )}
        </ProgressiveText>
      </Match>
      <Match when={props.section.language === "diff"}>
        <UnifiedDiffOutput text={outputText()} highlightQuery={activeHighlight()} />
      </Match>
    </Switch>
  );
}

export function FileSectionsOutput(props: FileSectionsOutputProps): JSX.Element {
  return (
    <div class="space-y-3">
      <For each={props.sections}>
        {(section) => (
          <div class="overflow-hidden rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-sunken)]">
            <div class="border-b border-[var(--console-border)] bg-[var(--console-surface-muted)] px-3 py-1.5">
              <div class="flex items-center gap-2">
                <span class="console-mono rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-[var(--console-muted)]">
                  {section.operation}
                </span>
                <span class="console-mono text-[11px] font-semibold text-[var(--console-muted)]">
                  {renderHighlightedText(section.label, props.highlightQuery)}
                </span>
              </div>
            </div>
            <FileSectionContent section={section} highlightQuery={props.highlightQuery} />
          </div>
        )}
      </For>
    </div>
  );
}
