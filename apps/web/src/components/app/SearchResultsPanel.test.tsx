import { createSignal, flush } from "solid-js";
import { cleanup, fireEvent, render, screen, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { SearchResult, SessionHead } from "@codesesh/contract";
import { createQueryWrapper } from "../../test/query-wrapper";
import { MemoryRouter } from "../../test/router-helper";
import { SearchResultsPanel } from "./SearchResultsPanel";

afterEach(cleanup);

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
  const initialProps: Parameters<typeof SearchResultsPanel>[0] = {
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
  const [panelProps, setPanelProps] = createSignal(initialProps);
  const { Wrapper } = createQueryWrapper();

  const view = render(() => (
    <Wrapper>
      <MemoryRouter>
        <SearchResultsPanel
          query={panelProps().query}
          state={panelProps().state}
          agentNameMap={panelProps().agentNameMap}
          agents={panelProps().agents}
          projects={panelProps().projects}
          projectDisplayNames={panelProps().projectDisplayNames}
          filters={panelProps().filters}
          filtersOpen={panelProps().filtersOpen}
          filtersId={panelProps().filtersId}
          onChangeFilters={panelProps().onChangeFilters}
          onOpenResult={panelProps().onOpenResult}
          onRetry={panelProps().onRetry}
          selectedIndex={panelProps().selectedIndex}
          selectionStore={panelProps().selectionStore}
          onSelectIndex={panelProps().onSelectIndex}
          scrollResultIntoView={panelProps().scrollResultIntoView}
          registerResultRef={panelProps().registerResultRef}
          singleKeyShortcutsEnabled={panelProps().singleKeyShortcutsEnabled}
        />
      </MemoryRouter>
    </Wrapper>
  ));

  return {
    ...view,
    props: initialProps,
    update(nextOverrides: Partial<Parameters<typeof SearchResultsPanel>[0]>) {
      setPanelProps((current) => ({ ...current, ...nextOverrides }));
      flush();
    },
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
    flush();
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

  const { update } = renderPanel(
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

  update({ selectedIndex: 1 });
  expect(within(preview).getByRole("heading", { level: 3, name: "Session s2" })).toBeTruthy();
});

it("applies quick filters from empty-state tactile stickers", () => {
  const onChangeFilters = vi.fn();
  renderPanel({ status: "loaded", results: [] }, { query: "", onChangeFilters });

  fireEvent.click(screen.getByRole("button", { name: "File edits" }));
  flush();
  expect(onChangeFilters).toHaveBeenCalledOnce();
  const updater = onChangeFilters.mock.calls[0]![0] as (
    current: Record<string, unknown>,
  ) => Record<string, unknown>;
  expect(updater({ agent: "codex" })).toEqual({ agent: "codex", fileKind: "edit" });
});
