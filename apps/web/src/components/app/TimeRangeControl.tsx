import { For, Loading, Show, createMemo, createSignal, lazy } from "solid-js";
import type { JSX } from "@solidjs/web";
import { t } from "../../i18n/translate";
import type { TimeWindow, TimeWindowPreset } from "../../lib/time-window";
import { playSound } from "../../lib/sound";
import { cn } from "../../lib/utils";
import { CalendarRange, Check, ChevronDown } from "../ui/icons";
import { Menu } from "../ui/popup-menu";

const CustomTimeWindowDialog = lazy(() =>
  import("../CustomTimeWindowDialog").then((module) => ({
    default: module.CustomTimeWindowDialog,
  })),
);

const PRESETS: readonly { value: TimeWindowPreset; label: string }[] = [
  { value: "7d", label: "7d" },
  { value: "14d", label: "14d" },
  { value: "30d", label: "30d" },
  { value: "90d", label: "90d" },
  { value: "all", label: "All" },
  { value: "custom", label: "Custom" },
];

function monthDay(timestamp: number): string {
  const date = new Date(timestamp);
  return `${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
}

export function TimeRangeControl(props: {
  window: TimeWindow;
  preset: TimeWindowPreset;
  customFrom?: string;
  customTo?: string;
  onSelectPreset: (preset: TimeWindowPreset) => void;
  onSelectCustom: (from: string, to: string) => void;
}): JSX.Element {
  const [customOpen, setCustomOpen] = createSignal(false);
  let mobileTriggerEl: HTMLButtonElement | undefined;
  const bounded = createMemo(
    () => props.window.days !== 0 && props.window.from != null && props.window.to != null,
  );
  const activeOption = createMemo(
    () => PRESETS.find((option) => option.value === props.preset) ?? PRESETS[0]!,
  );

  return (
    <>
      <span
        aria-hidden={!bounded() ? "true" : undefined}
        class={cn(
          "console-mono hidden min-w-[13ch] text-right text-[11px] text-[var(--console-muted)] sm:inline",
          !bounded() && "pointer-events-none invisible select-none",
        )}
      >
        {bounded()
          ? `${monthDay(props.window.from!)} → ${monthDay(props.window.to!)}`
          : "00-00 → 00-00"}
      </span>

      {/* Compact single-pill selector on narrow mobile screens so page titles never clip. */}
      <div class="sm:hidden">
        <Menu.Root modal={false}>
          <Menu.Trigger
            ref={(el) => {
              mobileTriggerEl = el;
            }}
            aria-label={t("Session time range")}
            class="inline-flex h-8 items-center gap-1.5 rounded-full border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 text-xs font-medium whitespace-nowrap text-[var(--console-text)] motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <CalendarRange
              aria-hidden="true"
              class="size-3.5 shrink-0 text-[var(--console-muted)]"
            />
            <span class="min-w-[6ch] text-center">{t(activeOption().label)}</span>
            <ChevronDown aria-hidden="true" class="size-3.5 shrink-0 text-[var(--console-muted)]" />
          </Menu.Trigger>
          <Menu.Portal>
            <Menu.Positioner side="bottom" align="end" sideOffset={6} class="z-50">
              <Menu.Popup
                finalFocus={() => mobileTriggerEl}
                class="motion-menu w-44 rounded-xl border border-[var(--console-border)] bg-[var(--console-surface)] p-1.5 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
              >
                <Show when={bounded()}>
                  <div class="console-mono px-2.5 pt-1 pb-1.5 text-[10.5px] text-[var(--console-muted)]">
                    {monthDay(props.window.from!)} → {monthDay(props.window.to!)}
                  </div>
                </Show>
                <For each={PRESETS}>
                  {(option, index) => {
                    const selected = () => option.value === props.preset;
                    return (
                      <Menu.Item
                        onClick={() => {
                          if (option.value === "custom") {
                            setCustomOpen(true);
                          } else if (!selected()) {
                            playSound("segment.tick", { index: index() });
                            props.onSelectPreset(option.value);
                          }
                        }}
                        class={cn(
                          "flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-xs outline-none data-[highlighted]:bg-[var(--brand-soft)]",
                          selected()
                            ? "bg-[var(--brand-soft)] font-semibold text-[var(--brand-ink)]"
                            : "text-[var(--console-text)]",
                        )}
                      >
                        <span>{t(option.label)}</span>
                        <Show when={selected()}>
                          <Check aria-hidden="true" class="size-3.5" />
                        </Show>
                      </Menu.Item>
                    );
                  }}
                </For>
              </Menu.Popup>
            </Menu.Positioner>
          </Menu.Portal>
        </Menu.Root>
      </div>

      <div
        role="group"
        aria-label={t("Session time range")}
        class="hidden gap-0.5 rounded-[10px] bg-[var(--console-sidebar-bg)] p-[3px] sm:inline-flex"
      >
        <For each={PRESETS}>
          {(option, index) => {
            const selected = () => option.value === props.preset;
            return (
              <button
                type="button"
                aria-pressed={selected() ? "true" : "false"}
                aria-haspopup={option.value === "custom" ? "dialog" : undefined}
                onClick={() => {
                  if (option.value === "custom") {
                    setCustomOpen(true);
                  } else if (!selected()) {
                    playSound("segment.tick", { index: index() });
                    props.onSelectPreset(option.value);
                  }
                }}
                class={cn(
                  "motion-hover h-[26px] rounded-[7px] px-2.5 text-xs font-medium whitespace-nowrap focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none sm:px-3",
                  selected()
                    ? "bg-[var(--console-surface)] text-[var(--console-text)] shadow-[var(--shadow-raised)]"
                    : "text-[var(--console-muted)] hover:text-[var(--console-text)]",
                )}
              >
                {t(option.label)}
              </button>
            );
          }}
        </For>
      </div>
      <Show when={customOpen()}>
        <Loading fallback={null}>
          <CustomTimeWindowDialog
            open={customOpen()}
            onOpenChange={setCustomOpen}
            window={props.window}
            customFrom={props.customFrom}
            customTo={props.customTo}
            onSelectCustom={(from, to) => props.onSelectCustom(from, to)}
          />
        </Loading>
      </Show>
    </>
  );
}
