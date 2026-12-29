import { createEffect, createSignal, onCleanup } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../i18n/translate";
import { playSound } from "../lib/sound";
import { Dialog } from "./ui/dialog";
import {
  BUTTON_GHOST_CLASS,
  BUTTON_OUTLINE_CLASS,
  BUTTON_PRIMARY_CLASS,
  DIALOG_BODY_CLASS,
  DIALOG_DESCRIPTION_CLASS,
  DIALOG_FOOTER_CLASS,
  DIALOG_HEADER_CLASS,
  DIALOG_POPUP_CLASS,
  DIALOG_TITLE_CLASS,
  FIELD_LABEL_CLASS,
  INPUT_CLASS,
} from "./ui/dialog-styles";
import { BusyButtonLabel } from "./ui/stable-button-label";

export interface SessionAliasTarget {
  sourceNodeId?: string;
  agentKey: string;
  sessionId: string;
  title: string;
  displayTitle?: string;
}

type Submission =
  | { status: "editing" }
  | { status: "submitting" }
  | { status: "failed"; message: string };

interface SessionAliasDialogProps {
  target: SessionAliasTarget | null;
  onClose: () => void;
  onSave: (alias: string) => Promise<void>;
  onRemove: () => Promise<void>;
}

export function SessionAliasDialog(props: SessionAliasDialogProps): JSX.Element {
  const [alias, setAlias] = createSignal(props.target?.displayTitle ?? props.target?.title ?? "");
  const [submission, setSubmission] = createSignal<Submission>({ status: "editing" });
  // Identifies the request this mounted dialog is waiting on, so a result that
  // arrives after the dialog closed cannot close a dialog reopened for another session.
  let activeRequest: symbol | null = null;

  createEffect(
    () => (props.target ? `${props.target.agentKey}/${props.target.sessionId}` : null),
    () => {
      activeRequest = null;
      setAlias(props.target?.displayTitle ?? props.target?.title ?? "");
      setSubmission({ status: "editing" });
    },
  );

  onCleanup(() => {
    activeRequest = null;
  });

  const saving = () => submission().status === "submitting";
  const error = () => {
    const sub = submission();
    return sub.status === "failed" ? sub.message : null;
  };

  const runOperation = async (operation: () => Promise<void>, fallbackError: string) => {
    if (activeRequest) return;
    const request = Symbol();
    activeRequest = request;
    setSubmission({ status: "submitting" });
    try {
      await operation();
      if (activeRequest !== request) return;
      activeRequest = null;
      setSubmission({ status: "editing" });
      playSound("action.success");
      props.onClose();
    } catch (operationError) {
      if (activeRequest !== request) return;
      activeRequest = null;
      playSound("feedback.error");
      setSubmission({
        status: "failed",
        message: operationError instanceof Error ? operationError.message : fallbackError,
      });
    }
  };

  const saveAlias = async () => {
    const current = props.target;
    if (!current) return;
    const nextAlias = alias().trim();
    if (!nextAlias || nextAlias === current.title.trim()) {
      await removeAlias();
      return;
    }

    await runOperation(() => props.onSave(nextAlias), "Could not rename this session.");
  };

  const removeAlias = async () => {
    if (!props.target) return;
    await runOperation(() => props.onRemove(), "Could not restore the title.");
  };

  return (
    <Dialog.Root
      open={props.target !== null}
      onOpenChange={(open) => (!open ? props.onClose() : undefined)}
    >
      <Dialog.Portal>
        <Dialog.Backdrop class="motion-backdrop fixed inset-0 z-50 bg-[var(--scrim)]" />
        <Dialog.Popup class={`${DIALOG_POPUP_CLASS} max-w-[440px]`}>
          <div class={DIALOG_HEADER_CLASS}>
            <div>
              <Dialog.Title class={DIALOG_TITLE_CLASS}>{t("Rename session")}</Dialog.Title>
              <Dialog.Description class={DIALOG_DESCRIPTION_CLASS}>
                {t("Custom titles stay in CodeSesh and never change the original session file.")}
              </Dialog.Description>
            </div>
          </div>
          <div class={DIALOG_BODY_CLASS}>
            <label class={FIELD_LABEL_CLASS}>
              {t("Session title")}
              <input
                autofocus
                autocomplete="off"
                name="session-title"
                maxlength={160}
                value={alias()}
                onInput={(event) => setAlias(event.currentTarget.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") void saveAlias();
                }}
                aria-invalid={error() ? "true" : undefined}
                aria-describedby={error() ? "session-alias-error" : undefined}
                class={INPUT_CLASS}
              />
            </label>
            <div class="-mt-2.5 flex items-center justify-between gap-3">
              <p
                id="session-alias-error"
                aria-live="polite"
                class={
                  error()
                    ? "min-h-4 text-xs text-[var(--console-error)]"
                    : "min-h-4 text-xs text-transparent select-none"
                }
              >
                {error() ? t(error()!) : "\u00a0"}
              </p>
              <span class="console-mono shrink-0 text-[11px] text-[var(--console-muted)]">
                {alias().length} / 160
              </span>
            </div>
          </div>
          <div class={`${DIALOG_FOOTER_CLASS} justify-between`}>
            <button
              type="button"
              onClick={() => void removeAlias()}
              disabled={saving() || !props.target?.displayTitle}
              class={`${BUTTON_GHOST_CLASS} text-[var(--console-error)]`}
            >
              {t("Remove custom title")}
            </button>
            <div class="flex items-center gap-2">
              <Dialog.Close class={BUTTON_OUTLINE_CLASS}>{t("Cancel")}</Dialog.Close>
              <button
                type="button"
                disabled={saving()}
                onClick={() => void saveAlias()}
                class={BUTTON_PRIMARY_CLASS}
              >
                <BusyButtonLabel busy={saving()} busyLabel={t("Saving…")}>
                  {t("Save title")}
                </BusyButtonLabel>
              </button>
            </div>
          </div>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
