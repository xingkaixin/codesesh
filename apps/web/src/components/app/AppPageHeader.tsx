import type { ReactNode } from "react";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { Link, useNavigate } from "react-router-dom";
import type { BreadcrumbItem, RouteHeaderModel } from "../../lib/build-route-header-model";
import { cn } from "../../lib/utils";
import { MoreHorizontal, PanelLeftOpen } from "../ui/icons";
import { OverflowTooltip, OverflowTooltipGroup } from "../ui/overflow-tooltip";
import { Menu } from "../ui/popup-menu";

const BAR_BUTTON_CLASS =
  "inline-flex size-7 shrink-0 items-center justify-center rounded-md text-[var(--console-muted)] motion-hover hover:bg-[var(--console-sidebar-accent)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none";

function CollapsedBreadcrumbsMenu({
  items,
  className,
}: {
  items: BreadcrumbItem[];
  className?: string;
}) {
  const navigate = useNavigate();
  if (items.length === 0) return null;

  return (
    <span className={cn("shrink-0 items-center gap-1.5", className)}>
      <Menu.Root modal={false}>
        <Menu.Trigger
          aria-label={t("Hidden breadcrumbs")}
          className="inline-flex h-5 items-center justify-center rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-muted)] px-1 text-[var(--console-muted)] motion-hover hover:border-[var(--brand-line)] hover:bg-[var(--brand-soft)] hover:text-[var(--brand-ink)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
        >
          <MoreHorizontal className="size-3" aria-hidden="true" />
        </Menu.Trigger>
        <Menu.Portal>
          <Menu.Positioner side="bottom" align="start" sideOffset={6} className="z-50">
            <Menu.Popup className="motion-menu max-w-[260px] min-w-[160px] rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-1 shadow-[var(--shadow-overlay)] focus-visible:outline-none">
              {items.map((item, idx) =>
                item.to ? (
                  <Menu.Item
                    key={`${item.label}-${idx}`}
                    onClick={() => navigate(item.to!)}
                    className={cn(
                      "flex w-full items-center rounded-md px-2 py-1.5 text-left text-xs text-[var(--console-text)] outline-none hover:bg-[var(--brand-soft)] focus-visible:bg-[var(--brand-soft)]",
                      item.mono && "console-mono",
                    )}
                  >
                    <span className="truncate">{item.label}</span>
                  </Menu.Item>
                ) : (
                  <div
                    key={`${item.label}-${idx}`}
                    className={cn(
                      "truncate px-2 py-1.5 text-xs text-[var(--console-muted)]",
                      item.mono && "console-mono",
                    )}
                  >
                    {item.label}
                  </div>
                ),
              )}
            </Menu.Popup>
          </Menu.Positioner>
        </Menu.Portal>
      </Menu.Root>
      <span aria-hidden="true" className="text-[var(--console-border-strong)]">
        /
      </span>
    </span>
  );
}

/** Top bar of the main panel: sticky single-row bar on mobile, 43px desktop header on >= 1025px. */
export function AppPageHeader({
  route,
  sidebarCollapsed,
  onExpandSidebar,
  mobileLeft,
  actions,
  mobileUtility,
}: {
  route: RouteHeaderModel;
  sidebarCollapsed: boolean;
  onExpandSidebar: () => void;
  mobileLeft?: ReactNode;
  actions?: ReactNode;
  mobileUtility?: ReactNode;
}) {
  useLocale();
  const crumbs = route.breadcrumbs;

  return (
    <header className="sticky top-0 z-30 flex min-h-[46px] shrink-0 items-center justify-between gap-2 border-b border-[var(--console-border)] bg-[var(--console-bg)] pt-[calc(6px+env(safe-area-inset-top,0px))] pr-[max(0.75rem,env(safe-area-inset-right,0px))] pb-1.5 pl-[max(0.875rem,env(safe-area-inset-left,0px))] min-[1025px]:static min-[1025px]:min-h-[43px] min-[1025px]:flex-wrap min-[1025px]:gap-x-4 min-[1025px]:gap-y-1.5 min-[1025px]:py-1.5 min-[1025px]:pr-4 min-[1025px]:pl-6">
      <div className="flex min-w-0 flex-1 items-center gap-2">
        {sidebarCollapsed ? (
          <button
            type="button"
            aria-expanded="false"
            aria-label={t("Expand sidebar")}
            title={t("Expand sidebar")}
            onClick={onExpandSidebar}
            className={cn(BAR_BUTTON_CLASS, "hidden min-[1025px]:inline-flex")}
          >
            <PanelLeftOpen className="size-4" />
          </button>
        ) : null}

        {mobileLeft ? (
          <div className="flex min-w-0 flex-1 items-center min-[1025px]:hidden">{mobileLeft}</div>
        ) : null}

        <div
          className={cn(
            "flex min-w-0 flex-1 items-center gap-2",
            mobileLeft && "hidden min-[1025px]:flex",
          )}
        >
          {crumbs.length > 0 ? (
            <OverflowTooltipGroup>
              <nav
                aria-label={t("Breadcrumb")}
                className="@container/breadcrumb flex w-full min-w-0 items-center gap-1.5 text-sm text-[var(--console-muted)]"
              >
                {crumbs.map((item, index) => {
                  const first = index === 0;
                  const last = index === crumbs.length - 1;
                  const secondLast = index === crumbs.length - 2;
                  return (
                    <span
                      key={`${item.label}-${index}`}
                      className={cn(
                        "min-w-0 items-center gap-1.5",
                        last
                          ? "flex flex-1"
                          : first
                            ? "flex shrink-0"
                            : secondLast
                              ? "hidden shrink-0 @[480px]/breadcrumb:flex"
                              : "hidden shrink-0 @[720px]/breadcrumb:flex",
                      )}
                    >
                      {item.to && !last ? (
                        <OverflowTooltip
                          text={item.label}
                          className={
                            first
                              ? "max-w-28 @[720px]/breadcrumb:max-w-36"
                              : "max-w-36 @[720px]/breadcrumb:max-w-44"
                          }
                        >
                          <Link
                            to={item.to}
                            className={cn(
                              "block max-w-full truncate rounded-sm motion-hover hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                              item.mono && "console-mono",
                            )}
                          >
                            {item.label}
                          </Link>
                        </OverflowTooltip>
                      ) : (
                        <OverflowTooltip text={item.label} className="min-w-0 flex-1">
                          <span
                            aria-current="page"
                            className={cn(
                              "block min-w-0 truncate font-medium text-[var(--console-text)] min-[1025px]:font-normal",
                              item.mono && "console-mono",
                            )}
                          >
                            {item.label}
                          </span>
                        </OverflowTooltip>
                      )}
                      {!last ? (
                        <span aria-hidden="true" className="text-[var(--console-border-strong)]">
                          /
                        </span>
                      ) : null}
                      {first && crumbs.length > 2 ? (
                        <>
                          <CollapsedBreadcrumbsMenu
                            items={crumbs.slice(1, -1)}
                            className="flex @[480px]/breadcrumb:hidden"
                          />
                          {crumbs.length > 3 ? (
                            <CollapsedBreadcrumbsMenu
                              items={crumbs.slice(1, -2)}
                              className="hidden @[480px]/breadcrumb:flex @[720px]/breadcrumb:hidden"
                            />
                          ) : null}
                        </>
                      ) : null}
                    </span>
                  );
                })}
              </nav>
            </OverflowTooltipGroup>
          ) : (
            <h1 className="flex min-w-0 items-center gap-2 text-[15px] font-semibold text-[var(--console-text)] min-[1025px]:text-sm min-[1025px]:font-normal">
              <span className="truncate">{route.title}</span>
              {route.count != null ? (
                <span className="console-mono inline-flex h-5 shrink-0 items-center rounded-[6px] bg-[var(--console-surface-muted)] px-[7px] text-[10px] font-medium text-[var(--console-muted)]">
                  {route.count}
                </span>
              ) : null}
            </h1>
          )}
        </div>
      </div>

      {actions || mobileUtility ? (
        <div className="flex shrink-0 items-center gap-1.5 sm:gap-2">
          {actions}
          {mobileUtility}
        </div>
      ) : null}
    </header>
  );
}

/** The large title block that opens a page body. */
export function AppPageHero({
  hero,
  children,
}: {
  hero: NonNullable<RouteHeaderModel["hero"]>;
  children?: ReactNode;
}) {
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <span className="console-eyebrow">{hero.eyebrow}</span>
      <h1 className="console-display min-w-0 text-2xl leading-tight font-light break-words text-[var(--console-text)] sm:text-[28px]">
        {hero.title}
      </h1>
      {hero.subtitle ? (
        <p className="console-mono flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-[var(--console-muted)]">
          {hero.subtitle}
        </p>
      ) : null}
      {hero.tags ? <div className="mt-1">{hero.tags}</div> : null}
      {children}
    </div>
  );
}
