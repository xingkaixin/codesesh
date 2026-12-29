import { Show } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../i18n/translate";
import { Menu } from "./ui/popup-menu";
import { Copy, MoreHorizontal, Pencil, Star } from "./ui/icons";

export function SessionActionMenuItems(props: {
  bookmarked: boolean;
  onCopyAsMarkdown?: () => void;
  onRename: () => void;
  onToggleBookmark: () => void;
}): JSX.Element {
  return (
    <>
      <Menu.Item
        onClick={() => props.onRename()}
        class="motion-hover motion-press flex w-full items-center gap-2 rounded-md p-2 text-left text-xs text-[var(--console-text)] hover:bg-[var(--brand-soft)] data-[highlighted]:bg-[var(--brand-soft)] focus-visible:outline-none"
      >
        <Pencil class="size-3.5" aria-hidden="true" /> {t("Rename")}
      </Menu.Item>
      <Show when={props.onCopyAsMarkdown}>
        {(copy) => (
          <Menu.Item
            onClick={() => copy()()}
            class="motion-hover motion-press flex w-full items-center gap-2 rounded-md p-2 text-left text-xs text-[var(--console-text)] hover:bg-[var(--brand-soft)] data-[highlighted]:bg-[var(--brand-soft)] focus-visible:outline-none"
          >
            <Copy class="size-3.5" aria-hidden="true" /> {t("Copy as Markdown")}
          </Menu.Item>
        )}
      </Show>
      <Menu.Item
        onClick={() => props.onToggleBookmark()}
        class="motion-hover motion-press flex w-full items-center gap-2 rounded-md p-2 text-left text-xs text-[var(--console-text)] hover:bg-[var(--brand-soft)] data-[highlighted]:bg-[var(--brand-soft)] focus-visible:outline-none"
      >
        <Star
          class="size-3.5"
          fill={props.bookmarked ? "currentColor" : "none"}
          aria-hidden="true"
        />
        {props.bookmarked ? t("Remove bookmark") : t("Add bookmark")}
      </Menu.Item>
    </>
  );
}

export function SessionActionsMenu(props: {
  bookmarked: boolean;
  onCopyAsMarkdown?: () => void;
  onRename: () => void;
  onToggleBookmark: () => void;
}): JSX.Element {
  const triggerRef: { current: HTMLButtonElement | null } = { current: null };

  return (
    <Menu.Root modal={false}>
      <Menu.Trigger
        ref={(el) => {
          triggerRef.current = el;
        }}
        aria-label={t("Session options")}
        onClick={(event) => event.stopPropagation()}
        class="motion-hover motion-press inline-flex size-6 shrink-0 items-center justify-center rounded-sm border border-transparent text-[var(--console-muted)] hover:border-[var(--console-border)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-bg)] focus-visible:outline-none"
      >
        <MoreHorizontal class="size-3.5" aria-hidden="true" />
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Positioner side="bottom" align="end" sideOffset={4} class="z-50">
          <Menu.Popup
            finalFocus={triggerRef}
            class="motion-menu w-44 rounded-lg border border-[var(--console-border)] bg-[var(--console-bg)] p-1.5 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
          >
            <SessionActionMenuItems
              bookmarked={props.bookmarked}
              onCopyAsMarkdown={props.onCopyAsMarkdown}
              onRename={props.onRename}
              onToggleBookmark={props.onToggleBookmark}
            />
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
  );
}
