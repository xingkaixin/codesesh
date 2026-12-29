import { For, Show } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { renderHighlightedText } from "../HighlightedText";
import type { QuestionListItem } from "./types";

interface QuestionListOutputProps {
  questions: QuestionListItem[];
  highlightQuery?: string;
}

export function QuestionListOutput(props: QuestionListOutputProps): JSX.Element {
  return (
    <div class="space-y-3">
      <For each={props.questions}>
        {(question) => {
          const customAnswers = question.answers.filter(
            (answer) => !question.options.some((option) => option.label === answer),
          );
          return (
            <div class="overflow-hidden rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-sunken)]">
              <div class="border-b border-[var(--console-border)] bg-[var(--console-surface-muted)] px-3 py-2">
                <div class="flex flex-wrap items-center gap-2">
                  <Show when={question.header}>
                    {(header) => (
                      <span class="console-mono rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-1.5 py-0.5 text-[10px] font-semibold uppercase tracking-wide text-[var(--console-muted)]">
                        {header()}
                      </span>
                    )}
                  </Show>
                  <Show
                    when={question.answers.length > 0}
                    fallback={
                      <span class="console-mono text-[11px] font-semibold text-[var(--console-muted)]">
                        {question.unansweredLabel ?? t("Pending")}
                      </span>
                    }
                  >
                    <span class="console-mono text-[11px] font-semibold text-[var(--console-success)]">
                      {t("Answered")}
                    </span>
                  </Show>
                </div>
                <p class="mt-2 text-sm leading-relaxed text-[var(--console-text)]">
                  {renderHighlightedText(question.question, props.highlightQuery)}
                </p>
              </div>
              <div class="space-y-2 p-3">
                <For each={question.options}>
                  {(option) => {
                    const isSelected = question.answers.includes(option.label);
                    return (
                      <div
                        class={`rounded-sm border px-3 py-2 ${
                          isSelected
                            ? "border-[var(--console-success-border)] bg-[var(--console-success-bg)]"
                            : "border-[var(--console-border)] bg-[var(--console-surface)]"
                        }`}
                      >
                        <div class="flex flex-wrap items-center gap-2">
                          <span
                            class={`console-mono text-xs font-semibold ${
                              isSelected
                                ? "text-[var(--console-success)]"
                                : "text-[var(--console-text)]"
                            }`}
                          >
                            {renderHighlightedText(option.label, props.highlightQuery)}
                          </span>
                          <Show when={option.recommended}>
                            <span class="console-mono rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-muted)] px-1.5 py-0.5 text-[10px] text-[var(--console-muted)]">
                              {t("Recommended")}
                            </span>
                          </Show>
                          <Show when={isSelected}>
                            <span class="console-mono rounded-sm border border-[var(--console-success-border)] bg-[var(--console-surface)] px-1.5 py-0.5 text-[10px] text-[var(--console-success)]">
                              {t("Selected")}
                            </span>
                          </Show>
                        </div>
                        <Show when={option.description}>
                          {(description) => (
                            <p class="mt-1 text-xs leading-relaxed text-[var(--console-muted)]">
                              {renderHighlightedText(description(), props.highlightQuery)}
                            </p>
                          )}
                        </Show>
                      </div>
                    );
                  }}
                </For>
                <For each={customAnswers} keyed={false}>
                  {(answer) => (
                    <div class="rounded-sm border border-[var(--console-success-border)] bg-[var(--console-success-bg)] px-3 py-2">
                      <span class="console-mono text-[11px] font-semibold text-[var(--console-success)]">
                        {t("User answer")}
                      </span>
                      <p class="mt-1 whitespace-pre-wrap break-words text-sm leading-relaxed text-[var(--console-text)]">
                        {renderHighlightedText(answer(), props.highlightQuery)}
                      </p>
                    </div>
                  )}
                </For>
              </div>
            </div>
          );
        }}
      </For>
    </div>
  );
}
