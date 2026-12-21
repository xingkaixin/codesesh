import { SMART_TAGS, type CustomTagSummary } from "@codesesh/contract";
import { Dialog } from "@base-ui/react/dialog";
import { useEffect, useMemo, useRef, useState } from "react";
import { useCustomTags } from "../hooks/useCustomTags";
import { useLocale } from "../hooks/useLocale";
import { t } from "../i18n/translate";
import { playSound } from "../lib/sound";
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
import { X } from "./ui/icons";
import { BusyButtonLabel } from "./ui/stable-button-label";

export const MAX_CUSTOM_TAG_LENGTH = 200;
const EMPTY_AVAILABLE_TAGS: CustomTagSummary[] = [];
const RESERVED_SMART_TAGS = new Set<string>(SMART_TAGS);

export interface SessionTagsTarget {
  sourceNodeId?: string;
  agentKey: string;
  sessionId: string;
  title: string;
  customTags: string[];
}

type Submission =
  | { status: "editing" }
  | { status: "submitting" }
  | { status: "failed"; message: string };

interface SessionTagsDialogProps {
  target: SessionTagsTarget | null;
  availableTags?: CustomTagSummary[];
  onClose: () => void;
  onSave: (tags: string[]) => Promise<void>;
}

function normalizeTag(raw: string): string {
  return raw.trim().toLowerCase();
}

export function SessionTagsDialog(props: SessionTagsDialogProps) {
  useLocale();

  const { target } = props;
  const stateKey = target
    ? `${target.sourceNodeId ?? "local"}/${target.agentKey}/${target.sessionId}`
    : "closed";
  return <SessionTagsDialogState key={stateKey} {...props} />;
}

function SessionTagsDialogState({
  target,
  availableTags: availableTagsProp,
  onClose,
  onSave,
}: SessionTagsDialogProps) {
  useLocale();

  const customTagsQuery = useCustomTags(target !== null && availableTagsProp === undefined);
  const availableTags = availableTagsProp ?? customTagsQuery.data ?? EMPTY_AVAILABLE_TAGS;

  const [tags, setTags] = useState<string[]>(() => {
    const initial: string[] = [];
    for (const raw of target?.customTags ?? []) {
      const normalized = normalizeTag(raw);
      if (normalized && !initial.includes(normalized)) {
        initial.push(normalized);
      }
    }
    return initial;
  });
  const [draft, setDraft] = useState("");
  const [submission, setSubmission] = useState<Submission>({ status: "editing" });
  const activeRequest = useRef<symbol | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const saving = submission.status === "submitting";
  const error = submission.status === "failed" ? submission.message : null;

  useEffect(
    () => () => {
      activeRequest.current = null;
    },
    [],
  );

  const suggestions = useMemo(() => {
    const query = normalizeTag(draft);
    const existing = new Set(tags);
    return availableTags
      .filter((item) => {
        if (existing.has(item.tag)) return false;
        if (!query) return true;
        return item.tag.includes(query);
      })
      .slice(0, 8);
  }, [availableTags, draft, tags]);

  const validateTag = (normalized: string): string | null => {
    if (normalized.length > MAX_CUSTOM_TAG_LENGTH) {
      return "Tag must be 200 characters or fewer.";
    }
    if (normalized.includes(",")) {
      return "Tags cannot contain commas.";
    }
    if (RESERVED_SMART_TAGS.has(normalized)) {
      return "Built-in smart tag names cannot be used as custom tags.";
    }
    return null;
  };

  const addTag = (raw: string): boolean => {
    const normalized = normalizeTag(raw);
    if (!normalized) return false;
    const validationError = validateTag(normalized);
    if (validationError) {
      setSubmission({
        status: "failed",
        message: validationError,
      });
      return false;
    }
    setSubmission({ status: "editing" });
    setTags((current) => (current.includes(normalized) ? current : [...current, normalized]));
    setDraft("");
    return true;
  };

  const removeTag = (tagToRemove: string) => {
    setSubmission({ status: "editing" });
    setTags((current) => current.filter((item) => item !== tagToRemove));
  };

  const saveTags = async () => {
    if (!target || activeRequest.current) return;
    const pending = normalizeTag(draft);
    if (pending) {
      const validationError = validateTag(pending);
      if (validationError) {
        setSubmission({
          status: "failed",
          message: validationError,
        });
        return;
      }
    }
    const nextTags = pending && !tags.includes(pending) ? [...tags, pending] : tags;

    const request = Symbol();
    activeRequest.current = request;
    setSubmission({ status: "submitting" });
    try {
      await onSave(nextTags);
      if (activeRequest.current !== request) return;
      activeRequest.current = null;
      setSubmission({ status: "editing" });
      playSound("action.success");
      onClose();
    } catch (operationError) {
      if (activeRequest.current !== request) return;
      activeRequest.current = null;
      playSound("feedback.error");
      setSubmission({
        status: "failed",
        message:
          operationError instanceof Error
            ? operationError.message
            : "Could not update session tags.",
      });
    }
  };

  return (
    <Dialog.Root open={target !== null} onOpenChange={(open) => (!open ? onClose() : undefined)}>
      <Dialog.Portal>
        <Dialog.Backdrop className="motion-backdrop fixed inset-0 z-50 bg-[var(--scrim)]" />
        <Dialog.Popup className={`${DIALOG_POPUP_CLASS} max-w-[460px]`}>
          <div className={DIALOG_HEADER_CLASS}>
            <div>
              <Dialog.Title className={DIALOG_TITLE_CLASS}>{t("Manage tags")}</Dialog.Title>
              <Dialog.Description className={DIALOG_DESCRIPTION_CLASS}>
                {t("Custom tags stay in CodeSesh and never change the original session file.")}
              </Dialog.Description>
            </div>
          </div>
          <div className={DIALOG_BODY_CLASS}>
            {tags.length > 0 ? (
              <div className="flex flex-wrap gap-1.5" role="list" aria-label={t("Session tags")}>
                {tags.map((tag) => (
                  <span
                    key={tag}
                    role="listitem"
                    className="inline-flex h-6 items-center gap-1 rounded-md border border-[var(--console-border)] bg-[var(--console-surface-muted)] pr-1 pl-2 text-xs font-medium text-[var(--console-text)]"
                  >
                    <span className="max-w-[260px] truncate">{tag}</span>
                    <button
                      type="button"
                      disabled={saving}
                      onClick={() => removeTag(tag)}
                      aria-label={t("Remove tag {0}", [tag])}
                      className="inline-flex size-4 items-center justify-center rounded text-[var(--console-muted)] transition-colors hover:bg-[var(--console-surface)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                    >
                      <X className="size-3" aria-hidden="true" />
                    </button>
                  </span>
                ))}
              </div>
            ) : (
              <p className="text-xs text-[var(--console-muted)]">
                {t("No custom tags yet. Add a tag below to organize this session.")}
              </p>
            )}

            <div className={FIELD_LABEL_CLASS}>
              <label htmlFor="session-tag-input">{t("Add tag")}</label>
              <div className="flex items-center gap-2">
                <input
                  id="session-tag-input"
                  ref={inputRef}
                  autoFocus
                  autoComplete="off"
                  name="session-tag"
                  maxLength={MAX_CUSTOM_TAG_LENGTH}
                  placeholder={t("e.g. sprint-42, release-blocker")}
                  value={draft}
                  onChange={(event) => {
                    const value = event.target.value;
                    if (value.includes(",")) {
                      const parts = value.split(",");
                      for (let i = 0; i < parts.length - 1; i += 1) {
                        const part = parts[i];
                        if (part !== undefined) addTag(part);
                      }
                      setDraft(parts[parts.length - 1] ?? "");
                      return;
                    }
                    setDraft(value);
                  }}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      event.preventDefault();
                      if (draft.trim()) {
                        addTag(draft);
                      } else {
                        void saveTags();
                      }
                    } else if (event.key === "Backspace" && !draft && tags.length > 0) {
                      const lastTag = tags[tags.length - 1];
                      if (lastTag !== undefined) removeTag(lastTag);
                    }
                  }}
                  aria-invalid={error ? true : undefined}
                  aria-describedby={error ? "session-tags-error" : undefined}
                  className={INPUT_CLASS}
                />
                <button
                  type="button"
                  disabled={saving || !draft.trim()}
                  onClick={() => {
                    addTag(draft);
                    inputRef.current?.focus();
                  }}
                  className={`${BUTTON_OUTLINE_CLASS} shrink-0`}
                >
                  {t("Add")}
                </button>
              </div>
            </div>

            {suggestions.length > 0 ? (
              <div className="flex flex-col gap-1.5">
                <span className="text-[11px] font-medium text-[var(--console-muted)]">
                  {t("Existing tags")}
                </span>
                <div className="flex flex-wrap gap-1.5">
                  {suggestions.map((item) => (
                    <button
                      key={item.tag}
                      type="button"
                      disabled={saving}
                      onClick={() => {
                        addTag(item.tag);
                        inputRef.current?.focus();
                      }}
                      className="inline-flex h-6 items-center gap-1 rounded-md border border-dashed border-[var(--console-border)] bg-[var(--console-surface)] px-2 text-xs text-[var(--console-text-secondary)] transition-colors hover:border-[var(--console-text-secondary)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
                    >
                      <span>{item.tag}</span>
                      <span className="console-mono text-[10px] text-[var(--console-muted)]">
                        {item.count}
                      </span>
                    </button>
                  ))}
                </div>
              </div>
            ) : null}

            <div className="-mt-1 flex items-center justify-between gap-3">
              <p
                id="session-tags-error"
                aria-live="polite"
                className={
                  error
                    ? "min-h-4 text-xs text-[var(--console-error)]"
                    : "min-h-4 text-xs text-transparent select-none"
                }
              >
                {error ? t(error) : "\u00a0"}
              </p>
              <span className="console-mono shrink-0 text-[11px] text-[var(--console-muted)]">
                {draft.length} / {MAX_CUSTOM_TAG_LENGTH}
              </span>
            </div>
          </div>
          <div className={`${DIALOG_FOOTER_CLASS} justify-between`}>
            <button
              type="button"
              onClick={() => {
                setTags([]);
                setDraft("");
                setSubmission({ status: "editing" });
              }}
              disabled={saving || (tags.length === 0 && draft.length === 0)}
              className={`${BUTTON_GHOST_CLASS} text-[var(--console-error)]`}
            >
              {t("Clear tags")}
            </button>
            <div className="flex items-center gap-2">
              <Dialog.Close className={BUTTON_OUTLINE_CLASS}>{t("Cancel")}</Dialog.Close>
              <button
                type="button"
                disabled={saving}
                onClick={() => void saveTags()}
                className={BUTTON_PRIMARY_CLASS}
              >
                <BusyButtonLabel busy={saving} busyLabel={t("Saving…")}>
                  {t("Save tags")}
                </BusyButtonLabel>
              </button>
            </div>
          </div>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
