import { Menu } from "../ui/popup-menu";
import { lazy, Suspense, useRef, useState } from "react";
import { useLocale } from "../../hooks/useLocale";
import { t } from "../../i18n/translate";
import type { TimeWindow, TimeWindowPreset } from "../../lib/time-window";
import { playSound } from "../../lib/sound";
import { cn } from "../../lib/utils";
import { CalendarRange, Check, ChevronDown } from "../ui/icons";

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

export function TimeRangeControl({
  window,
  preset,
  customFrom,
  customTo,
  onSelectPreset,
  onSelectCustom,
}: {
  window: TimeWindow;
  preset: TimeWindowPreset;
  customFrom?: string;
  customTo?: string;
  onSelectPreset: (preset: TimeWindowPreset) => void;
  onSelectCustom: (from: string, to: string) => void;
}) {
  useLocale();
  const [customOpen, setCustomOpen] = useState(false);
  const mobileTriggerRef = useRef<HTMLButtonElement>(null);
  const bounded = window.days !== 0 && window.from != null && window.to != null;
  const activeOption = PRESETS.find((option) => option.value === preset) ?? PRESETS[0]!;

  return (
    <>
      <span
        aria-hidden={!bounded || undefined}
        className={cn(
          "console-mono hidden min-w-[13ch] text-right text-[11px] text-[var(--console-muted)] sm:inline",
          !bounded && "pointer-events-none invisible select-none",
        )}
      >
        {bounded ? `${monthDay(window.from!)} → ${monthDay(window.to!)}` : "00-00 → 00-00"}
      </span>

      {/* Compact single-pill selector on narrow mobile screens so page titles never clip. */}
      <div className="sm:hidden">
        <Menu.Root modal={false}>
          <Menu.Trigger
            ref={mobileTriggerRef}
            aria-label={t("Session time range")}
            className="inline-flex h-8 items-center gap-1.5 rounded-full border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 text-xs font-medium whitespace-nowrap text-[var(--console-text)] motion-press focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none"
          >
            <CalendarRange
              aria-hidden="true"
              className="size-3.5 shrink-0 text-[var(--console-muted)]"
            />
            <span className="min-w-[6ch] text-center">{t(activeOption.label)}</span>
            <ChevronDown
              aria-hidden="true"
              className="size-3.5 shrink-0 text-[var(--console-muted)]"
            />
          </Menu.Trigger>
          <Menu.Portal>
            <Menu.Positioner side="bottom" align="end" sideOffset={6} className="z-50">
              <Menu.Popup
                finalFocus={mobileTriggerRef}
                className="motion-menu w-44 rounded-xl border border-[var(--console-border)] bg-[var(--console-surface)] p-1.5 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
              >
                {bounded ? (
                  <div className="console-mono px-2.5 pt-1 pb-1.5 text-[10.5px] text-[var(--console-muted)]">
                    {monthDay(window.from!)} → {monthDay(window.to!)}
                  </div>
                ) : null}
                {PRESETS.map((option, index) => {
                  const selected = option.value === preset;
                  return (
                    <Menu.Item
                      key={option.value}
                      onClick={() => {
                        if (option.value === "custom") {
                          setCustomOpen(true);
                        } else if (!selected) {
                          playSound("segment.tick", { index });
                          onSelectPreset(option.value);
                        }
                      }}
                      className={cn(
                        "flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-xs outline-none data-[highlighted]:bg-[var(--brand-soft)]",
                        selected
                          ? "bg-[var(--brand-soft)] font-semibold text-[var(--brand-ink)]"
                          : "text-[var(--console-text)]",
                      )}
                    >
                      <span>{t(option.label)}</span>
                      {selected ? <Check aria-hidden="true" className="size-3.5" /> : null}
                    </Menu.Item>
                  );
                })}
              </Menu.Popup>
            </Menu.Positioner>
          </Menu.Portal>
        </Menu.Root>
      </div>

      <div
        role="group"
        aria-label={t("Session time range")}
        className="hidden gap-0.5 rounded-[10px] bg-[var(--console-sidebar-bg)] p-[3px] sm:inline-flex"
      >
        {PRESETS.map((option, index) => {
          const selected = option.value === preset;
          return (
            <button
              key={option.value}
              type="button"
              aria-pressed={selected}
              aria-haspopup={option.value === "custom" ? "dialog" : undefined}
              onClick={() => {
                if (option.value === "custom") {
                  setCustomOpen(true);
                } else if (!selected) {
                  playSound("segment.tick", { index });
                  onSelectPreset(option.value);
                }
              }}
              className={cn(
                "motion-hover h-[26px] rounded-[7px] px-2.5 text-xs font-medium whitespace-nowrap focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none sm:px-3",
                selected
                  ? "bg-[var(--console-surface)] text-[var(--console-text)] shadow-[var(--shadow-raised)]"
                  : "text-[var(--console-muted)] hover:text-[var(--console-text)]",
              )}
            >
              {t(option.label)}
            </button>
          );
        })}
      </div>
      {customOpen ? (
        <Suspense fallback={null}>
          <CustomTimeWindowDialog
            open={customOpen}
            onOpenChange={setCustomOpen}
            window={window}
            customFrom={customFrom}
            customTo={customTo}
            onSelectCustom={onSelectCustom}
          />
        </Suspense>
      ) : null}
    </>
  );
}
