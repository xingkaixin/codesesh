import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { deleteSessionTag, setSessionTags } from "../lib/api";
import { invalidateSessionDerivedQueries } from "../lib/session-query-consistency";

export interface SessionTagsIdentity {
  sourceNodeId?: string;
  agentKey: string;
  sessionId: string;
}

interface SaveTagsVariables extends SessionTagsIdentity {
  tags: string[];
}

interface RemoveTagVariables extends SessionTagsIdentity {
  tag: string;
}

export function useSessionTagMutations(refreshSessionSnapshot: () => Promise<void>) {
  const queryClient = useQueryClient();

  const refreshTagConsumers = useCallback(async () => {
    await Promise.allSettled([
      refreshSessionSnapshot(),
      invalidateSessionDerivedQueries(queryClient),
    ]);
  }, [queryClient, refreshSessionSnapshot]);

  const { mutateAsync: mutateSaveTags } = useMutation({
    mutationFn: ({ agentKey, sessionId, tags, sourceNodeId }: SaveTagsVariables) =>
      sourceNodeId
        ? setSessionTags(agentKey, sessionId, tags, sourceNodeId)
        : setSessionTags(agentKey, sessionId, tags),
    onSuccess: refreshTagConsumers,
  });

  const { mutateAsync: mutateRemoveTag } = useMutation({
    mutationFn: ({ agentKey, sessionId, tag, sourceNodeId }: RemoveTagVariables) =>
      sourceNodeId
        ? deleteSessionTag(agentKey, sessionId, tag, sourceNodeId)
        : deleteSessionTag(agentKey, sessionId, tag),
    onSuccess: refreshTagConsumers,
  });

  const saveTags = useCallback(
    async (target: SessionTagsIdentity, tags: string[]) => {
      await mutateSaveTags({ ...target, tags });
    },
    [mutateSaveTags],
  );

  const removeTag = useCallback(
    async (target: SessionTagsIdentity, tag: string) => {
      await mutateRemoveTag({ ...target, tag });
    },
    [mutateRemoveTag],
  );

  return { saveTags, removeTag };
}
