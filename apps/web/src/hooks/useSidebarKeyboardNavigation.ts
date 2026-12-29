import { createMemo, createSignal, onSettled } from "solid-js";
import type { SessionHead } from "@codesesh/contract";
import { isEditableTarget, isInteractiveTarget } from "../lib/keyboard";
import {
  getSessionHeadReferenceKey,
  getSessionReferenceKey,
  type SidebarSessionLookup,
} from "../lib/session-indexes";
import type { ViewState } from "../lib/view-state";

export interface SidebarKeyboardNavigationOptions {
  readonly viewState: ViewState;
  readonly sessions: SessionHead[];
  readonly sessionLookup: SidebarSessionLookup;
  readonly isSearchMode: boolean;
  readonly shortcutHelpOpen: boolean;
  readonly singleKeyShortcutsEnabled?: boolean;
  readonly onOpenSession: (session: SessionHead) => void;
}

export interface SidebarKeyboardSelection {
  scope: string;
  reference: string;
}

export function useSidebarKeyboardNavigation(options: SidebarKeyboardNavigationOptions): {
  readonly selectedSessionReference: string | null;
  readonly selection: SidebarKeyboardSelection | null;
  selectSession: (session: SessionHead) => void;
} {
  const routeSessionReference = createMemo(() => {
    const viewState = options.viewState;
    return viewState.mode === "session"
      ? getSessionReferenceKey({
          agentName: viewState.activeAgentKey,
          sessionId: viewState.activeSessionId,
          sourceNodeId: viewState.sourceNodeId,
        })
      : null;
  });

  const selectionScope = createMemo(() => routeSessionReference() ?? options.viewState.mode);
  const [selection, setSelection] = createSignal<SidebarKeyboardSelection | null>(null);

  const scopedSelection = createMemo(() => {
    const current = selection();
    return current?.scope === selectionScope() ? current : null;
  });

  const selectedSessionReference = createMemo(
    () => scopedSelection()?.reference ?? routeSessionReference(),
  );

  const selectSession = (session: SessionHead) => {
    setSelection({ scope: selectionScope(), reference: getSessionHeadReferenceKey(session) });
  };

  const handleKeydown = (event: KeyboardEvent) => {
    if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
    if (event.isComposing || isEditableTarget(event.target)) return;
    const sessions = options.sessions;
    if (options.isSearchMode || options.shortcutHelpOpen || sessions.length === 0) return;

    const currentScope = selectionScope();
    const currentSelectedReference = selectedSessionReference();
    const sessionLookup = options.sessionLookup;
    const singleKeyShortcutsEnabled = options.singleKeyShortcutsEnabled ?? true;

    const moveSelection = (offset: number) => {
      const currentIndex =
        currentSelectedReference == null
          ? -1
          : (sessionLookup.indexByReference.get(currentSelectedReference) ?? -1);
      const baseIndex = currentIndex >= 0 ? currentIndex : offset >= 0 ? -1 : sessions.length;
      const nextIndex = Math.max(0, Math.min(baseIndex + offset, sessions.length - 1));
      const nextSession = sessions[nextIndex];
      if (nextSession) {
        setSelection({ scope: currentScope, reference: getSessionHeadReferenceKey(nextSession) });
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
          setSelection({ scope: currentScope, reference: getSessionHeadReferenceKey(first) });
        }
        return;
      }
      if (event.key === "G") {
        event.preventDefault();
        const last = sessions.at(-1);
        if (last) {
          setSelection({ scope: currentScope, reference: getSessionHeadReferenceKey(last) });
        }
        return;
      }
    }
    if (event.key !== "Enter" || currentSelectedReference == null) return;
    if (isInteractiveTarget(event.target)) return;

    const selected = sessionLookup.byReference.get(currentSelectedReference);
    if (!selected) return;
    event.preventDefault();
    options.onOpenSession(selected);
  };

  onSettled(() => {
    window.addEventListener("keydown", handleKeydown);
    return () => window.removeEventListener("keydown", handleKeydown);
  });

  return {
    get selectedSessionReference() {
      return selectedSessionReference();
    },
    get selection() {
      return scopedSelection();
    },
    selectSession,
  };
}
