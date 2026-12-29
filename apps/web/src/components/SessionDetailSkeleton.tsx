import { For } from "solid-js";
import type { JSX } from "@solidjs/web";

/**
 * Mirrors SessionDetail's hero, stats, timeline, and right-aligned 300px aside
 * at >=1280px so loading -> ready swaps in place without shifting content.
 */
const SKELETON_MESSAGES = [
  { id: "1", roleWidth: "w-14", timeWidth: "w-20", bodyWidths: ["w-full", "w-10/12", "w-7/12"] },
  { id: "2", roleWidth: "w-16", timeWidth: "w-24", bodyWidths: ["w-9/12", "w-7/12"] },
  {
    id: "3",
    roleWidth: "w-14",
    timeWidth: "w-16",
    bodyWidths: ["w-full", "w-11/12", "w-8/12", "w-5/12"],
  },
  { id: "4", roleWidth: "w-16", timeWidth: "w-20", bodyWidths: ["w-10/12", "w-8/12"] },
  { id: "5", roleWidth: "w-14", timeWidth: "w-24", bodyWidths: ["w-full", "w-10/12", "w-9/12"] },
];

const SKELETON_FILTER_ROWS = ["w-8/12", "w-7/12", "w-9/12", "w-6/12", "w-10/12", "w-7/12"];

function SkeletonBlock(props: { class: string }): JSX.Element {
  return <div class={`skeleton-shimmer rounded-sm ${props.class}`} />;
}

export function SessionDetailSkeleton(): JSX.Element {
  return (
    <div aria-hidden="true" class="mx-auto w-full max-w-[1440px] space-y-4 px-2 md:px-4">
      <div class="flex min-h-11 flex-col gap-2 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-3.5 py-2 shadow-[var(--shadow-raised)] md:flex-row md:flex-wrap md:items-center md:justify-between md:gap-x-4 md:gap-y-2 md:py-1.5">
        <div class="grid grid-cols-2 gap-x-3 gap-y-2 md:flex md:flex-wrap md:items-center md:gap-x-4">
          <SkeletonBlock class="h-3.5 w-28" />
          <SkeletonBlock class="h-3.5 w-20" />
          <SkeletonBlock class="h-3.5 w-28" />
          <SkeletonBlock class="h-3.5 w-20" />
        </div>
        <div class="flex items-center justify-end gap-1.5 border-t border-[var(--console-border)] pt-2 md:ml-auto md:border-t-0 md:pt-0">
          <SkeletonBlock class="h-7 w-32" />
          <SkeletonBlock class="h-7 w-28" />
        </div>
      </div>

      <div class="grid gap-6 min-[1280px]:grid-cols-[minmax(0,1fr)_300px] min-[1280px]:items-start">
        <div class="flex min-w-0 flex-col gap-4 min-[1280px]:col-start-1 min-[1280px]:row-start-1">
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <SkeletonBlock class="h-7 w-20 rounded-full" />
              <SkeletonBlock class="h-7 w-24 rounded-full" />
            </div>
            <div class="flex items-center gap-2">
              <SkeletonBlock class="h-7 w-28" />
              <SkeletonBlock class="h-7 w-24" />
            </div>
          </div>

          <div class="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-3 py-3 shadow-[var(--shadow-raised)]">
            <SkeletonBlock class="h-5 w-full" />
          </div>

          <div class="flex min-w-0 flex-col gap-8">
            <For each={SKELETON_MESSAGES}>
              {(item) => (
                <article class="w-full border-l-2 border-[var(--console-thread)] pl-4 pr-3 md:pr-5">
                  <div class="flex gap-4">
                    <div class="shrink-0 pt-1">
                      <div class="flex size-8 items-center justify-center rounded-sm border border-[var(--console-border)] bg-[var(--console-surface-muted)]">
                        <SkeletonBlock class="size-3.5" />
                      </div>
                    </div>
                    <div class="min-w-0 flex-1 space-y-3">
                      <div class="flex items-center gap-3">
                        <SkeletonBlock class={`${item.roleWidth} h-3`} />
                        <SkeletonBlock class={`${item.timeWidth} h-2.5`} />
                      </div>
                      <div class="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] p-4 shadow-[var(--shadow-raised)]">
                        <div class="space-y-2">
                          <For each={item.bodyWidths}>
                            {(w) => <SkeletonBlock class={`${w} h-3`} />}
                          </For>
                        </div>
                      </div>
                    </div>
                  </div>
                </article>
              )}
            </For>
          </div>
        </div>

        <div class="hidden space-y-4 min-[1280px]:col-start-2 min-[1280px]:block">
          <div class="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface-muted)] p-3">
            <SkeletonBlock class="h-2.5 w-20" />
            <div class="mt-4 space-y-2.5">
              <For each={SKELETON_FILTER_ROWS}>
                {(width) => (
                  <div class="flex items-center gap-2.5">
                    <SkeletonBlock class="size-3.5 shrink-0" />
                    <SkeletonBlock class={`h-3 ${width}`} />
                  </div>
                )}
              </For>
            </div>
          </div>
          <div class="rounded-lg border border-[var(--console-border)] bg-[var(--console-surface-muted)] p-3">
            <SkeletonBlock class="h-2.5 w-24" />
            <div class="mt-3 space-y-2">
              <SkeletonBlock class="h-7 w-full" />
              <SkeletonBlock class="h-7 w-11/12" />
              <SkeletonBlock class="h-7 w-10/12" />
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
