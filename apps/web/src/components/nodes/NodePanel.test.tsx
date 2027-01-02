import { flush } from "solid-js";
import { render, screen, cleanup, fireEvent, within, waitFor } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import * as api from "../../lib/api";
import { createQueryWrapper } from "../../test/query-wrapper";
import { NodeSummary } from "../app/SidebarFooter";
import { NodePanel } from "./NodePanel";
import { SessionSourceDetails } from "./SessionSourceDetails";
import { SourceFilter } from "./SourceFilter";

// oxlint-disable-next-line anti-slop/no-module-mocking -- Drive node status responses over time without a Hub server.
vi.mock("../../lib/api", async (original) => ({
  ...(await original<typeof import("../../lib/api")>()),
  fetchNodes: vi.fn(),
  removeNode: vi.fn(),
}));

const node = {
  id: "worker-one",
  name: "Office worker",
  version: "1.1.1",
  pairedAt: 1,
  lastSeen: Date.now(),
  lastConfirmedAt: null,
  revoked: false,
  incompleteSessions: 0,
  collectionComplete: true,
  queue: { batches: 3, bytes: 1024, oldestAt: 1 },
  error: null,
  agents: {},
  ignoredSources: [] as string[],
};

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.clearAllMocks();
});

describe("NodePanel", () => {
  it("keeps the sidebar count current and excludes revoked Workers", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(node.lastSeen);
    vi.mocked(api.fetchNodes).mockResolvedValue({
      nodes: [
        node,
        { ...node, id: "revoked", revoked: true },
        { ...node, id: "offline", lastSeen: 1 },
      ],
      tasks: [],
      local: null,
      version: "1.1.1",
      minimumWorkerVersion: "1.1.1",
    });
    const { client, Wrapper } = createQueryWrapper();
    client.setQueryData(["config"], { window: {}, hubEnabled: true });
    const { container } = render(() => <NodeSummary onManage={vi.fn()} />, { wrapper: Wrapper });
    await vi.advanceTimersByTimeAsync(10);
    flush();
    expect(screen.getByText("Source nodes 1/2 online")).toBeTruthy();
    expect(container.querySelector("[data-status]")?.getAttribute("data-status")).toBe("degraded");
    await vi.advanceTimersByTimeAsync(65000);
    flush();
    expect(screen.getByText("Source nodes 0/2 online")).toBeTruthy();
    expect(container.querySelector("[data-status]")?.getAttribute("data-status")).toBe("offline");
    vi.mocked(api.fetchNodes).mockRejectedValue(new Error("unreachable"));
    await vi.advanceTimersByTimeAsync(5000);
    flush();
    expect(screen.getByText("Node status unavailable")).toBeTruthy();
    expect(container.querySelector("[data-status]")?.getAttribute("data-status")).toBe("error");
  });

  it("shows degraded status when all nodes are online but one needs attention", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(node.lastSeen);
    vi.mocked(api.fetchNodes).mockResolvedValue({
      nodes: [{ ...node, error: "SOURCE_OR_STORAGE_ERROR" }],
      tasks: [],
      local: null,
      version: "1.1.1",
      minimumWorkerVersion: "1.1.1",
    });
    const { client, Wrapper } = createQueryWrapper();
    client.setQueryData(["config"], { window: {}, hubEnabled: true });
    const { container } = render(() => <NodeSummary onManage={vi.fn()} />, { wrapper: Wrapper });
    await vi.advanceTimersByTimeAsync(10);
    flush();

    expect(screen.getByText("Source nodes 1/1 online")).toBeTruthy();
    expect(screen.getByText("1 need attention")).toBeTruthy();
    expect(container.querySelector("[data-status]")?.getAttribute("data-status")).toBe("degraded");
  });

  it("disables the 5s node clock when Hub mode is off or viewing a local session", () => {
    const intervalSpy = vi.spyOn(window, "setInterval");

    const standalone = createQueryWrapper();
    standalone.client.setQueryData(["config"], { window: {}, hubEnabled: false });
    render(
      () => (
        <SessionSourceDetails
          sourceNodeId="worker-one"
          canResume={false}
          resumeDescriptionId="r1"
        />
      ),
      { wrapper: standalone.Wrapper },
    );
    flush();
    expect(intervalSpy).not.toHaveBeenCalled();

    cleanup();
    intervalSpy.mockClear();

    const hub = createQueryWrapper();
    hub.client.setQueryData(["config"], { window: {}, hubEnabled: true });
    render(
      () => (
        <SessionSourceDetails sourceNodeId="local" canResume={false} resumeDescriptionId="r2" />
      ),
      { wrapper: hub.Wrapper },
    );
    flush();
    expect(intervalSpy).not.toHaveBeenCalled();

    cleanup();
    intervalSpy.mockClear();

    render(
      () => (
        <SessionSourceDetails
          sourceNodeId="worker-one"
          canResume={false}
          resumeDescriptionId="r3"
        />
      ),
      { wrapper: hub.Wrapper },
    );
    flush();
    expect(intervalSpy).toHaveBeenCalledWith(expect.any(Function), 5000);
    intervalSpy.mockRestore();
  });

  it("hides revoked empty nodes from SourceFilter while keeping revoked nodes with history", async () => {
    vi.mocked(api.fetchNodes).mockResolvedValue({
      nodes: [
        { ...node, id: "active-1", name: "MacBook" },
        { ...node, id: "revoked-empty", name: "Ghost", revoked: true, agents: {} },
        {
          ...node,
          id: "revoked-archived",
          name: "Old laptop",
          revoked: true,
          agents: { codex: { sessions: 4, lastActivity: 100 } },
        },
      ],
      tasks: [],
      local: null,
      version: "1.6.1",
      minimumWorkerVersion: "1.1.1",
    });
    const { client, Wrapper } = createQueryWrapper();
    client.setQueryData(["config"], { window: {}, hubEnabled: true });
    render(() => <SourceFilter onChange={vi.fn()} />, { wrapper: Wrapper });

    const select = await screen.findByRole("combobox", { name: "Source node" });
    const labels = within(select)
      .getAllByRole("option")
      .map((option) => option.textContent);
    expect(labels).toEqual(["All sources", "MacBook", "Old laptop"]);
  });

  it("groups revoked nodes separately and removes only revoked empty remote nodes", async () => {
    const activeNode = { ...node, id: "active-1", name: "MacBook" };
    const revokedEmpty = { ...node, id: "revoked-empty", name: "Ghost", revoked: true, agents: {} };
    const revokedArchived = {
      ...node,
      id: "revoked-archived",
      name: "Old laptop",
      revoked: true,
      agents: { codex: { sessions: 2, lastActivity: 100 } },
    };
    vi.mocked(api.fetchNodes).mockResolvedValue({
      nodes: [revokedEmpty, activeNode, revokedArchived],
      tasks: [],
      local: null,
      version: "1.6.1",
      minimumWorkerVersion: "1.1.1",
    });
    vi.mocked(api.removeNode).mockResolvedValue(undefined);

    const { client, Wrapper } = createQueryWrapper();
    client.setQueryData(["config"], { window: {}, hubEnabled: true });
    render(() => <NodePanel onClose={vi.fn()} />, { wrapper: Wrapper });

    // Defaults to selecting the active node rather than the first revoked entry.
    const activeList = await screen.findByRole("list", { name: "Source nodes" });
    const revokedList = screen.getByRole("list", { name: "Revoked" });
    expect(within(activeList).getByRole("button", { name: /MacBook/ })).toBeTruthy();
    expect(within(revokedList).getByRole("button", { name: /Ghost/ })).toBeTruthy();
    expect(within(revokedList).getByRole("button", { name: /Old laptop/ })).toBeTruthy();

    // Revoked node with history cannot be removed.
    fireEvent.click(within(revokedList).getByRole("button", { name: /Old laptop/ }));
    flush();
    fireEvent.click(screen.getByRole("button", { name: "Node options" }));
    flush();
    expect(screen.queryByRole("menuitem", { name: "Remove node" })).toBeNull();

    // Revoked empty node can be removed with confirmation.
    fireEvent.click(within(revokedList).getByRole("button", { name: /Ghost/ }));
    flush();
    fireEvent.click(screen.getByRole("button", { name: "Node options" }));
    flush();
    fireEvent.click(await screen.findByRole("menuitem", { name: "Remove node" }));
    flush();
    fireEvent.click(await screen.findByRole("button", { name: "Confirm remove" }));

    await waitFor(() => {
      expect(api.removeNode).toHaveBeenCalledWith("revoked-empty");
    });
  });

  it("pauses node polling and clock ticks while the tab is hidden", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(node.lastSeen);
    const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    vi.mocked(api.fetchNodes).mockResolvedValue({
      nodes: [node],
      tasks: [],
      local: null,
      version: "1.6.1",
      minimumWorkerVersion: "1.1.1",
    });

    const { client, Wrapper } = createQueryWrapper();
    client.setQueryData(["config"], { window: {}, hubEnabled: true });
    render(() => <NodeSummary onManage={vi.fn()} />, { wrapper: Wrapper });

    await vi.advanceTimersByTimeAsync(20_000);
    flush();
    expect(api.fetchNodes).not.toHaveBeenCalled();

    visibility.mockReturnValue("visible");
    document.dispatchEvent(new Event("visibilitychange"));
    await vi.advanceTimersByTimeAsync(10);
    flush();
    expect(api.fetchNodes).toHaveBeenCalledTimes(1);

    visibility.mockReturnValue("hidden");
    document.dispatchEvent(new Event("visibilitychange"));
    await vi.advanceTimersByTimeAsync(20_000);
    flush();
    expect(api.fetchNodes).toHaveBeenCalledTimes(1);

    visibility.mockRestore();
  });
});
