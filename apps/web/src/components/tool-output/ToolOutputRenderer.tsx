import { For, Match, Switch } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { CodeHighlighter } from "./CodeHighlighter";
import { CodeExecutionOutput } from "./CodeExecutionOutput";
import { FileSectionsOutput } from "./FileSectionsOutput";
import { MediaOutput } from "./MediaOutput";
import { PropertyListOutput } from "./PropertyListOutput";
import { QuestionListOutput } from "./QuestionListOutput";
import { StructuredDiffOutput } from "./StructuredDiffOutput";
import { TaskListOutput } from "./TaskListOutput";
import { ThreadReadOutput } from "./ThreadReadOutput";
import type { PlainToolOutputContent, ToolOutputContent } from "./types";
import { UnifiedDiffOutput } from "./UnifiedDiffOutput";
import { ProgressiveText } from "../ProgressiveContent";
import { INITIAL_CONTENT_RENDER_BUDGETS } from "../../lib/content-render-budget";
import { renderHighlightedText } from "../HighlightedText";
import { ScrollArea } from "../ui/scroll-area";

interface ToolOutputRendererProps {
  outputContent: ToolOutputContent;
  highlightQuery?: string;
}

function PlainToolOutput(props: {
  content: PlainToolOutputContent;
  highlightQuery?: string;
}): JSX.Element {
  const hasCapturedOutput = () => Boolean(props.content.text);
  const outputText = () => props.content.text || t("No output captured.");
  const activeHighlight = () => (hasCapturedOutput() ? props.highlightQuery : undefined);

  return (
    <Switch
      fallback={
        <ScrollArea
          capThumb
          class="rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-sunken)]"
          viewportClassName="max-h-[420px] overflow-auto"
        >
          <CodeHighlighter
            language={props.content.language}
            text={outputText()}
            highlightQuery={activeHighlight()}
          />
        </ScrollArea>
      }
    >
      <Match when={!props.content.isCode || props.content.language === "text"}>
        <ProgressiveText
          text={outputText()}
          initialBudget={INITIAL_CONTENT_RENDER_BUDGETS.plain}
          highlightQuery={activeHighlight()}
        >
          {(visibleText) => (
            <ScrollArea
              as="pre"
              capThumb
              class="rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-sunken)]"
              viewportClassName="console-mono max-h-[420px] overflow-auto whitespace-pre-wrap break-words p-3 text-xs leading-relaxed text-[var(--console-text)]"
            >
              {renderHighlightedText(visibleText, activeHighlight())}
            </ScrollArea>
          )}
        </ProgressiveText>
      </Match>
      <Match when={props.content.language === "diff"}>
        <UnifiedDiffOutput text={outputText()} highlightQuery={activeHighlight()} />
      </Match>
    </Switch>
  );
}

export function ToolOutputRenderer(props: ToolOutputRendererProps): JSX.Element {
  return (
    <Switch>
      <Match when={props.outputContent.kind === "code-execution" ? props.outputContent : null}>
        {(content) => (
          <CodeExecutionOutput content={content()} highlightQuery={props.highlightQuery}>
            <For each={content().output}>
              {(block) => (
                <ToolOutputRenderer outputContent={block} highlightQuery={props.highlightQuery} />
              )}
            </For>
          </CodeExecutionOutput>
        )}
      </Match>
      <Match when={props.outputContent.kind === "thread-read" ? props.outputContent : null}>
        {(content) => (
          <ThreadReadOutput content={content()} highlightQuery={props.highlightQuery} />
        )}
      </Match>
      <Match when={props.outputContent.kind === "structured-diff" ? props.outputContent : null}>
        {(content) => (
          <StructuredDiffOutput blocks={content().blocks} highlightQuery={props.highlightQuery} />
        )}
      </Match>
      <Match when={props.outputContent.kind === "file-sections" ? props.outputContent : null}>
        {(content) => (
          <FileSectionsOutput sections={content().sections} highlightQuery={props.highlightQuery} />
        )}
      </Match>
      <Match when={props.outputContent.kind === "question-list" ? props.outputContent : null}>
        {(content) => (
          <QuestionListOutput
            questions={content().questions}
            highlightQuery={props.highlightQuery}
          />
        )}
      </Match>
      <Match when={props.outputContent.kind === "task-list" ? props.outputContent : null}>
        {(content) => (
          <TaskListOutput items={content().items} highlightQuery={props.highlightQuery} />
        )}
      </Match>
      <Match when={props.outputContent.kind === "media" ? props.outputContent : null}>
        {(content) => (
          <MediaOutput
            items={content().items}
            text={content().text}
            highlightQuery={props.highlightQuery}
          />
        )}
      </Match>
      <Match when={props.outputContent.kind === "property-list" ? props.outputContent : null}>
        {(content) => (
          <PropertyListOutput items={content().items} highlightQuery={props.highlightQuery} />
        )}
      </Match>
      <Match when={props.outputContent.kind === "plain" ? props.outputContent : null}>
        {(content) => <PlainToolOutput content={content()} highlightQuery={props.highlightQuery} />}
      </Match>
    </Switch>
  );
}
