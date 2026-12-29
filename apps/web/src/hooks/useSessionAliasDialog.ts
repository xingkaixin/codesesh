import { createSignal } from "solid-js";
import type { BookmarkView, SessionHead } from "@codesesh/contract";
import type { SessionAliasTarget } from "../components/SessionAliasDialog";
import { getSessionAgentKey } from "../lib/session-indexes";
import { useSessionAliasMutations } from "./useSessionAliasMutations";

export function useSessionAliasDialog(refreshViews: () => Promise<void>) {
  const [target, setTarget] = createSignal<SessionAliasTarget | null>(null);
  const { saveAlias, removeAlias } = useSessionAliasMutations(refreshViews);

  const openSession = (session: SessionHead) => {
    setTarget({
      ...(session.reference.sourceNodeId ? { sourceNodeId: session.reference.sourceNodeId } : {}),
      agentKey: getSessionAgentKey(session),
      sessionId: session.reference.sessionId,
      title: session.title,
      displayTitle: session.display_title,
    });
  };

  const openBookmark = (bookmark: BookmarkView) => {
    setTarget({
      ...(bookmark.reference.sourceNodeId ? { sourceNodeId: bookmark.reference.sourceNodeId } : {}),
      agentKey: bookmark.reference.agentName,
      sessionId: bookmark.reference.sessionId,
      title:
        bookmark.availability === "available"
          ? bookmark.session.title
          : bookmark.reference.sessionId,
      displayTitle:
        bookmark.availability === "available"
          ? bookmark.session.display_title
          : bookmark.display_title,
    });
  };

  const save = async (alias: string) => {
    const current = target();
    if (current) await saveAlias(current, alias);
  };

  const remove = async () => {
    const current = target();
    if (current) await removeAlias(current);
  };

  const close = () => setTarget(null);

  return {
    get target(): SessionAliasTarget | null {
      return target();
    },
    openSession,
    openBookmark,
    save,
    remove,
    close,
  };
}
