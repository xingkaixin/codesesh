import { createEffect, createMemo, type Accessor } from "solid-js";
import type {
  AppConfig,
  ModelPriceOverrideView,
  PricingHistoryPhase,
  PricingOverridesResponse,
  ScanStatusEvent,
  UnmatchedModelStat,
  UpsertPricingOverrideRequest,
} from "@codesesh/contract";
import {
  acknowledgeOfficialPricing,
  deletePricingOverride,
  fetchPricingOverrides,
  fetchUnmatchedModels,
  refreshModelPricing,
  savePricingOverride,
} from "../lib/api";
import { queryKeys } from "../lib/query-keys";
import { type QueryClient, useMutation, useQuery, useQueryClient } from "../lib/solid-query";
import { useScanStatus } from "./useScanStatus";

/** Unmatched counts are only known once the window has been counted; until then there is no number. */
export type UnmatchedPricing =
  | { status: "pending" }
  | { status: "error" }
  | {
      status: "ready";
      models: readonly UnmatchedModelStat[];
      updatedAt: number;
      refreshing: boolean;
    };

export interface ModelPricingState {
  overrides: readonly ModelPriceOverrideView[] | undefined;
  overridesError: boolean;
  unmatched: UnmatchedPricing;
  retryOverrides: () => void;
  retryUnmatched: () => void;
  saveOverride: (request: UpsertPricingOverrideRequest) => Promise<PricingOverridesResponse>;
  acknowledgeOfficial: (model: string) => Promise<PricingOverridesResponse>;
  deleteOverride: (model: string) => Promise<PricingOverridesResponse>;
  refreshModels: () => void;
  refreshStatus: "idle" | "pending" | "changed" | "unchanged" | "error";
  historyPhase?: PricingHistoryPhase;
  isMutating: boolean;
  pendingModel: string | null;
}

async function invalidateRepricedQueries(queryClient: QueryClient): Promise<void> {
  await Promise.all([
    queryClient.invalidateQueries({ queryKey: queryKeys.pricingUnmatcheds }),
    queryClient.invalidateQueries({ queryKey: queryKeys.dashboards }),
    queryClient.invalidateQueries({ queryKey: queryKeys.sessionProjections }),
    queryClient.invalidateQueries({ queryKey: queryKeys.sessionDetails }),
    queryClient.invalidateQueries({ queryKey: queryKeys.projects }),
    queryClient.invalidateQueries({ queryKey: queryKeys.searches }),
    queryClient.invalidateQueries({ queryKey: queryKeys.bookmarks }),
    queryClient.invalidateQueries({ queryKey: queryKeys.agentCatalogs }),
  ]);
}

function invalidateCatalog(queryClient: QueryClient) {
  void queryClient.invalidateQueries({ queryKey: queryKeys.pricingModelLists });
  void queryClient.invalidateQueries({ queryKey: queryKeys.pricingOverrides });
}

export function useModelPricing(
  window: Accessor<AppConfig["window"] | null>,
  enabled: Accessor<boolean>,
): ModelPricingState {
  const queryClient = useQueryClient();
  const scanStatus = useScanStatus();
  const active = createMemo(() => enabled() && window() !== null);

  const overridesQuery = useQuery<PricingOverridesResponse>(() => ({
    queryKey: queryKeys.pricingOverrides,
    queryFn: fetchPricingOverrides,
    enabled: enabled(),
    staleTime: 60_000,
  }));

  const unmatchedQuery = useQuery(() => {
    const currentWindow = window();
    const from = currentWindow?.from;
    const to = currentWindow?.to;
    const days = currentWindow?.days;
    return {
      queryKey: queryKeys.pricingUnmatched(from, to, days),
      queryFn: () => fetchUnmatchedModels(from, to, days),
      enabled: active(),
      staleTime: 60_000,
    };
  });

  const scanActive = createMemo(() => {
    const status = scanStatus();
    return Boolean(status?.active || status?.backfill.active);
  });

  let wasScanActive: boolean | undefined;
  createEffect(
    () => ({ active: active(), scanActive: scanActive() }),
    (next) => {
      const wasActive = wasScanActive ?? next.scanActive;
      wasScanActive = next.scanActive;
      if (next.active && wasActive && !next.scanActive) {
        void queryClient.invalidateQueries({ queryKey: queryKeys.pricingUnmatcheds });
      }
    },
  );

  const history = createMemo(() => scanStatus()?.pricingHistory);
  let previousHistory: ScanStatusEvent["pricingHistory"] | undefined;
  createEffect(
    () => ({ enabled: enabled(), history: history() }),
    (next, prev) => {
      if (prev === undefined) {
        previousHistory = next.history;
        return;
      }
      if (!next.enabled || !next.history) return;
      const previous = previousHistory;
      previousHistory = next.history;
      if (!previous) return;
      const published = next.history.generation !== previous.generation;
      if (published) invalidateCatalog(queryClient);
      if (next.history.phase === "current" && (published || previous.phase !== "current")) {
        void invalidateRepricedQueries(queryClient);
      }
    },
  );

  const refreshMutation = useMutation(() => ({
    mutationFn: refreshModelPricing,
    onSuccess: ({ changed }) => {
      if (changed) invalidateCatalog(queryClient);
    },
  }));

  const reloadOverrides = () =>
    queryClient.invalidateQueries({ queryKey: queryKeys.pricingOverrides });
  const applyRepricedOverrides = () =>
    Promise.all([reloadOverrides(), invalidateRepricedQueries(queryClient)]);

  const saveMutation = useMutation(() => ({
    mutationFn: savePricingOverride,
    onSuccess: applyRepricedOverrides,
  }));

  const acknowledgeMutation = useMutation(() => ({
    mutationFn: acknowledgeOfficialPricing,
    onSuccess: reloadOverrides,
  }));

  const deleteMutation = useMutation(() => ({
    mutationFn: deletePricingOverride,
    onSuccess: applyRepricedOverrides,
  }));

  const unmatched = createMemo<UnmatchedPricing>(() =>
    unmatchedQuery.data
      ? {
          status: "ready",
          models: unmatchedQuery.data.unmatchedModels,
          updatedAt: unmatchedQuery.dataUpdatedAt,
          refreshing: unmatchedQuery.isFetching,
        }
      : unmatchedQuery.isError
        ? { status: "error" }
        : { status: "pending" },
  );

  return {
    get overrides() {
      return overridesQuery.data?.overrides;
    },
    get overridesError() {
      return overridesQuery.isError && !overridesQuery.data;
    },
    get unmatched() {
      return unmatched();
    },
    retryOverrides: () => {
      void overridesQuery.refetch();
    },
    retryUnmatched: () => {
      void unmatchedQuery.refetch();
    },
    saveOverride: (request) => saveMutation.mutate(request),
    acknowledgeOfficial: (model) => acknowledgeMutation.mutate(model),
    deleteOverride: (model) => deleteMutation.mutate(model),
    refreshModels: () => {
      void refreshMutation.mutate().catch(() => undefined);
    },
    get refreshStatus() {
      return refreshMutation.isSuccess
        ? refreshMutation.data.changed
          ? "changed"
          : "unchanged"
        : refreshMutation.status;
    },
    get historyPhase() {
      return history()?.phase;
    },
    get isMutating() {
      return saveMutation.isPending || acknowledgeMutation.isPending || deleteMutation.isPending;
    },
    get pendingModel() {
      return saveMutation.isPending
        ? saveMutation.variables.model
        : acknowledgeMutation.isPending
          ? acknowledgeMutation.variables
          : deleteMutation.isPending
            ? deleteMutation.variables
            : null;
    },
  };
}
