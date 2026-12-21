import { useQuery } from "@tanstack/react-query";
import { fetchCustomTags } from "../lib/api";
import { queryKeys } from "../lib/query-keys";

export function useCustomTags(enabled = true, sourceNodeId?: string) {
  return useQuery({
    queryKey: queryKeys.customTagsScoped(sourceNodeId),
    queryFn: async ({ signal }) => (await fetchCustomTags({ signal, sourceNodeId }))?.tags ?? [],
    enabled,
    staleTime: 30_000,
  });
}
