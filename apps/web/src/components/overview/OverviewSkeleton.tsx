/**
 * Loading placeholder. Mirrors the real grid's box model so that loading → ready
 * swaps content without moving anything.
 */
import { For, Show } from "solid-js";
import type { JSX } from "@solidjs/web";
import { Panel } from "../ui/panel";

const KPI_SLOTS = [0, 1, 2, 3, 4] as const;
const SUMMARY_SLOTS = [0, 1, 2] as const;

function Bar(props: { class: string }): JSX.Element {
  return <span class={`skeleton-shimmer block rounded-sm ${props.class}`} />;
}

function CardSkeleton(props: { bodyClass: string }): JSX.Element {
  return (
    <Panel>
      <div class="flex min-h-12 items-center border-b border-[var(--console-border)] px-[18px]">
        <Bar class="h-[14px] w-28" />
      </div>
      <div class="p-[18px]">
        <Bar class={props.bodyClass} />
      </div>
    </Panel>
  );
}

export function OverviewProjectKpisSkeleton(): JSX.Element {
  return (
    <div
      aria-hidden="true"
      class="grid grid-cols-2 gap-2.5 sm:grid-cols-[repeat(auto-fit,minmax(170px,1fr))] sm:gap-3"
    >
      <For each={KPI_SLOTS}>
        {(slot) => (
          <div
            class={`flex min-w-0 flex-col gap-1.5 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-2.5 shadow-[var(--shadow-raised)] sm:px-4 sm:py-3.5 ${
              slot === 4 ? "col-span-2 sm:col-span-1" : ""
            }`}
          >
            <Bar class="h-3 w-16" />
            <Bar class="h-7 w-24" />
            <Bar class="h-3 w-20" />
          </div>
        )}
      </For>
    </div>
  );
}

export function OverviewChartsSkeleton(): JSX.Element {
  return (
    <>
      <CardSkeleton bodyClass="h-[300px] w-full" />

      <div class="grid gap-4 lg:grid-cols-2">
        <CardSkeleton bodyClass="h-[300px] w-full" />
        <CardSkeleton bodyClass="h-[300px] w-full" />
      </div>

      <CardSkeleton bodyClass="h-[300px] w-full" />
    </>
  );
}

export function OverviewSkeleton(props: { embedded?: boolean }): JSX.Element {
  return (
    <div
      class={
        props.embedded ? "flex flex-col gap-5" : "mx-auto flex w-full max-w-6xl flex-col gap-5"
      }
      aria-hidden="true"
      data-testid="overview-skeleton"
    >
      <Show when={!props.embedded}>
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div class="space-y-1.5">
            <Bar class="h-6 w-36" />
            <Bar class="h-3.5 w-52" />
          </div>
          <div class="flex items-center gap-2">
            <Bar class="h-8 w-32" />
          </div>
        </div>
      </Show>

      <Panel class="overflow-hidden">
        <div class="grid md:grid-cols-3">
          <For each={SUMMARY_SLOTS}>
            {(slot) => (
              <div
                class={
                  slot > 0
                    ? "border-t border-[var(--console-border)] px-6 pt-5 pb-4 md:border-t-0 md:border-l"
                    : "px-6 pt-5 pb-4"
                }
              >
                <Bar class="h-3 w-16" />
                <Bar class="mt-2.5 h-9 w-32" />
                <Bar class="mt-2 h-3 w-24" />
                <Bar class="mt-3 h-[58px] w-full" />
              </div>
            )}
          </For>
        </div>
        <div class="border-t border-[var(--console-border)] px-6 py-4">
          <Bar class="h-3.5 w-28" />
          <Bar class="mt-3 h-3.5 w-full" />
          <Bar class="mt-3 h-10 w-full" />
        </div>
      </Panel>

      <OverviewChartsSkeleton />
    </div>
  );
}
