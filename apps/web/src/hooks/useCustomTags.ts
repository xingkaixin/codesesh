import { useQuery } from "@tanstack/react-query";
import { fetchCustomTags } from "../lib/api";
import { queryKeys } from "../lib/query-keys";

export function useCustomTags(enabled = true) {
  return useQuery({
    queryKey: queryKeys.customTags,
    queryFn: async ({ signal }) => (await fetchCustomTags({ signal }))?.tags ?? [],
    enabled,
    staleTime: 30_000,
  });
}
