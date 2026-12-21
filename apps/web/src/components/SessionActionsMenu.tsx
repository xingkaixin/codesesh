import { useLocale } from "../hooks/useLocale";
import { t } from "../i18n/translate";
import { Menu } from "./ui/popup-menu";
import { Copy, MoreHorizontal, Pencil, Star, Tag } from "./ui/icons";
import { useRef } from "react";

export function SessionActionMenuItems({
  bookmarked,
  onCopyAsMarkdown,
  onManageTags,
  onRename,
  onToggleBookmark,
}: {
  bookmarked: boolean;
  onCopyAsMarkdown?: () => void;
  onManageTags?: () => void;
  onRename: () => void;
  onToggleBookmark: () => void;
}) {
  useLocale();

  return (
    <>
      <Menu.Item
        onClick={onRename}
        className="motion-hover motion-press flex w-full items-center gap-2 rounded-md p-2 text-left text-xs text-[var(--console-text)] hover:bg-[var(--brand-soft)] data-[highlighted]:bg-[var(--brand-soft)] focus-visible:outline-none"
      >
        <Pencil className="size-3.5" aria-hidden="true" /> {t("Rename")}
      </Menu.Item>
      {onManageTags ? (
        <Menu.Item
          onClick={onManageTags}
          className="motion-hover motion-press flex w-full items-center gap-2 rounded-md p-2 text-left text-xs text-[var(--console-text)] hover:bg-[var(--brand-soft)] data-[highlighted]:bg-[var(--brand-soft)] focus-visible:outline-none"
        >
          <Tag className="size-3.5" aria-hidden="true" /> {t("Manage tags")}
        </Menu.Item>
      ) : null}
      {onCopyAsMarkdown ? (
        <Menu.Item
          onClick={onCopyAsMarkdown}
          className="motion-hover motion-press flex w-full items-center gap-2 rounded-md p-2 text-left text-xs text-[var(--console-text)] hover:bg-[var(--brand-soft)] data-[highlighted]:bg-[var(--brand-soft)] focus-visible:outline-none"
        >
          <Copy className="size-3.5" aria-hidden="true" /> {t("Copy as Markdown")}
        </Menu.Item>
      ) : null}
      <Menu.Item
        onClick={onToggleBookmark}
        className="motion-hover motion-press flex w-full items-center gap-2 rounded-md p-2 text-left text-xs text-[var(--console-text)] hover:bg-[var(--brand-soft)] data-[highlighted]:bg-[var(--brand-soft)] focus-visible:outline-none"
      >
        <Star className="size-3.5" fill={bookmarked ? "currentColor" : "none"} aria-hidden="true" />
        {bookmarked ? t("Remove bookmark") : t("Add bookmark")}
      </Menu.Item>
    </>
  );
}

export function SessionActionsMenu({
  bookmarked,
  onCopyAsMarkdown,
  onManageTags,
  onRename,
  onToggleBookmark,
}: {
  bookmarked: boolean;
  onCopyAsMarkdown?: () => void;
  onManageTags?: () => void;
  onRename: () => void;
  onToggleBookmark: () => void;
}) {
  useLocale();

  const triggerRef = useRef<HTMLButtonElement>(null);

  return (
    <Menu.Root modal={false}>
      <Menu.Trigger
        ref={triggerRef}
        aria-label={t("Session options")}
        onClick={(event) => event.stopPropagation()}
        className="motion-hover motion-press inline-flex size-6 shrink-0 items-center justify-center rounded-sm border border-transparent text-[var(--console-muted)] hover:border-[var(--console-border)] hover:bg-[var(--console-surface-muted)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-bg)] focus-visible:outline-none"
      >
        <MoreHorizontal className="size-3.5" aria-hidden="true" />
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Positioner side="bottom" align="end" sideOffset={4} className="z-50">
          <Menu.Popup
            finalFocus={triggerRef}
            className="motion-menu w-44 rounded-lg border border-[var(--console-border)] bg-[var(--console-bg)] p-1.5 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
          >
            <SessionActionMenuItems
              bookmarked={bookmarked}
              onCopyAsMarkdown={onCopyAsMarkdown}
              onManageTags={onManageTags}
              onRename={onRename}
              onToggleBookmark={onToggleBookmark}
            />
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
  );
}
