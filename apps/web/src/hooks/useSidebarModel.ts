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
  readonly bookmarkedSessionKeys?: ReadonlySet<string>;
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

function sameStringSet(prev: ReadonlySet<string>, next: ReadonlySet<string>): boolean {
  if (prev === next) return true;
  if (prev.size !== next.size) return false;
  for (const item of prev) {
    if (!next.has(item)) return false;
  }
  return true;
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

  const activeAgentKey = createMemo(() => options.viewState.activeAgentKey);
  const activeAgent = createMemo(() => {
    const key = activeAgentKey();
    return options.agents.find((agent) => agent.name.toLowerCase() === key) ?? null;
  });

  const activeProjectIdentity = createMemo<ProjectRouteIdentity | null>(
    () => {
      const viewState = options.viewState;
      return viewState.mode === "project"
        ? { kind: viewState.activeProjectKind, key: viewState.activeProjectKey }
        : null;
    },
    {
      equals: (prev, next) =>
        prev === next ||
        (prev !== null && next !== null && prev.kind === next.kind && prev.key === next.key),
    },
  );
  const activeProjectIdentityKey = createMemo(() => {
    const identity = activeProjectIdentity();
    return identity ? getProjectIdentityKey(identity) : null;
  });
  const activeProject = createMemo<ProjectNavigationModel | null>(() => {
    const identity = activeProjectIdentity();
    const identityKey = activeProjectIdentityKey();
    if (!identity || !identityKey) return null;
    return {
      identity,
      identityKey,
      project: findProject(options.projects, identityKey),
    };
  });

  const activeProjectSessions = createMemo(() => {
    const key = activeProjectIdentityKey();
    return key ? (options.sessionIndexes.byLandingProjectIdentityKey.get(key) ?? []) : [];
  });

  const openedSessionProjectIdentity = createMemo<ProjectRouteIdentity | null>(
    () => {
      const fromData = openedSessionDataProjectIdentity();
      if (fromData) return fromData;
      const viewState = options.viewState;
      if (viewState.mode !== "session") return null;
      const head = options.sessionIndexes.byRouteKey.get(
        getSessionReferenceKey({
          agentName: viewState.activeAgentKey,
          sessionId: viewState.activeSessionId,
          sourceNodeId: viewState.sourceNodeId,
        }),
      );
      return head?.project_identity ?? null;
    },
    {
      equals: (prev, next) =>
        prev === next ||
        (prev !== null &&
          next !== null &&
          prev.kind === next.kind &&
          prev.key === next.key &&
          ("displayName" in prev ? prev.displayName : undefined) ===
            ("displayName" in next ? next.displayName : undefined)),
    },
  );

  const selectedProjectIdentity = createMemo<ProjectRouteIdentity | null>(
    () => {
      const mode = options.viewState.mode;
      if (mode === "project") return activeProjectIdentity();
      if (mode === "session") return openedSessionProjectIdentity();
      return null;
    },
    {
      equals: (prev, next) =>
        prev === next ||
        (prev !== null &&
          next !== null &&
          prev.kind === next.kind &&
          prev.key === next.key &&
          ("displayName" in prev ? prev.displayName : undefined) ===
            ("displayName" in next ? next.displayName : undefined)),
    },
  );
  const selectedProjectIdentityKey = createMemo(() => {
    const identity = selectedProjectIdentity();
    return identity ? getProjectIdentityKey(identity) : null;
  });

  const selectedProjectNavigation = createMemo<ProjectNavigationModel | null>(() => {
    const identity = selectedProjectIdentity();
    const identityKey = selectedProjectIdentityKey();
    if (!identity || !identityKey) return null;
    const active = activeProject();
    if (active?.identityKey === identityKey) return active;
    return {
      identity,
      identityKey,
      project: findProject(options.projects, identityKey),
    };
  });

  const sidebarSessions = createMemo(() => {
    const viewState = options.viewState;
    if (viewState.mode === "agent") {
      return options.sessionIndexes.byAgent.get(viewState.activeAgentKey) ?? [];
    }
    return getProjectSessions(
      options.sessionIndexes,
      selectedProjectIdentityKey(),
      options.selectedProjectAgent,
    );
  });

  const sidebarSessionLookup = createMemo(() => buildSidebarSessionLookup(sidebarSessions()));

  const bookmarkedSidebarSessionReferences = createMemo(
    () => {
      const bookmarkKeys = options.bookmarkedSessionKeys;
      if (bookmarkKeys !== undefined) {
        const result = new Set<string>();
        if (bookmarkKeys.size === 0) return result;
        const lookup = sidebarSessionLookup().byReference;
        for (const key of bookmarkKeys) {
          if (lookup.has(key)) result.add(key);
        }
        return result;
      }
      const isSessionBookmarked = options.isSessionBookmarked;
      return new Set(
        sidebarSessions()
          .filter((sessionItem) =>
            isSessionBookmarked(
              sessionItem.reference.agentName,
              sessionItem.reference.sessionId,
              sessionItem.reference.sourceNodeId,
            ),
          )
          .map(getSessionHeadReferenceKey),
      );
    },
    { equals: sameStringSet },
  );

  return {
    get activeAgentKey() {
      return activeAgentKey();
    },
    get activeAgent() {
      return activeAgent();
    },
    get activeProject() {
      return activeProject();
    },
    get activeProjectSessions() {
      return activeProjectSessions();
    },
    get openedSessionProjectIdentity() {
      return openedSessionProjectIdentity();
    },
    get selectedProjectNavigation() {
      return selectedProjectNavigation();
    },
    get sidebarSessions() {
      return sidebarSessions();
    },
    get sidebarSessionLookup() {
      return sidebarSessionLookup();
    },
    get bookmarkedSidebarSessionReferences() {
      return bookmarkedSidebarSessionReferences();
    },
  };
}
