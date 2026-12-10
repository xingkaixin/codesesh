import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { RouterProvider, createMemoryRouter, useLocation } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  createSessionIdentity,
  type AgentInfo,
  type BookmarkView,
  type SearchResult,
  type SessionHead,
} from "@codesesh/contract";
import { createAgentCatalog } from "../../lib/agents";
import { CommandPalette, type CommandPaletteProps } from "./CommandPalette";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const AGENTS: AgentInfo[] = [
  {
    name: "claudecode",
    displayName: "Claude Code",
    count: 2,
    resumeCommandPrefix: "claude --resume",
  },
  {
    name: "codex",
    displayName: "Codex",
    count: 1,
    resumeCommandPrefix: null,
  },
];

const AGENT_CATALOG = createAgentCatalog(AGENTS);

function makeSession(
  id: string,
  agentName: string,
  overrides: Partial<SessionHead> = {},
): SessionHead {
  return {
    ...createSessionIdentity({ agentName, sessionId: id }),
    title: `Session ${id}`,
    directory: `/workspace/${id}`,
    time_created: Date.now() - 60_000,
    time_updated: Date.now() - 30_000,
    stats: {
      message_count: 12,
      total_input_tokens: 1_200,
      total_output_tokens: 800,
      total_cost: 0.42,
    },
    project_identity: {
      kind: "path",
      key: `/workspace/${id}`,
      displayName: `proj-${id}`,
    },
    ...overrides,
  };
}

function makeSearchResult(
  id: string,
  agentName: string,
  overrides: Partial<SearchResult> = {},
  sessionOverrides: Partial<SessionHead> = {},
): SearchResult {
  const session = makeSession(id, agentName, sessionOverrides);
  return {
    reference: session.reference,
    session,
    snippet: `Matched snippet for ${id}`,
    snippetHighlights: [{ start: 0, end: 7 }],
    matchType: "assistant_reply",
    ...overrides,
  };
}

interface HarnessOptions extends Partial<CommandPaletteProps> {
  initialOpen?: boolean;
}

function renderPalette(options: HarnessOptions = {}) {
  const onOpenFullSearch = options.onOpenFullSearch ?? vi.fn();
  const onCloseSpy = options.onClose ?? vi.fn();

  function Harness() {
    const location = useLocation();
    const [open, setOpen] = useState(options.initialOpen ?? true);

    return (
      <div>
        <span data-testid="location-url">
          {location.pathname}
          {location.search}
          {location.hash}
        </span>
        <span data-testid="location-state">{JSON.stringify(location.state ?? null)}</span>
        <button type="button" onClick={() => setOpen(true)}>
          Trigger Palette
        </button>
        <CommandPalette
          open={open}
          onClose={() => {
            onCloseSpy();
            setOpen(false);
          }}
          onOpenFullSearch={onOpenFullSearch}
          agentCatalog={options.agentCatalog ?? AGENT_CATALOG}
          projectDisplayNames={options.projectDisplayNames}
          recentSessions={options.recentSessions ?? []}
          bookmarkedSessions={options.bookmarkedSessions ?? []}
          timeWindow={options.timeWindow ?? null}
        />
      </div>
    );
  }

  const router = createMemoryRouter([{ path: "*", Component: Harness }], {
    initialEntries: ["/"],
  });

  return {
    ...render(<RouterProvider router={router} />),
    onOpenFullSearch,
    onClose: onCloseSpy,
  };
}

describe("CommandPalette", () => {
  it("runs debounced instant search without Enter and aborts in-flight requests on new input", async () => {
    vi.useFakeTimers();
    const signals: Array<{ query: string; signal?: AbortSignal }> = [];
    const pendingFirst: { resolve: ((res: Response) => void) | null } = { resolve: null };
    const secondResult = makeSearchResult("s2", "claudecode", {
      snippet: "debounce needle match",
      snippetHighlights: [{ start: 9, end: 15 }],
      matchType: "user_message",
      messageIndex: 4,
    });

    vi.stubGlobal("fetch", (input: RequestInfo | URL, init?: RequestInit) => {
      const url = new URL(String(input), "http://localhost");
      const q = url.searchParams.get("q") ?? "";
      signals.push({ query: q, signal: init?.signal ?? undefined });

      if (q === "nee") {
        return new Promise<Response>((resolve) => {
          pendingFirst.resolve = resolve;
        });
      }
      return Promise.resolve(Response.json({ results: [secondResult] }));
    });

    const recent = [makeSearchResult("recent-1", "codex", { matchType: "recent", snippet: "" })];
    renderPalette({ recentSessions: recent });

    const input = screen.getByRole("combobox", { name: "Search Sessions" });
    fireEvent.change(input, { target: { value: "nee" } });

    // Before the 150ms debounce fires, no search request should be issued.
    await act(async () => {
      vi.advanceTimersByTime(100);
    });
    expect(signals).toHaveLength(0);

    // At 150ms, the first request starts in-flight.
    await act(async () => {
      vi.advanceTimersByTime(60);
    });
    expect(signals).toHaveLength(1);
    expect(signals[0]!.query).toBe("nee");
    expect(signals[0]!.signal?.aborted).toBe(false);

    // New input cancels the in-flight request via AbortController.
    fireEvent.change(input, { target: { value: "needle" } });
    expect(signals[0]!.signal?.aborted).toBe(true);

    // Resolve the aborted first response late; it must not overwrite results.
    pendingFirst.resolve?.(
      Response.json({
        results: [makeSearchResult("stale", "codex", { snippet: "stale result" })],
      }),
    );

    // After 150ms, the second request completes and renders live without pressing Enter.
    await act(async () => {
      await vi.advanceTimersByTimeAsync(160);
    });

    expect(signals).toHaveLength(2);
    expect(signals[1]!.query).toBe("needle");
    expect(screen.queryByText("Session stale")).toBeNull();
    expect(screen.getAllByText("Session s2").length).toBeGreaterThan(0);

    const preview = screen.getByRole("complementary", { name: "Result preview" });
    expect(within(preview).getByText("needle").tagName).toBe("MARK");
  });

  it("shows recent sessions, bookmarks, and quick navigation when input is empty", async () => {
    const fetchedRecent = makeSearchResult("fetched-1", "claudecode", {
      matchType: "recent",
      snippet: "",
    });
    const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
      const url = new URL(String(input), "http://localhost");
      if (url.pathname === "/api/search" && url.searchParams.get("q") === "") {
        return Response.json({ results: [fetchedRecent] });
      }
      return Response.json({ results: [] });
    });
    vi.stubGlobal("fetch", fetchMock);

    const bookmarkedSession = makeSession("bm-1", "codex", { title: "Pinned Debug Session" });
    const bookmarks: BookmarkView[] = [
      {
        reference: bookmarkedSession.reference,
        bookmarkedAt: Date.now(),
        availability: "available",
        session: bookmarkedSession,
      },
    ];

    renderPalette({ recentSessions: [], bookmarkedSessions: bookmarks });

    await screen.findByRole("option", { name: /Session fetched-1/ });
    expect(fetchMock).toHaveBeenCalledOnce();
    expect(screen.getByRole("option", { name: /Pinned Debug Session/ })).toBeTruthy();
    expect(screen.getByRole("option", { name: /Dashboard/ })).toBeTruthy();
    expect(screen.getByRole("option", { name: /All projects/ })).toBeTruthy();
    expect(screen.getByRole("option", { name: /Open full search/ })).toBeTruthy();
  });

  it("navigates with arrow keys and Ctrl+N/Ctrl+P and opens the selected session anchor on Enter", async () => {
    const first = makeSearchResult("s1", "claudecode", {
      snippet: "alpha match",
      snippetHighlights: [{ start: 0, end: 5 }],
      messageIndex: 2,
    });
    const second = makeSearchResult("s2", "codex", {
      snippet: "beta match",
      snippetHighlights: [{ start: 0, end: 4 }],
      messageIndex: 9,
    });

    vi.stubGlobal("fetch", async () => Response.json({ results: [first, second] }));

    const { onClose } = renderPalette({
      recentSessions: [makeSearchResult("r1", "codex", { matchType: "recent", snippet: "" })],
    });

    const input = screen.getByRole("combobox", { name: "Search Sessions" });
    fireEvent.change(input, { target: { value: "match" } });

    await screen.findByRole("option", { name: /Session s2/ });

    const options = screen.getAllByRole("option");
    expect(options[0]?.getAttribute("aria-selected")).toBe("true");

    // ArrowDown moves to second result and updates the live preview pane.
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(options[1]?.getAttribute("aria-selected")).toBe("true");
    const preview = screen.getByRole("complementary", { name: "Result preview" });
    expect(within(preview).getByRole("heading", { level: 3, name: "Session s2" })).toBeTruthy();

    // Ctrl+P moves back up, Ctrl+N moves down again.
    fireEvent.keyDown(input, { key: "p", ctrlKey: true });
    expect(options[0]?.getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(input, { key: "n", ctrlKey: true });
    expect(options[1]?.getAttribute("aria-selected")).toBe("true");

    // Enter opens the selected session at its matched message anchor and closes the palette.
    fireEvent.keyDown(input, { key: "Enter" });
    expect(onClose).toHaveBeenCalledOnce();
    expect(screen.getByTestId("location-url").textContent).toBe("/codex/s2#message-9");
    expect(screen.getByTestId("location-state").textContent).toBe(
      JSON.stringify({ searchQuery: "match" }),
    );
  });

  it("escalates to full-page search on Shift+Enter and via the Open full search button", async () => {
    const recent = [makeSearchResult("r1", "claudecode", { matchType: "recent", snippet: "" })];
    const { onOpenFullSearch, onClose } = renderPalette({ recentSessions: recent });

    const input = screen.getByRole("combobox", { name: "Search Sessions" });
    fireEvent.change(input, { target: { value: "migration error" } });
    fireEvent.keyDown(input, { key: "Enter", shiftKey: true });

    expect(onClose).toHaveBeenCalledOnce();
    expect(onOpenFullSearch).toHaveBeenCalledWith("migration error");

    // Reopen via trigger and test 1-click button escalation.
    fireEvent.click(screen.getByRole("button", { name: "Trigger Palette" }));
    const reopenedInput = await screen.findByRole("combobox", { name: "Search Sessions" });
    fireEvent.change(reopenedInput, { target: { value: "cost filter" } });
    fireEvent.click(screen.getByRole("button", { name: /Open full search/ }));

    expect(onOpenFullSearch).toHaveBeenLastCalledWith("cost filter");
  });

  it("closes on Esc and restores focus cleanly to the trigger", async () => {
    const recent = [makeSearchResult("r1", "claudecode", { matchType: "recent", snippet: "" })];
    const { onClose } = renderPalette({ initialOpen: false, recentSessions: recent });

    const trigger = screen.getByRole("button", { name: "Trigger Palette" });
    trigger.focus();
    fireEvent.click(trigger);

    const input = await screen.findByRole("combobox", { name: "Search Sessions" });
    await waitFor(() => {
      expect(document.activeElement).toBe(input);
    });

    fireEvent.keyDown(input, { key: "Escape" });

    await waitFor(() => {
      expect(onClose).toHaveBeenCalledOnce();
      expect(screen.queryByRole("combobox", { name: "Search Sessions" })).toBeNull();
      expect(document.activeElement).toBe(trigger);
    });
  });

  it("copies the resume command from the preview pane when supported and hides it otherwise", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    const resumable = makeSearchResult(
      "claude-1",
      "claudecode",
      { matchType: "recent", snippet: "" },
      {
        directory: "/repo/app",
        stats: {
          message_count: 8,
          total_input_tokens: 500,
          total_output_tokens: 200,
          total_cost: 1.25,
        },
      },
    );
    const nonResumable = makeSearchResult("codex-1", "codex", {
      matchType: "recent",
      snippet: "",
    });

    renderPalette({ recentSessions: [resumable, nonResumable] });

    const preview = screen.getByRole("complementary", { name: "Result preview" });
    expect(within(preview).getByText(/8 messages/)).toBeTruthy();
    expect(within(preview).getByText(/\$1\.25/)).toBeTruthy();
    expect(within(preview).getByText("Claude Code")).toBeTruthy();
    expect(within(preview).getByText("proj-claude-1")).toBeTruthy();

    const copyButton = within(preview).getByRole("button", { name: /Copy resume command/ });
    fireEvent.click(copyButton);

    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith("cd '/repo/app' && claude --resume 'claude-1'");
      expect(within(preview).getByText("Copied")).toBeTruthy();
    });

    // Move selection to the agent without resumeCommandPrefix; button should not render.
    const input = screen.getByRole("combobox", { name: "Search Sessions" });
    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(
      within(preview).getByRole("heading", { level: 3, name: "Session codex-1" }),
    ).toBeTruthy();
    expect(within(preview).queryByRole("button", { name: /Copy resume command/ })).toBeNull();
  });
});
