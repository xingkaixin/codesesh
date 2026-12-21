import { useCallback, useEffect, useEffectEvent, useState } from "react";
import type { SessionHead } from "@codesesh/contract";
import { isEditableTarget, isInteractiveTarget } from "../lib/keyboard";
import {
  getSessionHeadReferenceKey,
  getSessionReferenceKey,
  type SidebarSessionLookup,
} from "../lib/session-indexes";
import type { ViewState } from "../lib/view-state";

interface SidebarKeyboardNavigationOptions {
  viewState: ViewState;
  sessions: SessionHead[];
  sessionLookup: SidebarSessionLookup;
  isSearchMode: boolean;
  shortcutHelpOpen: boolean;
  singleKeyShortcutsEnabled?: boolean;
  onOpenSession: (session: SessionHead) => void;
}

export function useSidebarKeyboardNavigation({
  viewState,
  sessions,
  sessionLookup,
  isSearchMode,
  shortcutHelpOpen,
  singleKeyShortcutsEnabled = true,
  onOpenSession,
}: SidebarKeyboardNavigationOptions) {
  const routeSessionReference =
    viewState.mode === "session"
      ? getSessionReferenceKey({
          agentName: viewState.activeAgentKey,
          sessionId: viewState.activeSessionId,
          sourceNodeId: viewState.sourceNodeId,
        })
      : null;
  const selectionScope = routeSessionReference ?? viewState.mode;
  const [selection, setSelection] = useState<{ scope: string; reference: string } | null>(null);
  const selectedSessionReference =
    selection?.scope === selectionScope ? selection.reference : routeSessionReference;

  const selectSession = useCallback(
    (session: SessionHead) => {
      setSelection({ scope: selectionScope, reference: getSessionHeadReferenceKey(session) });
    },
    [selectionScope],
  );

  const handleKeydown = useEffectEvent((event: KeyboardEvent) => {
    if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
    if (event.isComposing || isEditableTarget(event.target)) return;
    if (isSearchMode || shortcutHelpOpen || sessions.length === 0) return;

    const moveSelection = (offset: number) => {
      const currentIndex =
        selectedSessionReference == null
          ? -1
          : (sessionLookup.indexByReference.get(selectedSessionReference) ?? -1);
      const baseIndex = currentIndex >= 0 ? currentIndex : offset >= 0 ? -1 : sessions.length;
      const nextIndex = Math.max(0, Math.min(baseIndex + offset, sessions.length - 1));
      const nextSession = sessions[nextIndex];
      if (nextSession) {
        setSelection({ scope: selectionScope, reference: getSessionHeadReferenceKey(nextSession) });
      }
    };

    if (singleKeyShortcutsEnabled) {
      if (event.key === "j") {
        event.preventDefault();
        moveSelection(1);
        return;
      }
      if (event.key === "k") {
        event.preventDefault();
        moveSelection(-1);
        return;
      }
      if (event.key === "g") {
        event.preventDefault();
        const first = sessions[0];
        if (first) {
          setSelection({ scope: selectionScope, reference: getSessionHeadReferenceKey(first) });
        }
        return;
      }
      if (event.key === "G") {
        event.preventDefault();
        const last = sessions.at(-1);
        if (last) {
          setSelection({ scope: selectionScope, reference: getSessionHeadReferenceKey(last) });
        }
        return;
      }
    }
    if (event.key !== "Enter" || selectedSessionReference == null) return;
    if (isInteractiveTarget(event.target)) return;

    const selected = sessionLookup.byReference.get(selectedSessionReference);
    if (!selected) return;
    event.preventDefault();
    onOpenSession(selected);
  });

  useEffect(() => {
    window.addEventListener("keydown", handleKeydown);
    return () => window.removeEventListener("keydown", handleKeydown);
  }, []);

  return {
    selectedSessionReference,
    selection: selection?.scope === selectionScope ? selection : null,
    selectSession,
  };
}
