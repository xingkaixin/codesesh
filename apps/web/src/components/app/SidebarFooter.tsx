import {
  For,
  Loading,
  Match,
  Show,
  Switch,
  createMemo,
  createSignal,
  lazy,
  useContext,
} from "solid-js";
import type { JSX } from "@solidjs/web";
import { useNodeClock, useNodes } from "../../hooks/useNodes";
import { useScanStatus } from "../../hooks/useScanStatus";
import { ResolvedThemeContext } from "../../hooks/useTheme";
import type { Theme } from "../../hooks/useUiPreferences";
import {
  getLanguageSnapshot,
  setLanguagePreference,
  type LanguagePreference,
} from "../../i18n/language";
import { t } from "../../i18n/translate";
import { formatInt } from "../../lib/format";
import { hasScanStatusIssue } from "../../lib/scan-format";
import { playSound } from "../../lib/sound";
import { cn } from "../../lib/utils";
import { summarizeHubNodes, type HubNodesHealth } from "../nodes/node-status";
import { OdometerNumber } from "../ui/animated-number";
import { ChevronsUpDown, Globe } from "../ui/icons";
import { Kbd } from "../ui/kbd";
import { Menu } from "../ui/popup-menu";

declare const __APP_VERSION__: string;

const NodePanel = lazy(() =>
  import("../nodes/NodePanel").then((module) => ({ default: module.NodePanel })),
);

export const LANGUAGE_OPTIONS: { value: LanguagePreference; label: string }[] = [
  { value: "system", label: "Follow system" },
  { value: "zh-CN", label: "简体中文" },
  { value: "en", label: "English" },
  { value: "ja", label: "日本語" },
];

export const THEME_OPTIONS: { value: Theme; label: string }[] = [
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
  { value: "system", label: "System" },
];

export const ON_OFF_OPTIONS: { value: "on" | "off"; label: string }[] = [
  { value: "on", label: "On" },
  { value: "off", label: "Off" },
];

function playThemeFeedback(nextTheme: Theme): void {
  const prefersDark =
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-color-scheme: dark)").matches;
  const resolvedDark = nextTheme === "dark" || (nextTheme === "system" && prefersDark);
  playSound(resolvedDark ? "theme.dark" : "theme.light");
}

const MENU_ITEM_CLASS =
  "focus-ring-inset flex w-full items-center gap-2 rounded-md px-2 py-2 text-left text-xs text-[var(--console-text)] hover:bg-[var(--brand-soft)] focus-visible:bg-[var(--brand-soft)]";

export function PricingTriggerButton(props: {
  pricingAttentionCount?: number | null;
  pricingError?: boolean;
  onOpenPricing: () => void;
  class?: string;
}): JSX.Element {
  const attentionCount = () =>
    props.pricingAttentionCount === undefined ? 0 : props.pricingAttentionCount;
  const pricingError = () => props.pricingError ?? false;

  return (
    <button
      type="button"
      onClick={() => props.onOpenPricing()}
      aria-haspopup="dialog"
      title={
        pricingError()
          ? t("Pricing status unavailable")
          : attentionCount() === null
            ? t("Counting unmatched models")
            : undefined
      }
      class={cn(
        "motion-hover focus-ring inline-flex h-8 shrink-0 items-center justify-center gap-1.5 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 text-xs font-medium text-[var(--console-text)] shadow-[var(--shadow-raised)] hover:bg-[var(--console-bg)]",
        props.class,
      )}
    >
      <span>{t("Pricing")}</span>
      <Switch>
        <Match when={pricingError()}>
          <span
            role="img"
            aria-label={t("Pricing status unavailable")}
            class="console-mono inline-flex h-4 min-w-4 items-center justify-center rounded-full border border-[var(--console-error-border)] bg-[var(--console-error-bg)] px-1 text-[10px] font-bold text-[var(--console-error)]"
          >
            !
          </span>
        </Match>
        <Match when={attentionCount() === null}>
          <span
            role="img"
            aria-label={t("Counting unmatched models")}
            class="size-2 animate-pulse rounded-full border-[1.5px] border-[var(--console-muted)] motion-reduce:animate-none"
          />
        </Match>
        <Match when={(attentionCount() ?? 0) > 0}>
          <span class="console-mono inline-flex h-4 min-w-4 items-center justify-center gap-1 rounded-full bg-[var(--brand-soft)] px-1.5 text-[10px] font-semibold text-[var(--brand-ink)]">
            <span aria-hidden="true" class="size-1.5 rounded-full bg-[var(--brand)]" />
            {formatInt(attentionCount()!)}
          </span>
        </Match>
      </Switch>
    </button>
  );
}

function SessionRangeCount(props: {
  template: string;
  count: number;
  disabled?: boolean;
}): JSX.Element {
  const parts = createMemo(() => t(props.template, ["\0"]).split("\0"));
  return (
    <>
      {parts()[0] ?? ""}
      <OdometerNumber value={props.count} disabled={props.disabled ?? false} />
      {parts()[1] ?? ""}
    </>
  );
}

export function NodeSummary(props: { onManage: () => void; sessionCount?: number }): JSX.Element {
  const nodes = useNodes();
  const now = useNodeClock();
  const summary = createMemo(() => summarizeHubNodes(nodes.data?.nodes, now(), nodes.isError));
  const title = createMemo(() =>
    summary().health === "error"
      ? t("Node status unavailable")
      : t("Source nodes {0}/{1} online", [summary().onlineCount, summary().activeCount]),
  );

  return (
    <>
      <div class="flex items-center gap-2">
        <StatusDot status={summary().health} />
        <span class="min-w-0 flex-1 truncate text-[13px] font-semibold tabular-nums">
          {title()}
        </span>
        <button
          type="button"
          onClick={() => props.onManage()}
          aria-haspopup="dialog"
          class="motion-hover shrink-0 rounded-full bg-[var(--ember-glass)] px-2.5 py-0.5 text-xs font-medium hover:bg-[var(--ember-glass-hover)] focus-visible:ring-2 focus-visible:ring-[var(--ember-fg)] focus-visible:outline-none"
        >
          {t("Manage")}
        </button>
      </div>
      <Switch>
        <Match when={summary().attentionCount > 0}>
          <p class="min-w-0 truncate text-[11px] leading-snug text-[var(--ember-muted)] tabular-nums">
            {t("{0} need attention", [summary().attentionCount])}
          </p>
        </Match>
        <Match when={props.sessionCount !== undefined}>
          <p class="min-w-0 truncate text-[11px] leading-snug text-[var(--ember-muted)] tabular-nums">
            <SessionRangeCount template="{0} sessions in range" count={props.sessionCount!} />
          </p>
        </Match>
      </Switch>
    </>
  );
}

export const STATUS_DOT_CLASS: Record<HubNodesHealth, string> = {
  healthy:
    "bg-[var(--ember-live)] shadow-[0_0_0_3px_color-mix(in_srgb,var(--ember-live)_22%,transparent)]",
  degraded:
    "bg-[var(--ember-warning)] shadow-[0_0_0_3px_color-mix(in_srgb,var(--ember-warning)_25%,transparent)]",
  offline:
    "bg-[var(--ember-error)] shadow-[0_0_0_3px_color-mix(in_srgb,var(--ember-error)_25%,transparent)]",
  error:
    "bg-[var(--ember-error)] shadow-[0_0_0_3px_color-mix(in_srgb,var(--ember-error)_25%,transparent)]",
  loading: "bg-[var(--ember-offline)]",
};

function StatusDot(props: { status: HubNodesHealth }): JSX.Element {
  return (
    <span
      aria-hidden="true"
      data-status={props.status}
      class={cn("size-2 shrink-0 rounded-full", STATUS_DOT_CLASS[props.status])}
    />
  );
}

export function LocalSummary(props: { sessionCount: number }): JSX.Element {
  const scanStatus = useScanStatus();
  const status = createMemo<HubNodesHealth>(() =>
    hasScanStatusIssue(scanStatus()) ? "degraded" : "healthy",
  );

  return (
    <>
      <div class="flex items-center gap-2">
        <StatusDot status={status()} />
        <span class="min-w-0 flex-1 truncate text-[13px] font-semibold">{t("Local source")}</span>
      </div>
      <p class="text-[11px] leading-snug text-[var(--ember-muted)] tabular-nums">
        <Show
          when={scanStatus()?.active}
          fallback={
            <SessionRangeCount template="{0} sessions in range" count={props.sessionCount} />
          }
        >
          {t("Scanning · {0} sessions so far", [formatInt(props.sessionCount)])}
        </Show>
      </p>
    </>
  );
}

export function PreferencesMenu(props: {
  theme: Theme;
  onChangeTheme: (theme: Theme) => void;
  soundEnabled?: boolean;
  onChangeSoundEnabled?: (enabled: boolean) => void;
  singleKeyShortcutsEnabled?: boolean;
  onShowShortcuts: () => void;
}): JSX.Element {
  const languageSnapshot = createMemo(() => getLanguageSnapshot());
  const resolvedTheme = useContext(ResolvedThemeContext);
  let triggerEl: HTMLButtonElement | undefined;
  const languageLabel = createMemo(
    () => LANGUAGE_OPTIONS.find((option) => option.value === languageSnapshot().locale)?.label,
  );
  const soundEnabled = () => props.soundEnabled ?? true;
  const singleKeyShortcutsEnabled = () => props.singleKeyShortcutsEnabled ?? true;

  return (
    <Menu.Root modal={false}>
      <Menu.Trigger
        ref={(el) => {
          triggerEl = el;
        }}
        class="motion-hover focus-ring flex h-8 min-w-0 flex-1 items-center gap-1.5 rounded-lg border border-[var(--console-border)] bg-[var(--console-surface)] px-2 text-left text-[var(--console-text)] shadow-[var(--shadow-raised)] hover:bg-[var(--console-bg)] data-[popup-open]:ring-2 data-[popup-open]:ring-[var(--brand-line)]"
      >
        <Globe aria-hidden="true" class="size-3.5 shrink-0" />
        <span class="min-w-0 flex-1 truncate text-xs">
          {languageLabel()} · {t(resolvedTheme() === "dark" ? "Dark" : "Light")}
        </span>
        <span class="sr-only">, {t("Preferences")}</span>
        <ChevronsUpDown aria-hidden="true" class="size-3.5 shrink-0 text-[var(--console-muted)]" />
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Positioner side="top" align="start" sideOffset={8} class="z-[60]">
          <Menu.Popup
            finalFocus={() => triggerEl}
            class="motion-menu w-60 rounded-lg border border-[var(--console-border)] bg-[var(--console-bg)] p-1.5 shadow-[var(--shadow-overlay)] focus-visible:outline-none"
          >
            <Menu.RadioGroup
              value={languageSnapshot().preference}
              onValueChange={(value: LanguagePreference) => setLanguagePreference(value)}
            >
              <Menu.GroupLabel class="px-2 pt-1.5 pb-1 text-[11px] text-[var(--console-muted)]">
                {t("Language")}
              </Menu.GroupLabel>
              <For each={LANGUAGE_OPTIONS}>
                {(option) => (
                  <Menu.RadioItem value={option.value} closeOnClick class={MENU_ITEM_CLASS}>
                    <RadioMark checked={languageSnapshot().preference === option.value} />
                    {option.value === "system" ? t(option.label) : option.label}
                  </Menu.RadioItem>
                )}
              </For>
            </Menu.RadioGroup>
            <div role="separator" class="mx-0.5 my-1 h-px bg-[var(--console-border)]" />
            <Menu.RadioGroup
              value={props.theme}
              onValueChange={(value: Theme) => {
                props.onChangeTheme(value);
                playThemeFeedback(value);
              }}
            >
              <Menu.GroupLabel class="px-2 pt-1.5 pb-1 text-[11px] text-[var(--console-muted)]">
                {t("Theme")}
              </Menu.GroupLabel>
              <div class="mx-1 mt-0.5 mb-1 flex gap-0.5 rounded-[10px] bg-[var(--console-sidebar-bg)] p-[3px]">
                <For each={THEME_OPTIONS}>
                  {(option) => (
                    <Menu.RadioItem
                      value={option.value}
                      class={cn(
                        "focus-ring-inset flex h-[26px] flex-1 items-center justify-center rounded-[7px] text-xs font-medium hover:text-[var(--console-text)] focus-visible:text-[var(--console-text)]",
                        props.theme === option.value
                          ? "bg-[var(--console-surface)] text-[var(--console-text)] shadow-[var(--shadow-raised)]"
                          : "text-[var(--console-muted)]",
                      )}
                    >
                      {t(option.label)}
                    </Menu.RadioItem>
                  )}
                </For>
              </div>
            </Menu.RadioGroup>
            <Show when={props.onChangeSoundEnabled}>
              {(onChangeSound) => (
                <>
                  <div role="separator" class="mx-0.5 my-1 h-px bg-[var(--console-border)]" />
                  <Menu.RadioGroup
                    aria-label={t("Sound")}
                    value={soundEnabled() ? "on" : "off"}
                    onValueChange={(value: "on" | "off") => {
                      const next = value === "on";
                      onChangeSound()(next);
                      if (next) playSound("toggle.on", { force: true });
                    }}
                  >
                    <Menu.GroupLabel class="px-2 pt-1.5 pb-1 text-[11px] text-[var(--console-muted)]">
                      {t("Sound")}
                    </Menu.GroupLabel>
                    <div class="mx-1 mt-0.5 mb-1 flex gap-0.5 rounded-[10px] bg-[var(--console-sidebar-bg)] p-[3px]">
                      <For each={ON_OFF_OPTIONS}>
                        {(option) => (
                          <Menu.RadioItem
                            value={option.value}
                            class={cn(
                              "focus-ring-inset flex h-[26px] flex-1 items-center justify-center rounded-[7px] text-xs font-medium hover:text-[var(--console-text)] focus-visible:text-[var(--console-text)]",
                              option.value === (soundEnabled() ? "on" : "off")
                                ? "bg-[var(--console-surface)] text-[var(--console-text)] shadow-[var(--shadow-raised)]"
                                : "text-[var(--console-muted)]",
                            )}
                          >
                            {t(option.label)}
                          </Menu.RadioItem>
                        )}
                      </For>
                    </div>
                  </Menu.RadioGroup>
                </>
              )}
            </Show>
            <div role="separator" class="mx-0.5 my-1 h-px bg-[var(--console-border)]" />
            <Menu.Item onClick={() => props.onShowShortcuts()} class={MENU_ITEM_CLASS}>
              <Show when={singleKeyShortcutsEnabled()}>
                <Kbd>?</Kbd>
              </Show>
              {t("Shortcuts")}
            </Menu.Item>
            <div class="flex items-center justify-between gap-2 px-2 pt-2 pb-1 text-[11px] text-[var(--console-muted)]">
              <span>CodeSesh</span>
              <span class="console-mono rounded-[6px] bg-[var(--console-surface-muted)] px-1.5 py-0.5 text-[10px]">
                v{__APP_VERSION__}
              </span>
            </div>
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
  );
}

function RadioMark(props: { checked: boolean }): JSX.Element {
  return (
    <span
      aria-hidden="true"
      class={cn(
        "inline-flex size-3.5 shrink-0 items-center justify-center rounded-full border",
        props.checked
          ? "border-[var(--brand)] bg-[var(--brand)]"
          : "border-[var(--console-border-strong)] bg-[var(--console-surface)]",
      )}
    >
      <Show when={props.checked}>
        <span class="size-1.5 rounded-full bg-[var(--brand-fg)]" />
      </Show>
    </span>
  );
}

export function SidebarFooter(props: {
  hubEnabled: boolean;
  sessionCount: number;
  pricingAttentionCount?: number | null;
  pricingError?: boolean;
  onOpenPricing?: () => void;
  onManageNodes?: () => void;
  theme: Theme;
  onChangeTheme: (theme: Theme) => void;
  soundEnabled?: boolean;
  onChangeSoundEnabled?: (enabled: boolean) => void;
  singleKeyShortcutsEnabled?: boolean;
  onShowShortcuts: () => void;
}): JSX.Element {
  const [nodesOpen, setNodesOpen] = createSignal(false);
  const handleManageNodes = () => {
    if (props.onManageNodes) props.onManageNodes();
    else setNodesOpen(true);
  };

  return (
    <div class="mt-2 mr-2 flex shrink-0 flex-col gap-1.5">
      <div class="console-superellipse relative overflow-hidden rounded-2xl bg-[linear-gradient(90deg,var(--ember-from),var(--ember-to))] text-[var(--ember-fg)] shadow-[var(--shadow-overlay)]">
        <div class="flex flex-col gap-1.5 px-3 py-2.5">
          <Show
            when={props.hubEnabled}
            fallback={<LocalSummary sessionCount={props.sessionCount} />}
          >
            <NodeSummary onManage={handleManageNodes} sessionCount={props.sessionCount} />
          </Show>
        </div>
      </div>
      <div class="flex items-center gap-1.5">
        <PreferencesMenu
          theme={props.theme}
          onChangeTheme={(theme) => props.onChangeTheme(theme)}
          soundEnabled={props.soundEnabled}
          onChangeSoundEnabled={props.onChangeSoundEnabled}
          singleKeyShortcutsEnabled={props.singleKeyShortcutsEnabled}
          onShowShortcuts={() => props.onShowShortcuts()}
        />
        <Show when={props.onOpenPricing}>
          {(openPricing) => (
            <PricingTriggerButton
              pricingAttentionCount={props.pricingAttentionCount}
              pricingError={props.pricingError}
              onOpenPricing={() => openPricing()()}
            />
          )}
        </Show>
      </div>
      <Show when={!props.onManageNodes && nodesOpen()}>
        <Loading fallback={null}>
          <NodePanel onClose={() => setNodesOpen(false)} />
        </Loading>
      </Show>
    </div>
  );
}
