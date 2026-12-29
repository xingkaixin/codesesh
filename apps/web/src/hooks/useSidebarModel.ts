import { createMemo } from "solid-js";
import type { AgentInfo, ApiProjectGroup, SessionDetail, SessionHead } from "@codesesh/contract";
import {
  getProjectGroupIdentity,
  getProjectIdentityKey,
  type ProjectRouteIdentity,
} from "../lib/projects";
import {
  buildSidebarSessionLookup,
  getProjectAgentKey,
  getSessionHeadReferenceKey,
  getSessionReferenceKey,
  type SessionIndexes,
} from "../lib/session-indexes";
import type { ViewState } from "../lib/view-state";

export interface UseSidebarModelOptions {
  readonly viewState: ViewState;
  readonly sessionIndexes: SessionIndexes;
  readonly session: SessionDetail | null;
  readonly agents: AgentInfo[];
  readonly projects: ApiProjectGroup[];
  readonly selectedProjectAgent?: string;
  readonly isSessionBookmarked: (
    agentKey: string,
    sessionId: string,
    sourceNodeId?: string,
  ) => boolean;
}

export interface ProjectNavigationModel {
  identity: ProjectRouteIdentity;
  identityKey: string;
  project: ApiProjectGroup | null;
}

function findProject(
  projects: ApiProjectGroup[],
  identityKey: string,
): ProjectNavigationModel["project"] {
  return (
    projects.find(
      (project) => identityKey === getProjectIdentityKey(getProjectGroupIdentity(project)),
    ) ?? null
  );
}

function getProjectSessions(
  sessionIndexes: SessionIndexes,
  projectIdentityKey: string | null,
  agentKey?: string,
): SessionHead[] {
  if (!projectIdentityKey) return [];
  if (!agentKey) {
    return sessionIndexes.byProjectIdentityKey.get(projectIdentityKey) ?? [];
  }
  return (
    sessionIndexes.byProjectAgentKey.get(getProjectAgentKey(projectIdentityKey, agentKey)) ?? []
  );
}

export function useSidebarModel(options: UseSidebarModelOptions) {
  // Narrow to project identity fields so streaming message appends on the active
  // session do not invalidate sidebarSessions or sidebarSessionLookup.
  const openedSessionDataProjectIdentity = createMemo(
    () => {
      const viewState = options.viewState;
      const session = options.session;
      if (
        viewState.mode !== "session" ||
        !session ||
        session.reference.agentName !== viewState.activeAgentKey ||
        session.reference.sessionId !== viewState.activeSessionId ||
        (session.reference.sourceNodeId ?? "local") !== (viewState.sourceNodeId ?? "local")
      ) {
        return null;
      }
      const identity = session.project_identity;
      if (
        identity?.kind === undefined ||
        identity.key === undefined ||
        identity.displayName === undefined
      ) {
        return null;
      }
      return {
        kind: identity.kind,
        key: identity.key,
        displayName: identity.displayName,
      };
    },
    {
      equals: (prev, next) =>
        prev === next ||
        (prev !== null &&
          next !== null &&
          prev.kind === next.kind &&
          prev.key === next.key &&
          prev.displayName === next.displayName),
    },
  );

  const model = createMemo(() => {
    const viewState = options.viewState;
    const agents = options.agents;
    const projects = options.projects;
    const sessionIndexes = options.sessionIndexes;
    const selectedProjectAgent = options.selectedProjectAgent;

    const activeAgentKey = viewState.activeAgentKey;
    const activeAgent = agents.find((agent) => agent.name.toLowerCase() === activeAgentKey) ?? null;
    const activeProjectIdentity: ProjectRouteIdentity | null =
      viewState.mode === "project"
        ? { kind: viewState.activeProjectKind, key: viewState.activeProjectKey }
        : null;
    const activeProjectIdentityKey = activeProjectIdentity
      ? getProjectIdentityKey(activeProjectIdentity)
      : null;
    const activeProject =
      activeProjectIdentity && activeProjectIdentityKey
        ? {
            identity: activeProjectIdentity,
            identityKey: activeProjectIdentityKey,
            project: findProject(projects, activeProjectIdentityKey),
          }
        : null;
    const activeProjectSessions = activeProjectIdentityKey
      ? (sessionIndexes.byLandingProjectIdentityKey.get(activeProjectIdentityKey) ?? [])
      : [];

    const openedSessionHead =
      viewState.mode === "session"
        ? (sessionIndexes.byRouteKey.get(
            getSessionReferenceKey({
              agentName: viewState.activeAgentKey,
              sessionId: viewState.activeSessionId,
              sourceNodeId: viewState.sourceNodeId,
            }),
          ) ?? null)
        : null;
    const openedSessionProjectIdentity =
      openedSessionDataProjectIdentity() ?? openedSessionHead?.project_identity ?? null;
    const selectedProjectIdentity =
      viewState.mode === "project"
        ? activeProjectIdentity
        : viewState.mode === "session"
          ? openedSessionProjectIdentity
          : null;
    const selectedProjectIdentityKey = selectedProjectIdentity
      ? getProjectIdentityKey(selectedProjectIdentity)
      : null;
    let selectedProjectNavigation: ProjectNavigationModel | null = null;
    if (selectedProjectIdentity && selectedProjectIdentityKey) {
      selectedProjectNavigation =
        activeProject?.identityKey === selectedProjectIdentityKey
          ? activeProject
          : {
              identity: selectedProjectIdentity,
              identityKey: selectedProjectIdentityKey,
              project: findProject(projects, selectedProjectIdentityKey),
            };
    }

    const sidebarSessions =
      viewState.mode === "agent"
        ? (sessionIndexes.byAgent.get(viewState.activeAgentKey) ?? [])
        : getProjectSessions(sessionIndexes, selectedProjectIdentityKey, selectedProjectAgent);
    const sidebarSessionLookup = buildSidebarSessionLookup(sidebarSessions);
    return {
      activeAgentKey,
      activeAgent,
      activeProject,
      activeProjectSessions,
      openedSessionProjectIdentity,
      selectedProjectNavigation,
      sidebarSessions,
      sidebarSessionLookup,
    };
  });

  const bookmarkedSidebarSessionReferences = createMemo(() => {
    const isSessionBookmarked = options.isSessionBookmarked;
    return new Set(
      model()
        .sidebarSessions.filter((sessionItem) =>
          isSessionBookmarked(
            sessionItem.reference.agentName,
            sessionItem.reference.sessionId,
            sessionItem.reference.sourceNodeId,
          ),
        )
        .map(getSessionHeadReferenceKey),
    );
  });

  return {
    get activeAgentKey() {
      return model().activeAgentKey;
    },
    get activeAgent() {
      return model().activeAgent;
    },
    get activeProject() {
      return model().activeProject;
    },
    get activeProjectSessions() {
      return model().activeProjectSessions;
    },
    get openedSessionProjectIdentity() {
      return model().openedSessionProjectIdentity;
    },
    get selectedProjectNavigation() {
      return model().selectedProjectNavigation;
    },
    get sidebarSessions() {
      return model().sidebarSessions;
    },
    get sidebarSessionLookup() {
      return model().sidebarSessionLookup;
    },
    get bookmarkedSidebarSessionReferences() {
      return bookmarkedSidebarSessionReferences();
    },
  };
}
