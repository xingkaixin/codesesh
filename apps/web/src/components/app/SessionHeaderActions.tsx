import { Menu } from "../ui/popup-menu";
import { useRef } from "react";
import { Link } from "react-router-dom";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { buildResumeCommand } from "../../lib/build-resume-command";
import { writeToClipboard } from "../../lib/clipboard";
import { CopyResumeButton } from "../CopyResumeButton";
import { SessionActionMenuItems } from "../SessionActionsMenu";
import { Bookmark, Copy, MoreHorizontal, Receipt } from "../ui/icons";

const ICON_BUTTON_CLASS =
  "inline-flex size-7 items-center justify-center rounded-md text-[var(--console-muted)] motion-hover motion-press hover:bg-[var(--console-sidebar-accent)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none";

const MENU_EXTRA_ITEM_CLASS =
  "flex w-full items-center gap-2 rounded-md px-2 py-2 text-left text-xs text-[var(--console-text)] outline-none data-[highlighted]:bg-[var(--brand-soft)]";

export function SessionHeaderActions({
  back,
  bookmarked,
  onToggleBookmark,
  onManageTags,
  onRename,
  onCopyAsMarkdown,
  onOpenReceipt,
  resume,
  resumeDescriptionId,
}: {
  back: { to: string; label: string } | null;
  bookmarked: boolean;
  onToggleBookmark: () => void;
  onManageTags?: () => void;
  onRename: () => void;
  onCopyAsMarkdown: () => void;
  onOpenReceipt?: (() => void) | null;
  resume: { resumeCommandPrefix: string | null; sessionId: string; directory?: string | null };
  resumeDescriptionId: string;
}) {
  useLocale();
  const menuTriggerRef = useRef<HTMLButtonElement>(null);
  const resumeCommand = buildResumeCommand(resume);

  return (
    <>
      {back ? (
        <Link
          to={back.to}
          className="hidden h-7 items-center gap-1.5 rounded-md px-2.5 text-xs text-[var(--console-text)] motion-hover hover:bg-[var(--console-sidebar-accent)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none min-[1025px]:inline-flex"
        >
          <kbd
            aria-hidden
            className="hidden h-[18px] items-center rounded-[4px] border border-b-2 border-[var(--console-border)] bg-[var(--console-surface)] px-[5px] text-[10px] font-semibold text-[var(--console-muted)] sm:inline-flex"
          >
            Esc
          </kbd>
          {back.label}
        </Link>
      ) : null}
      <button
        type="button"
        aria-pressed={bookmarked}
        aria-label={bookmarked ? t("Remove bookmark") : t("Add bookmark")}
        title={bookmarked ? t("Remove bookmark") : t("Add bookmark")}
        onClick={onToggleBookmark}
        className={ICON_BUTTON_CLASS}
      >
        <Bookmark
          aria-hidden="true"
          className={bookmarked ? "size-4 text-[var(--brand)]" : "size-4"}
          fill={bookmarked ? "currentColor" : "none"}
        />
      </button>
      <Menu.Root modal={false}>
        <Menu.Trigger
          ref={menuTriggerRef}
          aria-label={t("Session options")}
          className={ICON_BUTTON_CLASS}
        >
          <MoreHorizontal aria-hidden="true" className="size-4" />
        </Menu.Trigger>
        <Menu.Portal>
          <Menu.Positioner side="bottom" align="end" sideOffset={6} className="z-50">
            <Menu.Popup
              finalFocus={menuTriggerRef}
              className="motion-menu w-52 rounded-lg border border-[var(--console-border)] bg-[var(--console-bg)] p-1.5 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
            >
              <div className="px-2 pt-1.5 pb-1 text-[11px] text-[var(--console-muted)]">
                {t("Session options")}
              </div>
              <SessionActionMenuItems
                bookmarked={bookmarked}
                onCopyAsMarkdown={onCopyAsMarkdown}
                onManageTags={onManageTags}
                onRename={onRename}
                onToggleBookmark={onToggleBookmark}
              />
              {resumeCommand ? (
                <Menu.Item
                  onClick={() => void writeToClipboard(resumeCommand)}
                  className={`${MENU_EXTRA_ITEM_CLASS} sm:hidden`}
                >
                  <Copy aria-hidden="true" className="size-3.5 text-[var(--console-muted)]" />
                  <span>{t("Copy resume")}</span>
                </Menu.Item>
              ) : null}
              {onOpenReceipt ? (
                <Menu.Item
                  onClick={onOpenReceipt}
                  className={`${MENU_EXTRA_ITEM_CLASS} min-[1025px]:hidden`}
                >
                  <Receipt aria-hidden="true" className="size-3.5 text-[var(--console-muted)]" />
                  <span>{t("Session Receipt")}</span>
                </Menu.Item>
              ) : null}
            </Menu.Popup>
          </Menu.Positioner>
        </Menu.Portal>
      </Menu.Root>
      <CopyResumeButton
        key={resume.sessionId}
        {...resume}
        descriptionId={resumeDescriptionId}
        className="hidden sm:inline-flex"
      />
    </>
  );
}
