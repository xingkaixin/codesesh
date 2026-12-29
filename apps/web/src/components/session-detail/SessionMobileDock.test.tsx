import { createMemo, createSignal, flush } from "solid-js";
import type { JSX } from "@solidjs/web";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AgentInfo, ApiProjectGroup } from "@codesesh/contract";
import { createAgentCatalog } from "../../lib/agents";
import { MemoryRouter } from "../../test/router-helper";
import {
  MobileBottomNav,
  type MobileBottomNavActions,
  type MobileBottomNavModel,
} from "../app/MobileBottomNav";
import {
  MobileSessionDockContext,
  type MobileSessionDockContextValue,
  type SessionDockOverride,
} from "../app/MobileSessionDockContext";
import type { FileChangeSummary } from "./file-change";
import type { SessionAnchorScrollHandler } from "./scroll-behavior";
import { SessionMobileDockBridge, type SessionMobileFindBinding } from "./SessionMobileDock";
import type { SessionDetailToc, ToolFilterItem } from "./toc";
import { useSessionFilters } from "./useSessionFilters";

afterEach(() => {
  cleanup();
  Object.defineProperty(window, "scrollY", { value: 0, configurable: true, writable: true });
});

const agents = [{ name: "codex", displayName: "Codex", count: 2 }] as AgentInfo[];

const projects: ApiProjectGroup[] = [
  {
    identityKind: "git_remote",
    identityKey: "github.com/xingkaixin/codesesh",
    displayName: "codesesh-monorepo",
    sessionCount: 12,
  } as ApiProjectGroup,
];

const TOOLS: ToolFilterItem[] = [
  { id: "tool:read", toolKey: "read", label: "Read", count: 3, kind: "read" },
  { id: "tool:edit", toolKey: "edit", label: "Edit", count: 2, kind: "write" },
];

const toc: SessionDetailToc = {
  filterIds: new Set<string>(["user", "agent_message", ...TOOLS.map((tool) => tool.id)]),
  counts: { user: 2, agent_message: 2, thinking: 0, plan: 0, tools_all: 5 },
  tools: TOOLS,
  maxToolCount: 3,
  totalUnitCount: 9,
};

const fileChangeSummary: FileChangeSummary = {
  read: [
    {
      path: "/repo/src/app.ts",
      count: 1,
      latestTime: 1,
      latestAnchorId: "turn-1",
      toolLabel: "Read",
      anchors: [{ anchorId: "turn-1", time: 1, toolLabel: "Read" }],
    },
  ],
  edit: [
    {
      path: "/repo/src/dock.ts",
      count: 1,
      latestTime: 2,
      latestAnchorId: "turn-2",
      toolLabel: "Edit",
      anchors: [{ anchorId: "turn-2", time: 2, toolLabel: "Edit" }],
    },
  ],
  write: [],
  delete: [],
};

function createFindBinding(
  overrides: Partial<SessionMobileFindBinding> = {},
): SessionMobileFindBinding {
  return {
    open: false,
    query: "",
    activeIndex: 0,
    matchCount: 0,
    searching: false,
    failed: false,
    onRetry: vi.fn(),
    onChangeQuery: vi.fn(),
    onPrev: vi.fn(),
    onNext: vi.fn(),
    onOpen: vi.fn(),
    onClose: vi.fn(),
    ...overrides,
  };
}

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

const NOOP_JUMP: SessionAnchorScrollHandler = vi.fn();
const NOOP_RECEIPT = vi.fn();

function SessionDockHarness(props: {
  findOverrides?: Partial<SessionMobileFindBinding>;
  onJumpToAnchor?: SessionAnchorScrollHandler;
  children?: JSX.Element;
}) {
  const [sessionDock, setSessionDock] = createSignal<SessionDockOverride | null>(null);
  const [quickNavOpen, setQuickNavOpen] = createSignal(false);
  const [findOpen, setFindOpen] = createSignal(false);
  const filters = useSessionFilters(
    () => toc,
    () => "session-1",
  );

  const handleOpenFind = () => setFindOpen(true);
  const handleCloseFind = () => setFindOpen(false);
  const toggleQuickNav = () => setQuickNavOpen((open) => !open);
  const closeQuickNav = () => setQuickNavOpen(false);
  const setOpenReceipt = () => {};
  const isRestoringSavedScroll = () => false;

  const stableFind = createMemo(() =>
    createFindBinding({
      open: findOpen(),
      onOpen: handleOpenFind,
      onClose: handleCloseFind,
      ...props.findOverrides,
    }),
  );

  const contextValue: MobileSessionDockContextValue = {
    setSessionDock,
    setOpenReceipt,
    toggleQuickNav,
    get quickNavOpen() {
      return quickNavOpen();
    },
    closeQuickNav,
    isRestoringSavedScroll,
  };

  const navActions = createActions();

  const model: MobileBottomNavModel = {
    viewState: { mode: "root", activeAgentKey: null, activeSessionId: null },
    isSearchMode: false,
    projects,
    projectCount: 1,
    projectsLoading: false,
    projectsError: null,
    selectedProjectNavigationId: null,
    bookmarkedSessions: [],
    bookmarksLoading: false,
    bookmarksError: null,
    agentCatalog: createAgentCatalog(agents),
  };

  return (
    <MemoryRouter>
      <MobileSessionDockContext value={contextValue}>
        <SessionMobileDockBridge
          toc={toc}
          state={filters.state}
          actions={filters.actions}
          visibleUnitCount={toc.totalUnitCount}
          fileChangeSummary={fileChangeSummary}
          baseDirectory="/repo"
          onJumpToAnchor={props.onJumpToAnchor ?? NOOP_JUMP}
          find={stableFind()}
          onOpenReceipt={NOOP_RECEIPT}
        />
        <MobileBottomNav
          model={model}
          actions={navActions}
          sessionDock={sessionDock()}
          quickNavOpen={quickNavOpen()}
          onCloseQuickNav={closeQuickNav}
        />
        {props.children}
      </MobileSessionDockContext>
    </MemoryRouter>
  );
}

describe("SessionMobileDock", () => {
  it("opens Filters as an accessible dialog, moves focus inside, and returns focus on Escape", async () => {
    render(() => <SessionDockHarness />);

    const filtersButton = await screen.findByRole("button", { name: "Filters" });
    fireEvent.click(filtersButton);
    flush();

    const dialog = screen.getByRole("dialog", { name: "Content filters" });
    expect(dialog).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "Close" })).toBeTruthy();

    await waitFor(() => {
      expect(dialog.contains(document.activeElement)).toBe(true);
    });

    fireEvent.keyDown(document.activeElement ?? dialog, { key: "Escape" });
    flush();

    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Content filters" })).toBeNull();
      expect(document.activeElement).toBe(filtersButton);
    });
  });

  it("opens Files as an accessible dialog and returns focus to Files on Close button", async () => {
    render(() => <SessionDockHarness />);

    const filesButton = await screen.findByRole("button", { name: /Files/ });
    fireEvent.click(filesButton);
    flush();

    const dialog = screen.getByRole("dialog", { name: "File Tracker" });
    expect(dialog).toBeTruthy();

    await waitFor(() => {
      expect(dialog.contains(document.activeElement)).toBe(true);
    });

    fireEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    flush();

    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "File Tracker" })).toBeNull();
      expect(document.activeElement).toBe(filesButton);
    });
  });

  it("opens Quick Nav from the Navigation button and restores focus on Escape", async () => {
    render(() => <SessionDockHarness />);

    const navButton = await screen.findByRole("button", { name: "Navigation" });
    fireEvent.click(navButton);
    flush();

    const dialog = screen.getByRole("dialog", { name: "Navigation" });
    expect(dialog).toBeTruthy();

    await waitFor(() => {
      expect(dialog.contains(document.activeElement)).toBe(true);
    });

    fireEvent.keyDown(document.activeElement ?? dialog, { key: "Escape" });
    flush();

    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Navigation" })).toBeNull();
      expect(document.activeElement).toBe(navButton);
    });
  });

  it("switches from Filters to Files and Find in one click without stealing focus back to Filters", async () => {
    render(() => <SessionDockHarness />);

    const filtersButton = await screen.findByRole("button", { name: "Filters" });
    const filesButton = screen.getByRole("button", { name: /Files/ });
    const findButton = screen.getByRole("button", { name: "Find" });

    fireEvent.click(filtersButton);
    flush();
    expect(screen.getByRole("dialog", { name: "Content filters" })).toBeTruthy();

    fireEvent.click(filesButton);
    flush();
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Content filters" })).toBeNull();
      const filesDialog = screen.getByRole("dialog", { name: "File Tracker" });
      expect(filesDialog.contains(document.activeElement)).toBe(true);
    });

    fireEvent.click(findButton);
    flush();
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "File Tracker" })).toBeNull();
      expect(screen.getByRole("searchbox", { name: "Find in session" })).toBeTruthy();
      expect(document.activeElement).not.toBe(filesButton);
    });
  });

  it("starts the folded session dock button accessible name with its visible Filters label", async () => {
    Object.defineProperty(document.documentElement, "scrollHeight", {
      value: 2000,
      configurable: true,
    });
    Object.defineProperty(window, "innerHeight", { value: 800, configurable: true });

    render(() => <SessionDockHarness />);
    await screen.findByRole("button", { name: "Filters" });

    Object.defineProperty(window, "scrollY", { value: 120, configurable: true, writable: true });
    window.dispatchEvent(new Event("scroll"));
    flush();

    const foldedButton = await screen.findByRole("button", { name: /^Filters/ });
    expect(foldedButton.getAttribute("aria-expanded")).toBe("false");
    expect(foldedButton.getAttribute("aria-label")).toBe("Filters, expand navigation");
  });

  it("closes Bookmarks cleanly when switching to Filters, Navigation, or Find from Quick Nav", async () => {
    render(() => <SessionDockHarness />);

    const navButton = await screen.findByRole("button", { name: "Navigation" });
    const filtersButton = screen.getByRole("button", { name: "Filters" });
    const findButton = screen.getByRole("button", { name: "Find" });

    fireEvent.click(navButton);
    flush();
    const quickNavDialog = screen.getByRole("dialog", { name: "Navigation" });
    fireEvent.click(within(quickNavDialog).getByRole("button", { name: "Bookmarks" }));
    flush();
    expect(screen.getByRole("dialog", { name: "Bookmarks" })).toBeTruthy();

    // Switching to Filters must close Bookmarks so only Filters is open.
    fireEvent.click(filtersButton);
    flush();
    await waitFor(() => {
      expect(screen.queryByRole("dialog", { name: "Bookmarks" })).toBeNull();
      expect(screen.getAllByRole("dialog")).toHaveLength(1);
      expect(screen.getByRole("dialog", { name: "Content filters" })).toBeTruthy();
    });

    // Reopening Navigation opens Quick Nav rather than stale Bookmarks, and toggling Navigation closes Bookmarks.
    fireEvent.click(navButton);
    flush();
    const reopenedQuickNav = screen.getByRole("dialog", { name: "Navigation" });
    fireEvent.click(within(reopenedQuickNav).getByRole("button", { name: "Bookmarks" }));
    flush();
    expect(screen.getByRole("dialog", { name: "Bookmarks" })).toBeTruthy();

    fireEvent.click(navButton);
    flush();
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
    });

    // Switching from Quick Nav -> Bookmarks -> Find closes Bookmarks cleanly.
    fireEvent.click(navButton);
    flush();
    fireEvent.click(
      within(screen.getByRole("dialog", { name: "Navigation" })).getByRole("button", {
        name: "Bookmarks",
      }),
    );
    flush();
    expect(screen.getByRole("dialog", { name: "Bookmarks" })).toBeTruthy();

    fireEvent.click(findButton);
    flush();
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(screen.getByRole("searchbox", { name: "Find in session" })).toBeTruthy();
    });
  });

  it("renders a single header bar for embedded Filters and Files trays", async () => {
    render(() => <SessionDockHarness />);

    const filtersButton = await screen.findByRole("button", { name: "Filters" });
    const filesButton = screen.getByRole("button", { name: /Files/ });

    fireEvent.click(filtersButton);
    flush();
    const filtersDialog = screen.getByRole("dialog", { name: "Content filters" });
    expect(within(filtersDialog).getAllByText("Content filters")).toHaveLength(1);
    expect(within(filtersDialog).getByRole("button", { name: "Reset" })).toBeTruthy();

    fireEvent.click(filesButton);
    flush();
    const filesDialog = screen.getByRole("dialog", { name: "File Tracker" });
    expect(within(filesDialog).getAllByText("File Tracker")).toHaveLength(1);
  });
});
