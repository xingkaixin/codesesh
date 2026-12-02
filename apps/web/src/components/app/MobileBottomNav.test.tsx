import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { MemoryRouter } from "react-router-dom";
import type { AgentInfo, ApiProjectGroup, BookmarkView } from "@codesesh/contract";
import { createAgentCatalog } from "../../lib/agents";
import { getProjectGroupIdentity, getProjectIdentityKey } from "../../lib/projects";
import {
  MobileBottomNav,
  type MobileBottomNavActions,
  type MobileBottomNavModel,
} from "./MobileBottomNav";

afterEach(cleanup);

const agents = [{ name: "codex", displayName: "Codex", count: 5 }] as AgentInfo[];

const projects: ApiProjectGroup[] = [
  {
    identityKind: "git_remote",
    identityKey: "github.com/xingkaixin/codesesh",
    displayName: "codesesh-monorepo",
    sessionCount: 62,
  } as ApiProjectGroup,
  {
    identityKind: "git_remote",
    identityKey: "github.com/xingkaixin/borderflow",
    displayName: "borderflow",
    sessionCount: 40,
  } as ApiProjectGroup,
];

function createActions(overrides: Partial<MobileBottomNavActions> = {}): MobileBottomNavActions {
  return {
    onOpenSearch: vi.fn(),
    onCloseSearch: vi.fn(),
    onRetryProjects: vi.fn(),
    onRetryBookmarks: vi.fn(),
    onToggleBookmark: vi.fn(),
    onCopySessionAsMarkdown: vi.fn(),
    onRenameBookmarkedSession: vi.fn(),
    ...overrides,
  };
}

function renderNav(
  model: Partial<MobileBottomNavModel> = {},
  actions: MobileBottomNavActions = createActions(),
) {
  return render(
    <MemoryRouter>
      <MobileBottomNav
        model={{
          viewState: { mode: "root", activeAgentKey: null, activeSessionId: null },
          isSearchMode: false,
          projects,
          projectCount: 30,
          projectsLoading: false,
          projectsError: null,
          selectedProjectNavigationId: null,
          bookmarkedSessions: [],
          bookmarksLoading: false,
          bookmarksError: null,
          agentCatalog: createAgentCatalog(agents),
          ...model,
        }}
        actions={actions}
      />
    </MemoryRouter>,
  );
}

describe("MobileBottomNav", () => {
  it("shows the active project name on the Projects tab and expands recent + all projects", () => {
    const selectedId = getProjectIdentityKey(getProjectGroupIdentity(projects[0]!));
    renderNav({
      viewState: {
        mode: "project",
        activeAgentKey: null,
        activeSessionId: null,
        activeProjectKind: "git_remote",
        activeProjectKey: "github.com/xingkaixin/codesesh",
      },
      selectedProjectNavigationId: selectedId,
    });

    const projectTab = screen.getByRole("button", { name: "codesesh-monorepo" });
    expect(projectTab.getAttribute("aria-expanded")).toBe("false");

    fireEvent.click(projectTab);
    expect(projectTab.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByRole("link", { name: /All projects/ })).toBeTruthy();
    expect(screen.getByRole("link", { name: /borderflow/ })).toBeTruthy();
  });

  it("opens the bookmarks tray and triggers search from the Search tab", () => {
    const actions = createActions();
    const bookmarkedSessions: BookmarkView[] = [
      {
        reference: { agentName: "codex", sessionId: "s-1" },
        bookmarkedAt: 1,
        availability: "session-unavailable",
        display_title: "Pinned review",
      },
    ];
    renderNav({ bookmarkedSessions }, actions);

    fireEvent.click(screen.getByRole("button", { name: /Bookmarks/ }));
    expect(screen.getByText("Pinned review")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    expect(actions.onOpenSearch).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("Pinned review")).toBeNull();
  });
});
