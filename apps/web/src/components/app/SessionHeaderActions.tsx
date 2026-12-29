import { Show, createMemo } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import { buildResumeCommand } from "../../lib/build-resume-command";
import { writeToClipboard } from "../../lib/clipboard";
import { Link } from "../../lib/router-link";
import { CopyResumeButton } from "../CopyResumeButton";
import { SessionActionMenuItems } from "../SessionActionsMenu";
import { Bookmark, Copy, MoreHorizontal, Receipt } from "../ui/icons";
import { Menu } from "../ui/popup-menu";

const ICON_BUTTON_CLASS =
  "inline-flex size-7 items-center justify-center rounded-md text-[var(--console-muted)] motion-hover motion-press hover:bg-[var(--console-sidebar-accent)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none";

const MENU_EXTRA_ITEM_CLASS =
  "flex w-full items-center gap-2 rounded-md px-2 py-2 text-left text-xs text-[var(--console-text)] outline-none data-[highlighted]:bg-[var(--brand-soft)]";

export function SessionHeaderActions(props: {
  back: { to: string; label: string } | null;
  bookmarked: boolean;
  onToggleBookmark: () => void;
  onRename: () => void;
  onCopyAsMarkdown: () => void;
  onOpenReceipt?: (() => void) | null;
  resume: { resumeCommandPrefix: string | null; sessionId: string; directory?: string | null };
  resumeDescriptionId: string;
}): JSX.Element {
  let menuTriggerEl: HTMLButtonElement | undefined;
  const resumeCommand = createMemo(() => buildResumeCommand(props.resume));

  return (
    <>
      <Show when={props.back}>
        {(back) => (
          <Link
            to={back().to}
            class="hidden h-7 items-center gap-1.5 rounded-md px-2.5 text-xs text-[var(--console-text)] motion-hover hover:bg-[var(--console-sidebar-accent)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none min-[1025px]:inline-flex"
          >
            <kbd
              aria-hidden="true"
              class="hidden h-[18px] items-center rounded-[4px] border border-b-2 border-[var(--console-border)] bg-[var(--console-surface)] px-[5px] text-[10px] font-semibold text-[var(--console-muted)] sm:inline-flex"
            >
              Esc
            </kbd>
            {back().label}
          </Link>
        )}
      </Show>
      <button
        type="button"
        aria-pressed={props.bookmarked ? "true" : "false"}
        aria-label={props.bookmarked ? t("Remove bookmark") : t("Add bookmark")}
        title={props.bookmarked ? t("Remove bookmark") : t("Add bookmark")}
        onClick={() => props.onToggleBookmark()}
        class={ICON_BUTTON_CLASS}
      >
        <Bookmark
          aria-hidden="true"
          class={props.bookmarked ? "size-4 text-[var(--brand)]" : "size-4"}
          fill={props.bookmarked ? "currentColor" : "none"}
        />
      </button>
      <Menu.Root modal={false}>
        <Menu.Trigger
          ref={(el) => {
            menuTriggerEl = el;
          }}
          aria-label={t("Session options")}
          class={ICON_BUTTON_CLASS}
        >
          <MoreHorizontal aria-hidden="true" class="size-4" />
        </Menu.Trigger>
        <Menu.Portal>
          <Menu.Positioner side="bottom" align="end" sideOffset={6} class="z-50">
            <Menu.Popup
              finalFocus={() => menuTriggerEl}
              class="motion-menu w-52 rounded-lg border border-[var(--console-border)] bg-[var(--console-bg)] p-1.5 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
            >
              <div class="px-2 pt-1.5 pb-1 text-[11px] text-[var(--console-muted)]">
                {t("Session options")}
              </div>
              <SessionActionMenuItems
                bookmarked={props.bookmarked}
                onCopyAsMarkdown={() => props.onCopyAsMarkdown()}
                onRename={() => props.onRename()}
                onToggleBookmark={() => props.onToggleBookmark()}
              />
              <Show when={resumeCommand()}>
                {(cmd) => (
                  <Menu.Item
                    onClick={() => void writeToClipboard(cmd())}
                    class={`${MENU_EXTRA_ITEM_CLASS} sm:hidden`}
                  >
                    <Copy aria-hidden="true" class="size-3.5 text-[var(--console-muted)]" />
                    <span>{t("Copy resume")}</span>
                  </Menu.Item>
                )}
              </Show>
              <Show when={props.onOpenReceipt}>
                {(openReceipt) => (
                  <Menu.Item
                    onClick={() => openReceipt()()}
                    class={`${MENU_EXTRA_ITEM_CLASS} min-[1025px]:hidden`}
                  >
                    <Receipt aria-hidden="true" class="size-3.5 text-[var(--console-muted)]" />
                    <span>{t("Session Receipt")}</span>
                  </Menu.Item>
                )}
              </Show>
            </Menu.Popup>
          </Menu.Positioner>
        </Menu.Portal>
      </Menu.Root>
      <Show when={props.resume.sessionId} keyed>
        <CopyResumeButton
          sessionId={props.resume.sessionId}
          resumeCommandPrefix={props.resume.resumeCommandPrefix}
          directory={props.resume.directory}
          descriptionId={props.resumeDescriptionId}
          class="hidden sm:inline-flex"
        />
      </Show>
    </>
  );
}
