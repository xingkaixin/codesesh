import { useCallback, useState } from "react";
import type { SessionTagsTarget } from "../components/SessionTagsDialog";
import type { BookmarkView, SessionHead } from "@codesesh/contract";
import { getSessionAgentKey } from "../lib/session-indexes";
import { useSessionTagMutations } from "./useSessionTagMutations";

export function useSessionTagsDialog(refreshViews: () => Promise<void>) {
  const [target, setTarget] = useState<SessionTagsTarget | null>(null);
  const { saveTags } = useSessionTagMutations(refreshViews);

  const openSession = useCallback((session: SessionHead) => {
    setTarget({
      ...(session.reference.sourceNodeId ? { sourceNodeId: session.reference.sourceNodeId } : {}),
      agentKey: getSessionAgentKey(session),
      sessionId: session.reference.sessionId,
      title: session.display_title ?? session.title,
      customTags: session.custom_tags ?? [],
    });
  }, []);

  const openBookmark = useCallback((bookmark: BookmarkView) => {
    setTarget({
      ...(bookmark.reference.sourceNodeId ? { sourceNodeId: bookmark.reference.sourceNodeId } : {}),
      agentKey: bookmark.reference.agentName,
      sessionId: bookmark.reference.sessionId,
      title:
        bookmark.availability === "available"
          ? (bookmark.session.display_title ?? bookmark.session.title)
          : (bookmark.display_title ?? bookmark.reference.sessionId),
      customTags:
        bookmark.availability === "available"
          ? (bookmark.session.custom_tags ?? [])
          : (bookmark.custom_tags ?? []),
    });
  }, []);

  const save = useCallback(
    async (tags: string[]) => {
      if (target) await saveTags(target, tags);
    },
    [saveTags, target],
  );

  const close = useCallback(() => setTarget(null), []);

  return { target, openSession, openBookmark, save, close };
}
