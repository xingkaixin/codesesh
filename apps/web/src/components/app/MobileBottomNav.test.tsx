import { flush } from "solid-js";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AgentInfo, ApiProjectGroup, BookmarkView } from "@codesesh/contract";
import { createAgentCatalog } from "../../lib/agents";
import { getProjectGroupIdentity, getProjectIdentityKey } from "../../lib/projects";
import { MemoryRouter } from "../../test/router-helper";
import {
  MobileBottomNav,
  type MobileBottomNavActions,
  type MobileBottomNavModel,
} from "./MobileBottomNav";

afterEach(() => {
  cleanup();
  Object.defineProperty(window, "scrollY", { value: 0, configurable: true, writable: true });
});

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
  return render(() => (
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
    </MemoryRouter>
  ));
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
    flush();
    expect(projectTab.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByRole("link", { name: /All projects/ })).toBeTruthy();
    expect(screen.getByRole("link", { name: /borderflow/ })).toBeTruthy();
  });

  it("opens the bookmarks tray and closes it when activating Search", async () => {
    const onOpenSearch = vi.fn();
    const bookmarkedSessions: BookmarkView[] = [
      {
        reference: { agentName: "codex", sessionId: "s-1" },
        bookmarkedAt: 1,
        availability: "session-unavailable",
        display_title: "Pinned review",
      },
    ];
    renderNav({ bookmarkedSessions }, createActions({ onOpenSearch }));

    const bookmarksTab = screen.getByRole("button", { name: /Bookmarks/ });
    fireEvent.click(bookmarksTab);
    flush();
    expect(screen.getByRole("dialog", { name: "Bookmarks" })).toBeTruthy();
    expect(screen.getByText("Pinned review")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Search", hidden: true }));
    flush();
    await waitFor(() => {
      expect(screen.queryByText("Pinned review")).toBeNull();
    });
    expect(onOpenSearch).toHaveBeenCalledTimes(1);
    expect(document.activeElement).not.toBe(bookmarksTab);
  });

  it("opens Projects as a dialog, moves focus inside, and returns focus on Escape and Close", async () => {
    renderNav();

    const projectTab = screen.getByRole("button", { name: "Projects" });
    fireEvent.click(projectTab);
    flush();

    const dialog = screen.getByRole("dialog", { name: "Switch project" });
    expect(dialog).toBeTruthy();

    await waitFor(() => {
      expect(dialog.contains(document.activeElement)).toBe(true);
    });

    fireEvent.keyDown(document.activeElement ?? dialog, { key: "Escape" });
    flush();

    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Switch project" })).toBeNull();
      expect(document.activeElement).toBe(projectTab);
    });

    fireEvent.click(projectTab);
    flush();
    const reopenedDialog = screen.getByRole("dialog", { name: "Switch project" });
    fireEvent.click(within(reopenedDialog).getByRole("button", { name: "Close" }));
    flush();

    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Switch project" })).toBeNull();
      expect(document.activeElement).toBe(projectTab);
    });
  });

  it("switches from Projects to Bookmarks in one click without stealing focus back to Projects", async () => {
    renderNav();

    const projectTab = screen.getByRole("button", { name: "Projects" });
    const bookmarksTab = screen.getByRole("button", { name: /Bookmarks/ });

    fireEvent.click(projectTab);
    flush();
    expect(screen.getByRole("dialog", { name: "Switch project" })).toBeTruthy();

    fireEvent.click(bookmarksTab);
    flush();

    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Switch project" })).toBeNull();
      const bookmarksDialog = screen.getByRole("dialog", { name: "Bookmarks" });
      expect(bookmarksDialog.contains(document.activeElement)).toBe(true);
    });
  });

  it("keeps nested SessionActionsMenu operable inside Bookmarks without closing the tray", async () => {
    const onToggleBookmark = vi.fn();
    const bookmarkedSessions: BookmarkView[] = [
      {
        reference: { agentName: "codex", sessionId: "s-1" },
        bookmarkedAt: 1,
        availability: "session-unavailable",
        display_title: "Pinned review",
      },
    ];
    renderNav({ bookmarkedSessions }, createActions({ onToggleBookmark }));

    fireEvent.click(screen.getByRole("button", { name: /Bookmarks/ }));
    flush();
    const dialog = screen.getByRole("dialog", { name: "Bookmarks" });

    fireEvent.click(within(dialog).getByRole("button", { name: "Session options" }));
    flush();
    const removeItem = await screen.findByRole("menuitem", { name: "Remove bookmark" });
    expect(screen.getByRole("dialog", { name: "Bookmarks" })).toBeTruthy();

    fireEvent.click(removeItem);
    flush();
    expect(onToggleBookmark).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("dialog", { name: "Bookmarks" })).toBeTruthy();
  });

  it("exposes folded dock button accessible name starting with its visible label and aria-expanded=false", async () => {
    Object.defineProperty(document.documentElement, "scrollHeight", {
      value: 2000,
      configurable: true,
    });
    Object.defineProperty(window, "innerHeight", { value: 800, configurable: true });

    renderNav();
    flush();

    Object.defineProperty(window, "scrollY", { value: 120, configurable: true, writable: true });
    window.dispatchEvent(new Event("scroll"));
    flush();

    const foldedButton = await screen.findByRole("button", { name: /^Dashboard/ });
    expect(foldedButton.getAttribute("aria-expanded")).toBe("false");
    expect(foldedButton.getAttribute("aria-label")).toBe("Dashboard, expand navigation");
  });
});
