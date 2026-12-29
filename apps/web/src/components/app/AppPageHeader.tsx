import { For, Show, children, type ChildrenReturn } from "solid-js";
import type { JSX } from "@solidjs/web";
import { useNavigate } from "@solidjs/router";
import { t } from "../../i18n/translate";
import { Link } from "../../lib/router-link";
import type { BreadcrumbItem, RouteHeaderModel } from "../../lib/build-route-header-model";
import { cn } from "../../lib/utils";
import { MoreHorizontal, PanelLeftOpen } from "../ui/icons";
import { OverflowTooltip, OverflowTooltipGroup } from "../ui/overflow-tooltip";
import { Menu } from "../ui/popup-menu";

const BAR_BUTTON_CLASS =
  "inline-flex size-7 shrink-0 items-center justify-center rounded-md text-[var(--console-muted)] motion-hover hover:bg-[var(--console-sidebar-accent)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none";

function hasRenderable(resolved: ChildrenReturn): boolean {
  return resolved.toArray().some((item) => item != null && typeof item !== "boolean");
}

function CollapsedBreadcrumbsMenu(props: { items: BreadcrumbItem[]; class?: string }): JSX.Element {
  const navigate = useNavigate();

  return (
    <Show when={props.items.length > 0}>
      <span class={cn("shrink-0 items-center gap-1.5", props.class)}>
        <Menu.Root modal={false}>
          <Menu.Trigger
            aria-label={t("Hidden breadcrumbs")}
            class="inline-flex h-5 items-center justify-center rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-muted)] px-1 text-[var(--console-muted)] motion-hover hover:border-[var(--brand-line)] hover:bg-[var(--brand-soft)] hover:text-[var(--brand-ink)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <MoreHorizontal class="size-3" aria-hidden="true" />
          </Menu.Trigger>
          <Menu.Portal>
            <Menu.Positioner side="bottom" align="start" sideOffset={6} class="z-50">
              <Menu.Popup class="motion-menu max-w-[260px] min-w-[160px] rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-1 shadow-[var(--shadow-overlay)] focus-visible:outline-none">
                <For each={props.items}>
                  {(item) => (
                    <Show
                      when={item.to}
                      fallback={
                        <div
                          class={cn(
                            "truncate px-2 py-1.5 text-xs text-[var(--console-muted)]",
                            item.mono && "console-mono",
                          )}
                        >
                          {item.label}
                        </div>
                      }
                    >
                      {(to) => (
                        <Menu.Item
                          onClick={() => navigate(to())}
                          class={cn(
                            "flex w-full items-center rounded-md px-2 py-1.5 text-left text-xs text-[var(--console-text)] outline-none hover:bg-[var(--brand-soft)] focus-visible:bg-[var(--brand-soft)]",
                            item.mono && "console-mono",
                          )}
                        >
                          <span class="truncate">{item.label}</span>
                        </Menu.Item>
                      )}
                    </Show>
                  )}
                </For>
              </Menu.Popup>
            </Menu.Positioner>
          </Menu.Portal>
        </Menu.Root>
        <span aria-hidden="true" class="text-[var(--console-border-strong)]">
          /
        </span>
      </span>
    </Show>
  );
}

/** Top bar of the main panel: sticky single-row bar on mobile, 43px desktop header on >= 1025px. */
export function AppPageHeader(props: {
  route: RouteHeaderModel;
  sidebarCollapsed: boolean;
  onExpandSidebar: () => void;
  mobileLeft?: JSX.Element;
  actions?: JSX.Element;
  mobileUtility?: JSX.Element;
}): JSX.Element {
  const crumbs = () => props.route.breadcrumbs;
  const mobileLeft = children(() => props.mobileLeft);
  const hasMobileLeft = () => hasRenderable(mobileLeft);
  const actions = children(() => props.actions);
  const mobileUtility = children(() => props.mobileUtility);
  const hasRightControls = () => hasRenderable(actions) || hasRenderable(mobileUtility);

  return (
    <header class="sticky top-0 z-30 flex min-h-[46px] shrink-0 items-center justify-between gap-2 border-b border-[var(--console-border)] bg-[var(--console-bg)] pt-[calc(6px+env(safe-area-inset-top,0px))] pr-[max(0.75rem,env(safe-area-inset-right,0px))] pb-1.5 pl-[max(0.875rem,env(safe-area-inset-left,0px))] min-[1025px]:static min-[1025px]:min-h-[43px] min-[1025px]:flex-wrap min-[1025px]:gap-x-4 min-[1025px]:gap-y-1.5 min-[1025px]:py-1.5 min-[1025px]:pr-4 min-[1025px]:pl-6">
      <div class="flex min-w-0 flex-1 items-center gap-2">
        <Show when={props.sidebarCollapsed}>
          <button
            type="button"
            aria-expanded="false"
            aria-label={t("Expand sidebar")}
            title={t("Expand sidebar")}
            onClick={() => props.onExpandSidebar()}
            class={cn(BAR_BUTTON_CLASS, "hidden min-[1025px]:inline-flex")}
          >
            <PanelLeftOpen class="size-4" />
          </button>
        </Show>

        <Show when={hasMobileLeft()}>
          <div class="flex min-w-0 flex-1 items-center min-[1025px]:hidden">{mobileLeft()}</div>
        </Show>

        <div
          class={cn(
            "flex min-w-0 flex-1 items-center gap-2",
            hasMobileLeft() && "hidden min-[1025px]:flex",
          )}
        >
          <Show
            when={crumbs().length > 0}
            fallback={
              <h1 class="flex min-w-0 items-center gap-2 text-[15px] font-semibold text-[var(--console-text)] min-[1025px]:text-sm min-[1025px]:font-normal">
                <span class="truncate">{props.route.title}</span>
                <Show when={props.route.count != null}>
                  <span class="console-mono inline-flex h-5 shrink-0 items-center rounded-[6px] bg-[var(--console-surface-muted)] px-[7px] text-[10px] font-medium text-[var(--console-muted)]">
                    {props.route.count}
                  </span>
                </Show>
              </h1>
            }
          >
            <OverflowTooltipGroup>
              <nav
                aria-label={t("Breadcrumb")}
                class="@container/breadcrumb flex w-full min-w-0 items-center gap-1.5 text-sm text-[var(--console-muted)]"
              >
                <For each={crumbs()}>
                  {(item, index) => {
                    const first = () => index() === 0;
                    const last = () => index() === crumbs().length - 1;
                    const secondLast = () => index() === crumbs().length - 2;
                    return (
                      <span
                        class={cn(
                          "min-w-0 items-center gap-1.5",
                          last()
                            ? "flex flex-1"
                            : first()
                              ? "flex shrink-0"
                              : secondLast()
                                ? "hidden shrink-0 @[480px]/breadcrumb:flex"
                                : "hidden shrink-0 @[720px]/breadcrumb:flex",
                        )}
                      >
                        <Show
                          when={item.to && !last() ? item.to : false}
                          fallback={
                            <OverflowTooltip text={item.label} class="min-w-0 flex-1">
                              <span
                                aria-current="page"
                                class={cn(
                                  "block min-w-0 truncate font-medium text-[var(--console-text)] min-[1025px]:font-normal",
                                  item.mono && "console-mono",
                                )}
                              >
                                {item.label}
                              </span>
                            </OverflowTooltip>
                          }
                        >
                          {(to) => (
                            <OverflowTooltip
                              text={item.label}
                              class={
                                first()
                                  ? "max-w-28 @[720px]/breadcrumb:max-w-36"
                                  : "max-w-36 @[720px]/breadcrumb:max-w-44"
                              }
                            >
                              <Link
                                to={to()}
                                class={cn(
                                  "block max-w-full truncate rounded-sm motion-hover hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none",
                                  item.mono && "console-mono",
                                )}
                              >
                                {item.label}
                              </Link>
                            </OverflowTooltip>
                          )}
                        </Show>
                        <Show when={!last()}>
                          <span aria-hidden="true" class="text-[var(--console-border-strong)]">
                            /
                          </span>
                        </Show>
                        <Show when={first() && crumbs().length > 2}>
                          <CollapsedBreadcrumbsMenu
                            items={crumbs().slice(1, -1)}
                            class="flex @[480px]/breadcrumb:hidden"
                          />
                          <Show when={crumbs().length > 3}>
                            <CollapsedBreadcrumbsMenu
                              items={crumbs().slice(1, -2)}
                              class="hidden @[480px]/breadcrumb:flex @[720px]/breadcrumb:hidden"
                            />
                          </Show>
                        </Show>
                      </span>
                    );
                  }}
                </For>
              </nav>
            </OverflowTooltipGroup>
          </Show>
        </div>
      </div>

      <Show when={hasRightControls()}>
        <div class="flex shrink-0 items-center gap-1.5 sm:gap-2">
          {actions()}
          {mobileUtility()}
        </div>
      </Show>
    </header>
  );
}

/** The large title block that opens a page body. */
export function AppPageHero(props: {
  hero: NonNullable<RouteHeaderModel["hero"]>;
  children?: JSX.Element;
}): JSX.Element {
  return (
    <div class="flex min-w-0 flex-col gap-2">
      <span class="console-eyebrow">{props.hero.eyebrow}</span>
      <h1 class="console-display min-w-0 text-2xl leading-tight font-light break-words text-[var(--console-text)] sm:text-[28px]">
        {props.hero.title}
      </h1>
      <Show when={props.hero.subtitle}>
        {(subtitle) => (
          <p class="console-mono flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-[var(--console-muted)]">
            {subtitle()}
          </p>
        )}
      </Show>
      <Show when={props.hero.tags}>{(tags) => <div class="mt-1">{tags()}</div>}</Show>
      {props.children}
    </div>
  );
}
