import type { ReactNode } from "react";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import { Link } from "react-router-dom";
import type { RouteHeaderModel } from "../../lib/build-route-header-model";
import { cn } from "../../lib/utils";
import { PanelLeftOpen } from "../ui/icons";

const BAR_BUTTON_CLASS =
  "inline-flex size-7 shrink-0 items-center justify-center rounded-md text-[var(--console-muted)] motion-hover hover:bg-[var(--console-sidebar-accent)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none";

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
            <nav
              aria-label={t("Breadcrumb")}
              className="flex min-w-0 items-center gap-1.5 text-sm text-[var(--console-muted)]"
            >
              {crumbs.map((item, index) => {
                const last = index === crumbs.length - 1;
                return (
                  <span
                    key={`${item.label}-${index}`}
                    className={cn(
                      "min-w-0 items-center gap-1.5",
                      last
                        ? "flex flex-1"
                        : index === crumbs.length - 2
                          ? "hidden sm:flex shrink-0"
                          : "hidden min-[1025px]:flex shrink-0",
                    )}
                  >
                    {item.to && !last ? (
                      <Link
                        to={item.to}
                        className={cn(
                          "max-w-48 truncate rounded-sm motion-hover hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                          item.mono && "console-mono",
                        )}
                      >
                        {item.label}
                      </Link>
                    ) : (
                      <span
                        aria-current="page"
                        className={cn(
                          "truncate font-medium text-[var(--console-text)] min-[1025px]:font-normal",
                          item.mono && "console-mono",
                        )}
                      >
                        {item.label}
                      </span>
                    )}
                    {!last ? (
                      <span aria-hidden="true" className="text-[var(--console-border-strong)]">
                        /
                      </span>
                    ) : null}
                  </span>
                );
              })}
            </nav>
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
