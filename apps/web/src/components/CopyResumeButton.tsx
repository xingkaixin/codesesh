import { Show, createEffect, createMemo, createSignal } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../i18n/translate";
import { buildResumeCommand } from "../lib/build-resume-command";
import { writeToClipboard } from "../lib/clipboard";
import { cn } from "../lib/utils";
import { Check, Copy } from "./ui/icons";
import { StableSwapLabel } from "./ui/stable-button-label";

interface CopyResumeButtonProps {
  /** Session ID, will be shell-quoted into the resume command. */
  sessionId: string;
  resumeCommandPrefix: string | null;
  /**
   * Session directory — pass `session.directory` from SessionHead.
   *
   * Why this field specifically: SessionHead.directory is the actual working
   * directory at session start. For worktree sessions this is the worktree
   * path, not the main repo root, so resume must be invoked from there to find
   * the same context.
   */
  directory?: string | null;
  class?: string;
  descriptionId?: string;
}

export function CopyResumeButton(props: CopyResumeButtonProps): JSX.Element {
  const [copied, setCopied] = createSignal(false);
  const command = createMemo(() =>
    buildResumeCommand({
      resumeCommandPrefix: props.resumeCommandPrefix,
      sessionId: props.sessionId,
      directory: props.directory,
    }),
  );

  createEffect(
    () => copied(),
    (isCopied) => {
      if (!isCopied) return;
      const timer = window.setTimeout(() => setCopied(false), 1500);
      return () => window.clearTimeout(timer);
    },
  );

  return (
    <Show when={command()}>
      {(cmd) => (
        <button
          type="button"
          aria-describedby={props.descriptionId}
          onClick={(event) => {
            event.preventDefault();
            event.stopPropagation();
            void writeToClipboard(cmd()).then((ok) => {
              if (ok) setCopied(true);
            });
          }}
          aria-label={
            copied()
              ? t("Resume command copied: {0}", [cmd()])
              : t("Copy resume command: {0}", [cmd()])
          }
          title={copied() ? t("Copied: {0}", [cmd()]) : t("Copy: {0}", [cmd()])}
          class={cn(
            "motion-hover motion-press inline-flex items-center gap-1.5 rounded-md border px-3 py-1.5 text-xs font-medium focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-bg)] focus-visible:outline-none",
            copied()
              ? "border-[var(--positive)] bg-[var(--positive-soft)] text-[var(--positive)]"
              : "border-[var(--brand)] bg-[var(--brand)] text-[var(--brand-fg)] hover:border-[var(--brand-hover)] hover:bg-[var(--brand-hover)]",
            props.class,
          )}
        >
          <Show when={copied()} fallback={<Copy class="size-3.5 shrink-0" strokeWidth={1.8} />}>
            <Check class="size-3.5 shrink-0" strokeWidth={1.8} />
          </Show>
          <StableSwapLabel
            active={copied()}
            activeLabel={t("Copied")}
            inactiveLabel={t("Copy resume")}
          />
          <span class="sr-only" aria-live="polite">
            {copied() ? t("Resume command copied") : ""}
          </span>
        </button>
      )}
    </Show>
  );
}
