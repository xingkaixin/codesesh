import { deleteSessionAlias, upsertSessionAlias } from "../lib/api";
import { invalidateSessionDerivedQueries } from "../lib/session-query-consistency";
import { useMutation, useQueryClient } from "../lib/solid-query";

export interface SessionAliasIdentity {
  sourceNodeId?: string;
  agentKey: string;
  sessionId: string;
}

interface SaveAliasVariables extends SessionAliasIdentity {
  alias: string;
}

export function useSessionAliasMutations(refreshSessionSnapshot: () => Promise<void>) {
  const queryClient = useQueryClient();

  // The alias is already stored when this runs. A failed refresh is reported by the
  // session list itself, so it must not reject the mutation and read as a failed save.
  const refreshAliasConsumers = async () => {
    await Promise.allSettled([
      refreshSessionSnapshot(),
      invalidateSessionDerivedQueries(queryClient),
    ]);
  };

  const aliasMutation = useMutation(() => ({
    mutationFn: ({ agentKey, sessionId, alias, sourceNodeId }: SaveAliasVariables) =>
      sourceNodeId
        ? upsertSessionAlias(agentKey, sessionId, alias, sourceNodeId)
        : upsertSessionAlias(agentKey, sessionId, alias),
    onSuccess: refreshAliasConsumers,
  }));

  const aliasRemovalMutation = useMutation(() => ({
    mutationFn: ({ agentKey, sessionId, sourceNodeId }: SessionAliasIdentity) =>
      sourceNodeId
        ? deleteSessionAlias(agentKey, sessionId, sourceNodeId)
        : deleteSessionAlias(agentKey, sessionId),
    onSuccess: refreshAliasConsumers,
  }));

  const saveAlias = async (target: SessionAliasIdentity, alias: string) => {
    await aliasMutation.mutate({ ...target, alias });
  };

  const removeAlias = async (target: SessionAliasIdentity) => {
    await aliasRemovalMutation.mutate(target);
  };

  return { saveAlias, removeAlias };
}
