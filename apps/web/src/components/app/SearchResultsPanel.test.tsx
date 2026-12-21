import { createQueryWrapper } from "../../test/query-wrapper";
import { queryKeys } from "../../lib/query-keys";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { MemoryRouter } from "react-router-dom";
import type { SearchResult, SessionHead } from "@codesesh/contract";
import { SearchResultsPanel } from "./SearchResultsPanel";

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

function makeSession(id: string, overrides: Partial<SessionHead> = {}): SessionHead {
  return {
    reference: { agentName: "codex", sessionId: id },
    title: `Session ${id}`,
    directory: "/workspace",
    time_created: 1,
    stats: {
      message_count: 1,
      total_input_tokens: 0,
      total_output_tokens: 0,
      total_cost: 0,
    },
    ...overrides,
  };
}

function renderPanel(
  state: Parameters<typeof SearchResultsPanel>[0]["state"],
  overrides: Partial<Parameters<typeof SearchResultsPanel>[0]> = {},
) {
  const props = {
    query: "hello",
    state,
    agentNameMap: new Map<string, string>(),
    agents: [],
    projects: [],
    filters: {},
    onChangeFilters: vi.fn(),
    onOpenResult: vi.fn(),
    onRetry: vi.fn(),
    selectedIndex: 0,
    registerResultRef: vi.fn(),
    ...overrides,
  };

  const { client, Wrapper } = createQueryWrapper();

  return {
    ...render(
      <MemoryRouter>
        <SearchResultsPanel {...props} />
      </MemoryRouter>,
      { wrapper: Wrapper },
    ),
    client,
    props,
  };
}

describe("SearchResultsPanel", () => {
  it("renders safe result snippets and opens the selected result", () => {
    const snippet = '<script>alert("x")</script><mark>literal</mark> needle & more';
    const highlightStart = snippet.indexOf("needle");
    const results: SearchResult[] = [
      {
        reference: { agentName: "Codex", sessionId: "s1" },
        session: makeSession("s1", {
          display_title: "Renamed session",
          smart_tags: ["bugfix"],
        }),
        snippet,
        snippetHighlights: [{ start: highlightStart, end: highlightStart + "needle".length }],
        matchType: "title",
      },
      {
        reference: { agentName: "Other", sessionId: "s2" },
        session: makeSession("s2"),
        snippet: "",
        snippetHighlights: [],
        matchType: "file_path",
      },
    ];
    const onOpenResult = vi.fn();
    const registerResultRef = vi.fn();

    const { container } = renderPanel(
      { status: "loaded", results },
      {
        query: "needle",
        agentNameMap: new Map([["codex", "Codex CLI"]]),
        selectedIndex: 1,
        onOpenResult,
        registerResultRef,
      },
    );

    expect(screen.getByText("Codex CLI")).toBeTruthy();
    expect(screen.getByText("Other")).toBeTruthy();
    expect(screen.getByText("Title")).toBeTruthy();
    expect(screen.getByText("File path")).toBeTruthy();
    expect(screen.getByText("Renamed session")).toBeTruthy();
    expect(screen.getAllByText("bugfix").some((element) => element.tagName === "SPAN")).toBe(true);
    expect(screen.getByText("needle").tagName).toBe("MARK");
    expect(Array.from(container.querySelectorAll("mark"), (node) => node.textContent)).toEqual([
      "needle",
    ]);
    expect(container.querySelector("script")).toBeNull();
    expect(container.textContent).toContain(
      '<script>alert("x")</script><mark>literal</mark> needle & more',
    );

    const firstLink = screen.getByText("Renamed session").closest("a");
    const selectedTitle = screen
      .getAllByText("Session s2")
      .find((element) => element.tagName === "H2");
    const selectedLink = selectedTitle?.closest("a");
    expect(firstLink?.getAttribute("href")).toBe("/codex/s1");
    expect(firstLink?.getAttribute("data-selected")).toBeNull();
    expect(selectedLink?.getAttribute("data-selected")).toBe("true");
    fireEvent.click(selectedLink!);
    expect(onOpenResult).toHaveBeenCalledOnce();
    expect(registerResultRef).toHaveBeenCalledWith("codex/s1", expect.any(HTMLAnchorElement));
    expect(registerResultRef).toHaveBeenCalledWith("other/s2", expect.any(HTMLAnchorElement));
  });
});

it("links message matches to their source position", () => {
  renderPanel({
    status: "loaded",
    results: [
      {
        reference: { sourceNodeId: "remote", agentName: "codex", sessionId: "s1" },
        session: makeSession("s1"),
        snippet: "needle",
        snippetHighlights: [],
        matchType: "tool_output",
        messageIndex: 42,
      },
    ],
  });
  expect(
    screen
      .getByRole("heading", { level: 2, name: "Session s1" })
      .closest("a")
      ?.getAttribute("href"),
  ).toBe("/nodes/remote/codex/s1#message-42");
  const preview = screen.getByRole("complementary", { name: "Result preview" });
  expect(
    within(preview)
      .getByRole("link", { name: /Open session/ })
      .getAttribute("href"),
  ).toBe("/nodes/remote/codex/s1#message-42");
});

it("keeps matching session IDs on different sources distinct", () => {
  const results: SearchResult[] = ["local", "worker-one"].map((sourceNodeId) => {
    const reference = { sourceNodeId, agentName: "codex", sessionId: "same" };
    return {
      reference,
      session: makeSession("same", { reference }),
      snippet: "needle",
      snippetHighlights: [],
      matchType: "assistant_reply",
    };
  });
  const { props } = renderPanel({ status: "loaded", results });
  const local = screen.getAllByRole("heading", { level: 2, name: "Session same" })[0]!.closest("a");
  const remote = screen.getByText("Source: worker-one").closest("a");
  expect(local?.getAttribute("href")).toBe("/codex/same");
  expect(remote?.getAttribute("href")).toBe("/nodes/worker-one/codex/same");
  expect(props.registerResultRef).toHaveBeenCalledWith("codex/same", local);
  expect(props.registerResultRef).toHaveBeenCalledWith("@worker-one/codex/same", remote);
});

it("prefers ProjectGroup displayName in result cards and preview", () => {
  const result: SearchResult = {
    reference: { agentName: "codex", sessionId: "s1" },
    session: makeSession("s1", {
      project_identity: {
        kind: "git_remote",
        key: "github.com/xingkaixin/codesesh",
        displayName: "codesesh",
      },
    }),
    snippet: "match",
    snippetHighlights: [],
    matchType: "title",
  };
  renderPanel(
    { status: "loaded", results: [result] },
    {
      projectDisplayNames: new Map([
        ["git_remote:github.com/xingkaixin/codesesh", "codesesh-monorepo"],
      ]),
    },
  );
  expect(screen.getAllByText("codesesh-monorepo")).toHaveLength(2);
});

it("updates preview selection when hovering or focusing another result", () => {
  const results: SearchResult[] = [
    {
      reference: { agentName: "codex", sessionId: "s1" },
      session: makeSession("s1"),
      snippet: "first snippet",
      snippetHighlights: [],
      matchType: "assistant_reply",
    },
    {
      reference: { agentName: "codex", sessionId: "s2" },
      session: makeSession("s2"),
      snippet: "second snippet",
      snippetHighlights: [],
      matchType: "assistant_reply",
    },
  ];
  const onSelectIndex = vi.fn();

  const { rerender, props } = renderPanel(
    { status: "loaded", results },
    { selectedIndex: 0, onSelectIndex },
  );

  const preview = screen.getByRole("complementary", { name: "Result preview" });
  expect(within(preview).getByRole("heading", { level: 3, name: "Session s1" })).toBeTruthy();

  const secondLink = screen.getByRole("heading", { level: 2, name: "Session s2" }).closest("a")!;
  fireEvent.pointerEnter(secondLink, { pointerType: "touch" });
  expect(onSelectIndex).not.toHaveBeenCalled();

  fireEvent.pointerEnter(secondLink, { pointerType: "mouse" });
  expect(onSelectIndex).toHaveBeenLastCalledWith(1);

  const firstLink = screen.getByRole("heading", { level: 2, name: "Session s1" }).closest("a")!;
  fireEvent.focus(firstLink);
  expect(onSelectIndex).toHaveBeenLastCalledWith(0);

  rerender(
    <MemoryRouter>
      <SearchResultsPanel {...props} selectedIndex={1} />
    </MemoryRouter>,
  );
  expect(within(preview).getByRole("heading", { level: 3, name: "Session s2" })).toBeTruthy();
});

it("applies quick filters from empty-state tactile stickers", () => {
  const onChangeFilters = vi.fn();
  renderPanel({ status: "loaded", results: [] }, { query: "", onChangeFilters });

  fireEvent.click(screen.getByRole("button", { name: "File edits" }));
  expect(onChangeFilters).toHaveBeenCalledOnce();
  const updater = onChangeFilters.mock.calls[0]![0] as (
    current: Record<string, unknown>,
  ) => Record<string, unknown>;
  expect(updater({ agent: "codex" })).toEqual({ agent: "codex", fileKind: "edit" });
});

it("keeps rows decluttered by default and supports opt-in multi-select Markdown download", async () => {
  const results: SearchResult[] = [
    {
      reference: { agentName: "codex", sessionId: "s1" },
      session: makeSession("s1", { display_title: "First Session" }),
      snippet: "first snippet",
      snippetHighlights: [],
      matchType: "assistant_reply",
    },
    {
      reference: { agentName: "codex", sessionId: "s2" },
      session: makeSession("s2", { display_title: "Second Session" }),
      snippet: "second snippet",
      snippetHighlights: [],
      matchType: "assistant_reply",
    },
  ];
  const onOpenResult = vi.fn();
  const { client } = renderPanel(
    { status: "loaded", results },
    { query: "auth bug", onOpenResult },
  );

  client.setQueryData(queryKeys.sessionDetail("codex", "s1"), {
    ...results[0]!.session,
    messages: [
      {
        id: "m1",
        role: "user",
        time_created: 1,
        parts: [{ type: "text", text: "First transcript" }],
      },
    ],
  });
  client.setQueryData(queryKeys.sessionDetail("codex", "s2"), {
    ...results[1]!.session,
    messages: [
      {
        id: "m2",
        role: "assistant",
        time_created: 2,
        parts: [{ type: "text", text: "Second transcript" }],
      },
    ],
  });

  // Default view has no row checkboxes, no persistent Select all button, and no bulk toolbar.
  expect(screen.queryAllByRole("checkbox")).toHaveLength(0);
  expect(screen.queryByRole("button", { name: "Select all" })).toBeNull();
  expect(screen.queryByRole("toolbar", { name: "Selected sessions actions" })).toBeNull();

  fireEvent.click(screen.getByRole("button", { name: "Select" }));

  const toolbar = screen.getByRole("toolbar", { name: "Selected sessions actions" });
  expect(within(toolbar).getByText("0 selected")).toBeTruthy();
  expect(
    (within(toolbar).getByRole("button", { name: "Copy as Markdown" }) as HTMLButtonElement)
      .disabled,
  ).toBe(true);
  expect(
    (within(toolbar).getByRole("button", { name: "Download .md" }) as HTMLButtonElement).disabled,
  ).toBe(true);

  const firstCheckbox = screen.getByRole("checkbox", { name: "Select First Session" });
  fireEvent.click(firstCheckbox);
  expect(onOpenResult).not.toHaveBeenCalled();
  expect(within(toolbar).getByText("1 selected")).toBeTruthy();

  fireEvent.click(within(toolbar).getByRole("button", { name: "Select all" }));
  expect(within(toolbar).getByText("2 selected")).toBeTruthy();

  const createdBlobs: Blob[] = [];
  vi.spyOn(navigator, "sendBeacon").mockReturnValue(true);
  vi.spyOn(URL, "createObjectURL").mockImplementation((value) => {
    if (value instanceof Blob) createdBlobs.push(value);
    return "blob:multi-export";
  });
  vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => {});
  let downloadedName: string | null = null;
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
    this: HTMLAnchorElement,
  ) {
    downloadedName = this.download;
  });

  fireEvent.click(within(toolbar).getByRole("button", { name: "Download .md" }));

  await waitFor(() => {
    expect(screen.getByText("2 sessions downloaded as Markdown.")).toBeTruthy();
  });
  expect(downloadedName).toBe("auth-bug-2-sessions.md");
  const exportedText = await createdBlobs[0]?.text();
  expect(exportedText).toContain("# First Session");
  expect(exportedText).toContain("\n\n---\n\n# Second Session");
  expect(exportedText).toContain("First transcript");
  expect(exportedText).toContain("Second transcript");

  fireEvent.click(within(toolbar).getByRole("button", { name: "Clear" }));
  expect(within(toolbar).getByText("0 selected")).toBeTruthy();

  fireEvent.click(within(toolbar).getByRole("button", { name: "Cancel" }));
  expect(screen.queryByRole("toolbar", { name: "Selected sessions actions" })).toBeNull();
  expect(screen.queryAllByRole("checkbox")).toHaveLength(0);
});

it("preserves surviving selections across loading states and prunes removed sessions on loaded", async () => {
  const firstResult: SearchResult = {
    reference: { agentName: "codex", sessionId: "s1" },
    session: makeSession("s1", { display_title: "Session One" }),
    snippet: "one",
    snippetHighlights: [],
    matchType: "title",
  };
  const secondResult: SearchResult = {
    reference: { agentName: "codex", sessionId: "s2" },
    session: makeSession("s2", { display_title: "Session Two" }),
    snippet: "two",
    snippetHighlights: [],
    matchType: "title",
  };

  const { rerender, props } = renderPanel({
    status: "loaded",
    results: [firstResult, secondResult],
  });

  fireEvent.click(screen.getByRole("button", { name: "Select" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Select Session One" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Select Session Two" }));
  expect(screen.getByText("2 selected")).toBeTruthy();

  // Server search transitions through status: "loading" before delivering narrowed results.
  rerender(
    <MemoryRouter>
      <SearchResultsPanel {...props} query="two" state={{ status: "loading" }} />
    </MemoryRouter>,
  );

  // Settled results arrive: Session Two stays selected while Session One is pruned.
  rerender(
    <MemoryRouter>
      <SearchResultsPanel
        {...props}
        query="two"
        state={{ status: "loaded", results: [secondResult] }}
      />
    </MemoryRouter>,
  );

  await waitFor(() => {
    expect(screen.getByText("1 selected")).toBeTruthy();
  });
  const secondCheckbox = screen.getByRole("checkbox", { name: "Select Session Two" });
  expect(secondCheckbox instanceof HTMLInputElement && secondCheckbox.checked).toBe(true);

  // Returning to the original results should not resurrect the pruned Session One selection.
  rerender(
    <MemoryRouter>
      <SearchResultsPanel {...props} query="hello" state={{ status: "loading" }} />
    </MemoryRouter>,
  );
  rerender(
    <MemoryRouter>
      <SearchResultsPanel
        {...props}
        query="hello"
        state={{ status: "loaded", results: [firstResult, secondResult] }}
      />
    </MemoryRouter>,
  );

  expect(screen.getByText("1 selected")).toBeTruthy();
  const firstCheckbox = screen.getByRole("checkbox", { name: "Select Session One" });
  expect(firstCheckbox instanceof HTMLInputElement && firstCheckbox.checked).toBe(false);
});
