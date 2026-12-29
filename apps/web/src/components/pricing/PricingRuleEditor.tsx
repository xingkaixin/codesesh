import {
  For,
  Match,
  Show,
  Switch,
  createEffect,
  createSignal,
  createUniqueId,
  untrack,
} from "solid-js";
import type { JSX } from "@solidjs/web";
import type {
  OfficialModelListResponse,
  PricingOverrideKind,
  PricingRatePerMillion,
  UpsertPricingOverrideRequest,
} from "@codesesh/contract";
import { t } from "../../i18n/translate";
import { fetchOfficialPricingModels } from "../../lib/api";
import { queryKeys } from "../../lib/query-keys";
import { useQuery } from "../../lib/solid-query";
import { playSound } from "../../lib/sound";
import { Check, Search } from "../ui/icons";
import { ScrollArea } from "../ui/scroll-area";
import { SegmentedControl } from "../ui/segmented-control";
import { BusyButtonLabel } from "../ui/stable-button-label";
import { formatRatePerMillion } from "./pricing-format";

const OFFICIAL_MODEL_LIMIT = 20;
const SEARCH_DEBOUNCE_MS = 150;
const MAX_RATE_PER_MILLION = 1_000_000;

export interface PricingRuleEditorProps {
  model: string;
  initialKind?: PricingOverrideKind;
  initialTargetModel?: string | null;
  initialRates?: PricingRatePerMillion | null;
  saving: boolean;
  onSave: (request: UpsertPricingOverrideRequest) => Promise<void>;
  onCancel: () => void;
}

function parseRateField(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const parsed = Number(trimmed);
  if (!Number.isFinite(parsed) || parsed < 0 || parsed > MAX_RATE_PER_MILLION) {
    return null;
  }
  return parsed;
}

export function PricingRuleEditor(props: PricingRuleEditorProps): JSX.Element {
  const fieldBaseId = createUniqueId();
  const initialKind = untrack(() => props.initialKind ?? "remap");
  const initialTargetModel = untrack(() => props.initialTargetModel ?? null);
  const initialRates = untrack(() => props.initialRates ?? null);

  const [mode, setMode] = createSignal<PricingOverrideKind>(initialKind);
  const [searchQuery, setSearchQuery] = createSignal(initialTargetModel ?? "");
  const [debouncedQuery, setDebouncedQuery] = createSignal((initialTargetModel ?? "").trim());
  const [selectedTarget, setSelectedTarget] = createSignal<string | null>(initialTargetModel);
  const [inputRate, setInputRate] = createSignal(initialRates ? String(initialRates.input) : "");
  const [outputRate, setOutputRate] = createSignal(initialRates ? String(initialRates.output) : "");
  const [cacheReadRate, setCacheReadRate] = createSignal(
    initialRates ? String(initialRates.cacheRead) : "0",
  );
  const [cacheWriteRate, setCacheWriteRate] = createSignal(
    initialRates ? String(initialRates.cacheWrite) : "0",
  );
  const [errorMessage, setErrorMessage] = createSignal<string | null>(null);

  createEffect(
    () => searchQuery().trim(),
    (trimmed) => {
      if (!trimmed) return;
      const timer = setTimeout(() => {
        setDebouncedQuery(trimmed);
      }, SEARCH_DEBOUNCE_MS);
      return () => clearTimeout(timer);
    },
  );

  const modelsQuery = useQuery<OfficialModelListResponse>(() => {
    const query = debouncedQuery();
    return {
      queryKey: queryKeys.pricingModels(query, OFFICIAL_MODEL_LIMIT),
      queryFn: () => fetchOfficialPricingModels(query || undefined, OFFICIAL_MODEL_LIMIT),
      enabled: mode() === "remap",
      staleTime: 60_000,
    };
  });

  const handleModeChange = (nextMode: PricingOverrideKind) => {
    setMode(nextMode);
    setErrorMessage(null);
  };

  const handleSearchUpdate = (next: string) => {
    setSearchQuery(next);
    if (!next.trim()) setDebouncedQuery("");
  };

  const fillZeroRates = () => {
    setInputRate("0");
    setOutputRate("0");
    setCacheReadRate("0");
    setCacheWriteRate("0");
    setErrorMessage(null);
  };

  const handleSubmit = async (event: SubmitEvent) => {
    event.preventDefault();
    setErrorMessage(null);

    if (mode() === "remap") {
      const target = selectedTarget();
      if (!target) {
        playSound("feedback.error");
        setErrorMessage(t("Select an official model first."));
        return;
      }
      try {
        await props.onSave({
          model: props.model,
          kind: "remap",
          targetModel: target,
        });
        playSound("action.success");
      } catch (error) {
        playSound("feedback.error");
        setErrorMessage(error instanceof Error ? error.message : t("Failed to save pricing rule."));
      }
      return;
    }

    const input = parseRateField(inputRate());
    const output = parseRateField(outputRate());
    const cacheRead = parseRateField(cacheReadRate());
    const cacheWrite = parseRateField(cacheWriteRate());
    if (input === null || output === null || cacheRead === null || cacheWrite === null) {
      playSound("feedback.error");
      setErrorMessage(t("Enter valid non-negative USD/1M rates."));
      return;
    }

    try {
      await props.onSave({
        model: props.model,
        kind: "manual",
        rates: { input, output, cacheRead, cacheWrite },
      });
      playSound("action.success");
    } catch (error) {
      playSound("feedback.error");
      setErrorMessage(error instanceof Error ? error.message : t("Failed to save pricing rule."));
    }
  };

  const candidates = () => modelsQuery.data?.models ?? [];

  return (
    <form
      onSubmit={(event) => {
        void handleSubmit(event);
      }}
      class="mt-3 space-y-3 border-t border-[var(--console-border)] pt-3"
    >
      <div class="flex items-center justify-between gap-2">
        <SegmentedControl
          size="sm"
          ariaLabel={t("Pricing rule mode")}
          value={mode()}
          onChange={handleModeChange}
          options={[
            { value: "remap", label: t("Match official model") },
            { value: "manual", label: t("Manual USD / 1M") },
          ]}
        />
      </div>

      <Show
        when={mode() === "remap"}
        fallback={
          <div class="space-y-2">
            <div class="grid grid-cols-2 gap-2">
              <div>
                <label
                  for={`${fieldBaseId}-input`}
                  class="mb-1 block text-[11px] font-medium text-[var(--console-text-secondary)]"
                >
                  {t("Input (USD / 1M)")}
                </label>
                <input
                  id={`${fieldBaseId}-input`}
                  type="number"
                  min="0"
                  step="any"
                  inputmode="decimal"
                  placeholder="0.00"
                  value={inputRate()}
                  onInput={(event) => setInputRate(event.currentTarget.value)}
                  onChange={(event) => setInputRate(event.currentTarget.value)}
                  class="console-mono w-full rounded-sm border border-[var(--console-border-strong)] bg-[var(--console-surface)] px-2.5 py-1.5 text-xs text-[var(--console-text)] focus-visible:border-[var(--brand)] focus-visible:ring-2 focus-visible:ring-[var(--brand-soft)] focus-visible:outline-none"
                />
              </div>
              <div>
                <label
                  for={`${fieldBaseId}-output`}
                  class="mb-1 block text-[11px] font-medium text-[var(--console-text-secondary)]"
                >
                  {t("Output (USD / 1M)")}
                </label>
                <input
                  id={`${fieldBaseId}-output`}
                  type="number"
                  min="0"
                  step="any"
                  inputmode="decimal"
                  placeholder="0.00"
                  value={outputRate()}
                  onInput={(event) => setOutputRate(event.currentTarget.value)}
                  onChange={(event) => setOutputRate(event.currentTarget.value)}
                  class="console-mono w-full rounded-sm border border-[var(--console-border-strong)] bg-[var(--console-surface)] px-2.5 py-1.5 text-xs text-[var(--console-text)] focus-visible:border-[var(--brand)] focus-visible:ring-2 focus-visible:ring-[var(--brand-soft)] focus-visible:outline-none"
                />
              </div>
              <div>
                <label
                  for={`${fieldBaseId}-cache-read`}
                  class="mb-1 block text-[11px] font-medium text-[var(--console-text-secondary)]"
                >
                  {t("Cache read (USD / 1M)")}
                </label>
                <input
                  id={`${fieldBaseId}-cache-read`}
                  type="number"
                  min="0"
                  step="any"
                  inputmode="decimal"
                  placeholder="0.00"
                  value={cacheReadRate()}
                  onInput={(event) => setCacheReadRate(event.currentTarget.value)}
                  onChange={(event) => setCacheReadRate(event.currentTarget.value)}
                  class="console-mono w-full rounded-sm border border-[var(--console-border-strong)] bg-[var(--console-surface)] px-2.5 py-1.5 text-xs text-[var(--console-text)] focus-visible:border-[var(--brand)] focus-visible:ring-2 focus-visible:ring-[var(--brand-soft)] focus-visible:outline-none"
                />
              </div>
              <div>
                <label
                  for={`${fieldBaseId}-cache-write`}
                  class="mb-1 block text-[11px] font-medium text-[var(--console-text-secondary)]"
                >
                  {t("Cache write (USD / 1M)")}
                </label>
                <input
                  id={`${fieldBaseId}-cache-write`}
                  type="number"
                  min="0"
                  step="any"
                  inputmode="decimal"
                  placeholder="0.00"
                  value={cacheWriteRate()}
                  onInput={(event) => setCacheWriteRate(event.currentTarget.value)}
                  onChange={(event) => setCacheWriteRate(event.currentTarget.value)}
                  class="console-mono w-full rounded-sm border border-[var(--console-border-strong)] bg-[var(--console-surface)] px-2.5 py-1.5 text-xs text-[var(--console-text)] focus-visible:border-[var(--brand)] focus-visible:ring-2 focus-visible:ring-[var(--brand-soft)] focus-visible:outline-none"
                />
              </div>
            </div>
            <div class="flex flex-wrap items-center justify-between gap-2">
              <p class="text-[11px] text-[var(--console-muted)]">
                {t("Reasoning tokens follow the output rate.")}
              </p>
              <button
                type="button"
                onClick={fillZeroRates}
                disabled={props.saving}
                class="rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-2 py-1 text-[11px] font-medium text-[var(--console-text-secondary)] hover:bg-[var(--console-surface-sunken)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:opacity-50"
              >
                {t("$0 (Free / Local)")}
              </button>
            </div>
          </div>
        }
      >
        <div class="space-y-2">
          <div class="relative">
            <Search
              class="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-[var(--console-muted)]"
              aria-hidden="true"
            />
            <input
              type="search"
              value={searchQuery()}
              onInput={(event) => handleSearchUpdate(event.currentTarget.value)}
              onChange={(event) => handleSearchUpdate(event.currentTarget.value)}
              placeholder={t("Search official models")}
              aria-label={t("Search official models")}
              class="console-mono w-full rounded-sm border border-[var(--console-border-strong)] bg-[var(--console-surface)] py-1.5 pr-2.5 pl-8 text-xs text-[var(--console-text)] placeholder:text-[var(--console-muted)] focus-visible:border-[var(--brand)] focus-visible:ring-2 focus-visible:ring-[var(--brand-soft)] focus-visible:outline-none"
            />
          </div>

          <ScrollArea
            capThumb
            class="-mx-3.5 h-52 border-y border-[var(--console-border)] bg-[var(--console-surface)]"
            viewportClassName="divide-y divide-[var(--console-border)] overflow-y-auto"
          >
            <Switch
              fallback={
                <For each={candidates()} keyed={(option) => option.model}>
                  {(option) => {
                    const selected = () => selectedTarget() === option().model;
                    return (
                      <button
                        type="button"
                        aria-pressed={selected() ? "true" : "false"}
                        onClick={() => {
                          setSelectedTarget(option().model);
                          setErrorMessage(null);
                        }}
                        class={`w-full px-3.5 py-2 text-left transition-colors focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--brand)] focus-visible:outline-none ${
                          selected()
                            ? "bg-[var(--brand-soft)] text-[var(--console-text)]"
                            : "hover:bg-[var(--console-surface-muted)]"
                        }`}
                      >
                        <div class="flex items-center justify-between gap-2">
                          <span class="console-mono min-w-0 truncate text-xs font-medium text-[var(--console-text)]">
                            {option().model}
                          </span>
                          <div class="flex shrink-0 items-center gap-1.5">
                            <Show when={option().hasLongContext}>
                              <span class="rounded-full border border-[var(--console-border)] bg-[var(--console-surface-muted)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--console-muted)]">
                                {t("Long context")}
                              </span>
                            </Show>
                            <Check
                              class={`size-3.5 text-[var(--brand-ink)] ${selected() ? "" : "invisible"}`}
                              aria-hidden="true"
                            />
                          </div>
                        </div>
                        <div class="console-mono mt-0.5 flex flex-wrap gap-x-2.5 text-[11px] text-[var(--console-muted)]">
                          <span>{`${t("In")} ${formatRatePerMillion(option().rates.input)}`}</span>
                          <span>{`${t("Out")} ${formatRatePerMillion(option().rates.output)}`}</span>
                          <span>{`${t("CR")} ${formatRatePerMillion(option().rates.cacheRead)}`}</span>
                          <span>{`${t("CW")} ${formatRatePerMillion(option().rates.cacheWrite)}`}</span>
                        </div>
                      </button>
                    );
                  }}
                </For>
              }
            >
              <Match when={modelsQuery.isLoading}>
                <p class="flex h-full items-center justify-center px-3.5 text-center text-xs text-[var(--console-muted)]">
                  {t("Loading official models...")}
                </p>
              </Match>
              <Match when={modelsQuery.isError}>
                <p class="flex h-full items-center justify-center px-3.5 text-center text-xs text-[var(--console-error)]">
                  {t("Could not load official models.")}
                </p>
              </Match>
              <Match when={candidates().length === 0}>
                <p class="flex h-full items-center justify-center px-3.5 text-center text-xs text-[var(--console-muted)]">
                  {t("No official models match this search.")}
                </p>
              </Match>
            </Switch>
          </ScrollArea>
        </div>
      </Show>

      <p
        role={errorMessage() ? "alert" : undefined}
        class={
          errorMessage()
            ? "min-h-5 text-xs leading-5 text-[var(--console-error)]"
            : "min-h-5 text-xs leading-5 text-transparent select-none"
        }
      >
        {errorMessage() ?? "\u00a0"}
      </p>

      <div class="flex items-center justify-end gap-2">
        <button
          type="button"
          onClick={() => props.onCancel()}
          disabled={props.saving}
          class="rounded-sm border border-[var(--console-border)] bg-[var(--console-surface)] px-2.5 py-1 text-xs font-medium text-[var(--console-text-secondary)] hover:bg-[var(--console-surface-sunken)] hover:text-[var(--console-text)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:outline-none disabled:opacity-50"
        >
          {t("Cancel")}
        </button>
        <button
          type="submit"
          disabled={props.saving || (mode() === "remap" && !selectedTarget())}
          class="rounded-sm bg-[var(--brand)] px-3 py-1 text-xs font-medium text-[var(--brand-fg)] hover:bg-[var(--brand-hover)] focus-visible:ring-2 focus-visible:ring-[var(--brand)] focus-visible:ring-offset-2 focus-visible:ring-offset-[var(--console-surface-muted)] focus-visible:outline-none disabled:cursor-not-allowed disabled:opacity-50"
        >
          <BusyButtonLabel busy={props.saving} busyLabel={t("Saving...")}>
            {t("Save override")}
          </BusyButtonLabel>
        </button>
      </div>
    </form>
  );
}
