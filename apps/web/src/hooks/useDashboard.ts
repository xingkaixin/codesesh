import { createMemo, type Accessor } from "solid-js";
import type { AppConfig, DashboardData } from "@codesesh/contract";
import { t } from "../i18n/translate";
import type { DashboardFilters } from "../lib/api";
import { dashboardQueryOptions } from "../lib/dashboard-query";
import { useQuery } from "../lib/solid-query";

export type { DashboardFilters };

export function useDashboard(
  window: Accessor<AppConfig["window"] | null>,
  filters: Accessor<DashboardFilters>,
): {
  readonly dashboard: DashboardData | null;
  readonly loading: boolean;
  readonly error: string | null;
  retry: () => Promise<void>;
} {
  const isEnabled = createMemo(() => window() !== null);

  const query = useQuery(() => ({
    ...dashboardQueryOptions(window() ?? {}, filters()),
    enabled: isEnabled(),
  }));

  const retry = async () => {
    await query.refetch();
  };

  return {
    get dashboard(): DashboardData | null {
      return isEnabled() ? (query.data ?? null) : null;
    },
    get loading(): boolean {
      return isEnabled() && query.isPending;
    },
    get error(): string | null {
      return isEnabled() && query.isError
        ? query.error instanceof Error
          ? query.error.message
          : t("Unable to load dashboard.")
        : null;
    },
    retry,
  };
}
