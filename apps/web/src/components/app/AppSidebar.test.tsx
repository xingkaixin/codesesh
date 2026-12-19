import { cleanup, render, screen } from "@testing-library/react";
import { SAMPLE_SCAN_STATUS_EVENT, SAMPLE_SESSION_HEAD } from "@codesesh/contract/test-fixtures";
import { afterEach, describe, expect, it, vi } from "vitest";
import { MemoryRouter } from "react-router-dom";
import {
  createSessionIdentity,
  type AgentInfo,
  type ApiProjectGroup,
  type BookmarkView,
  type ScanStatusEvent,
  type SessionHead,
} from "@codesesh/contract";
import { createAgentCatalog } from "../../lib/agents";
import { ScanStatusProvider } from "../../hooks/useScanStatus";
import { buildSidebarSessionLookup } from "../../lib/session-indexes";
import { SessionTreeSidebar } from "../SessionTreeSidebar";
import { AppSidebar, type AppSidebarActions, type AppSidebarViewModel } from "./AppSidebar";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const agents = [{ name: "codex", displayName: "Codex", count: 5 }] as AgentInfo[];

const projects = [
  {
    identityKind: "path",
    identityKey: "/repo/codesesh",
    displayName: "codesesh",
    sessionCount: 12,
  },
] as ApiProjectGroup[];

function createActions(overrides: Partial<AppSidebarActions> = {}): AppSidebarActions {
  return {
    onCollapse: vi.fn(),
    onToggleBookmark: vi.fn(),
    onSelectFlatSidebarSession: vi.fn(),
    onCopySessionAsMarkdown: vi.fn(),
    onToggleSidebarSessionBookmark: vi.fn(),
    onRenameSession: vi.fn(),
    onRenameBookmarkedSession: vi.fn(),
    onRetryProjects: vi.fn(),
    onRetryBookmarks: vi.fn(),
    onOpenSearch: vi.fn(),
    onChangeTheme: vi.fn(),
    onShowShortcuts: vi.fn(),
    ...overrides,
  };
}

function buildSidebarElement(
  model: Partial<AppSidebarViewModel> = {},
  actions: AppSidebarActions = createActions(),
  scanStatus: ScanStatusEvent = SAMPLE_SCAN_STATUS_EVENT,
) {
  return (
    <ScanStatusProvider initialStatus={scanStatus}>
      <MemoryRouter>
        <AppSidebar
          model={{
            sidebarCollapsed: false,
            viewState: { mode: "root", activeAgentKey: null, activeSessionId: null },
            agentCatalog: createAgentCatalog(agents),
            projects,
            projectCount: projects.length,
            projectsError: null,
            projectsLoading: false,
            selectedProjectNavigationId: null,
            bookmarkedSessions: [],
            bookmarksError: null,
            bookmarksLoading: false,
            sidebarSessions: [],
            sidebarSessionLookup: buildSidebarSessionLookup([]),
            bookmarkedSidebarSessionReferences: new Set(),
            isSearchMode: false,
            shortcutHelpOpen: false,
            hubEnabled: false,
            sessionCount: 0,
            theme: "system",
            ...model,
          }}
          actions={actions}
        />
      </MemoryRouter>
    </ScanStatusProvider>
  );
}

function renderSidebar(
  model: Partial<AppSidebarViewModel> = {},
  actions: AppSidebarActions = createActions(),
  scanStatus: ScanStatusEvent = SAMPLE_SCAN_STATUS_EVENT,
) {
  return render(buildSidebarElement(model, actions, scanStatus));
}

describe("AppSidebar", () => {
  it("renders unavailable bookmark facts without navigable stale session links", () => {
    const bookmarkedSessions: BookmarkView[] = [
      {
        reference: { agentName: "codex", sessionId: "gone" },
        bookmarkedAt: 2,
        availability: "session-unavailable",
        display_title: "Lost alias",
      },
      {
        reference: { agentName: "removed-agent", sessionId: "orphan" },
        bookmarkedAt: 1,
        availability: "agent-unavailable",
      },
    ];

    renderSidebar({ bookmarkedSessions });

    expect(screen.getByText("Lost alias")).toBeTruthy();
    expect(screen.getByText("Codex · gone · Session unavailable")).toBeTruthy();
    expect(screen.getByText("removed-agent · Agent unavailable")).toBeTruthy();
    expect(screen.queryByRole("link", { name: /Lost alias/ })).toBeNull();
    expect(screen.queryByRole("link", { name: /orphan/ })).toBeNull();
  });

  it("does not rerender SessionTreeSidebar when sidebar inputs are unchanged", async () => {
    const renderSpy = vi.spyOn(SessionTreeSidebar, "type");
    const sidebarSessions: SessionHead[] = [
      {
        ...SAMPLE_SESSION_HEAD,
        ...createSessionIdentity({ agentName: "codex", sessionId: "session-1" }),
      },
    ];
    const sidebarSessionLookup = buildSidebarSessionLookup(sidebarSessions);
    const bookmarkedSidebarSessionReferences = new Set<string>();
    const agentCatalog = createAgentCatalog(agents);
    const viewState = {
      mode: "session" as const,
      activeAgentKey: "codex",
      activeSessionId: "session-1",
    };
    const actions = createActions();
    const baseModel: Partial<AppSidebarViewModel> = {
      viewState,
      agentCatalog,
      projects,
      selectedProjectNavigationId: "path:/repo/codesesh",
      sidebarSessions,
      sidebarSessionLookup,
      bookmarkedSidebarSessionReferences,
      sessionCount: 1,
    };

    const { rerender } = renderSidebar(baseModel, actions);
    await screen.findByRole("tree");
    const rendersAfterMount = renderSpy.mock.calls.length;
    expect(rendersAfterMount).toBeGreaterThan(0);

    rerender(
      buildSidebarElement(
        {
          ...baseModel,
          sessionCount: 2,
        },
        { ...actions },
      ),
    );

    expect(renderSpy).toHaveBeenCalledTimes(rendersAfterMount);

    // Passing a fresh callback reference breaks memoization and triggers a rerender,
    // confirming the spy observes real SessionTreeSidebar renders.
    rerender(
      buildSidebarElement(
        {
          ...baseModel,
          sessionCount: 2,
        },
        {
          ...actions,
          onCopySessionAsMarkdown: vi.fn(),
        },
      ),
    );

    expect(renderSpy).toHaveBeenCalledTimes(rendersAfterMount + 1);
  });

  it("only passes sourceLabel to SessionTreeSidebar when sidebarSessions span multiple sources", async () => {
    const renderSpy = vi.spyOn(SessionTreeSidebar, "type");
    const localImplicitSession: SessionHead = {
      ...SAMPLE_SESSION_HEAD,
      ...createSessionIdentity({ agentName: "codex", sessionId: "local-1" }),
    };
    const localExplicitSession: SessionHead = {
      ...SAMPLE_SESSION_HEAD,
      ...createSessionIdentity({
        agentName: "codex",
        sessionId: "local-2",
        sourceNodeId: "local",
      }),
    };
    const remoteSession: SessionHead = {
      ...SAMPLE_SESSION_HEAD,
      ...createSessionIdentity({
        agentName: "codex",
        sessionId: "remote-1",
        sourceNodeId: "worker-a",
      }),
    };
    const singleSourceSessions = [localImplicitSession, localExplicitSession];
    const multiSourceSessions = [localImplicitSession, remoteSession];
    const actions = createActions();
    const baseModel: Partial<AppSidebarViewModel> = {
      viewState: {
        mode: "project",
        activeAgentKey: null,
        activeSessionId: null,
        activeProjectKind: "path",
        activeProjectKey: "/repo/codesesh",
      },
      selectedProjectNavigationId: "path:/repo/codesesh",
    };

    const { rerender } = renderSidebar(
      {
        ...baseModel,
        sidebarSessions: singleSourceSessions,
        sidebarSessionLookup: buildSidebarSessionLookup(singleSourceSessions),
      },
      actions,
    );
    await screen.findByRole("tree");
    expect(renderSpy.mock.calls.at(-1)?.[0]?.sourceLabel).toBeUndefined();

    rerender(
      buildSidebarElement(
        {
          ...baseModel,
          sidebarSessions: multiSourceSessions,
          sidebarSessionLookup: buildSidebarSessionLookup(multiSourceSessions),
        },
        actions,
      ),
    );
    expect(typeof renderSpy.mock.calls.at(-1)?.[0]?.sourceLabel).toBe("function");
  });
});
