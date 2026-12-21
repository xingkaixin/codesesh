import { useState, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createApiClient } from "../lib/api-client";
import { parseContentDispositionFilename } from "../lib/download";
import { AppToastContext, AppToasts, type AppToastItem } from "./app/AppToasts";
import { ExportMenu } from "./ExportMenu";

function ToastHarness({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<AppToastItem[]>([]);
  return (
    <AppToastContext.Provider
      value={(toast) => {
        setToasts((prev) => [...prev, { ...toast, id: `test-${prev.length + 1}` }]);
      }}
    >
      {children}
      <AppToasts toasts={toasts} />
    </AppToastContext.Provider>
  );
}

describe("parseContentDispositionFilename", () => {
  it("extracts quoted and UTF-8 encoded filenames", () => {
    expect(
      parseContentDispositionFilename(
        'attachment; filename="codesesh-sessions-20260901-100000.csv"',
      ),
    ).toBe("codesesh-sessions-20260901-100000.csv");
    expect(
      parseContentDispositionFilename(
        "attachment; filename*=UTF-8''codesesh-dashboard-20260901.json",
      ),
    ).toBe("codesesh-dashboard-20260901.json");
    expect(parseContentDispositionFilename(null)).toBeNull();
  });
});

describe("createApiClient().exportDataset", () => {
  const originalCreateObjectURL = URL.createObjectURL;
  const originalRevokeObjectURL = URL.revokeObjectURL;

  beforeEach(() => {
    URL.createObjectURL = vi.fn(() => "blob:codesesh-export");
    URL.revokeObjectURL = vi.fn();
  });

  afterEach(() => {
    vi.restoreAllMocks();
    URL.createObjectURL = originalCreateObjectURL;
    URL.revokeObjectURL = originalRevokeObjectURL;
  });

  it("sends Bearer auth headers and active filters, then downloads the blob", async () => {
    const clickedDownloads: string[] = [];
    const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
      this: HTMLAnchorElement,
    ) {
      clickedDownloads.push(this.download);
    });

    const fetchSpy = vi.spyOn(globalThis, "fetch").mockResolvedValue(
      new Response("session_id,total_cost\r\nsess-1,2.5\r\n", {
        status: 200,
        headers: {
          "content-type": "text/csv; charset=utf-8",
          "content-disposition": 'attachment; filename="codesesh-search-20260901.csv"',
        },
      }),
    );

    const client = createApiClient({
      hasCredentials: true,
      authorize(init) {
        const headers = new Headers(init?.headers);
        headers.set("Authorization", "Bearer hub-secret-token");
        return { ...init, headers };
      },
      eventUrl(path: string) {
        return path;
      },
    });

    const result = await client.exportDataset({
      dataset: "search",
      format: "csv",
      query: "refactor",
      sourceNodeId: "worker-a",
      agent: "codex",
      costMin: 1,
      window: { from: Date.UTC(2026, 8, 1), to: Date.UTC(2026, 8, 7), days: 7 },
    });

    expect(result.filename).toBe("codesesh-search-20260901.csv");
    expect(fetchSpy).toHaveBeenCalledTimes(1);
    const [requestUrl, requestInit] = fetchSpy.mock.calls[0]!;
    expect(String(requestUrl)).toContain("/api/export?");
    const url = new URL(String(requestUrl), "http://localhost");
    expect(url.searchParams.get("dataset")).toBe("search");
    expect(url.searchParams.get("format")).toBe("csv");
    expect(url.searchParams.get("q")).toBe("refactor");
    expect(url.searchParams.get("sourceNodeId")).toBe("worker-a");
    expect(url.searchParams.get("agent")).toBe("codex");
    expect(url.searchParams.get("costMin")).toBe("1");
    expect(url.searchParams.get("from")).toBe("2026-09-01T00:00:00.000Z");
    expect(url.searchParams.get("to")).toBe("2026-09-07T00:00:00.000Z");

    const headers = new Headers(requestInit?.headers);
    expect(headers.get("Authorization")).toBe("Bearer hub-secret-token");
    expect(clickSpy).toHaveBeenCalledTimes(1);
    expect(clickedDownloads).toEqual(["codesesh-search-20260901.csv"]);
  });
});

describe("ExportMenu", () => {
  const originalCreateObjectURL = URL.createObjectURL;
  const originalRevokeObjectURL = URL.revokeObjectURL;

  beforeEach(() => {
    URL.createObjectURL = vi.fn(() => "blob:codesesh-export-ui");
    URL.revokeObjectURL = vi.fn();
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
    if (typeof navigator !== "undefined" && "sendBeacon" in navigator) {
      vi.spyOn(navigator, "sendBeacon").mockReturnValue(true);
    }
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
    URL.createObjectURL = originalCreateObjectURL;
    URL.revokeObjectURL = originalRevokeObjectURL;
  });

  it("exports dashboard CSV and displays a status notification", async () => {
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = String(input);
      if (url.startsWith("/api/logs")) {
        return new Response("{}", { status: 200 });
      }
      return new Response("section,key\r\nsummary,totals\r\n", {
        status: 200,
        headers: {
          "content-type": "text/csv; charset=utf-8",
          "content-disposition": 'attachment; filename="codesesh-dashboard-test.csv"',
        },
      });
    });

    render(
      <ToastHarness>
        <ExportMenu
          dataset="dashboard"
          project={{ kind: "git_remote", key: "github.com/acme/repo" }}
          agent="codex"
          sourceNodeId="worker-1"
          window={{ days: 0 }}
        />
      </ToastHarness>,
    );

    fireEvent.click(screen.getByRole("button", { name: "Export" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Export CSV" }));

    await waitFor(() => {
      expect(screen.getByRole("status").textContent).toContain("Exported CSV file.");
    });

    const exportCall = fetchSpy.mock.calls.find(([url]) => String(url).startsWith("/api/export"));
    expect(exportCall).toBeDefined();
    const url = new URL(String(exportCall![0]), "http://localhost");
    expect(url.pathname).toBe("/api/export");
    expect(url.searchParams.get("dataset")).toBe("dashboard");
    expect(url.searchParams.get("format")).toBe("csv");
    expect(url.searchParams.get("projectKind")).toBe("git_remote");
    expect(url.searchParams.get("projectKey")).toBe("github.com/acme/repo");
    expect(url.searchParams.get("agent")).toBe("codex");
    expect(url.searchParams.get("sourceNodeId")).toBe("worker-1");
    expect(url.searchParams.get("days")).toBe("0");
    expect(url.searchParams.get("tz")).toBeTruthy();
  });

  it("exports search JSON with query, filters, and costRange and handles errors", async () => {
    let exportCalls = 0;
    const fetchSpy = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = String(input);
      if (url.startsWith("/api/logs")) {
        return new Response("{}", { status: 200 });
      }
      exportCalls += 1;
      if (exportCalls === 1) {
        return new Response('{"dataset":"search","count":1,"sessions":[]}', {
          status: 200,
          headers: {
            "content-type": "application/json; charset=utf-8",
            "content-disposition": 'attachment; filename="codesesh-search-test.json"',
          },
        });
      }
      return new Response("Unauthorized", { status: 401 });
    });

    render(
      <ToastHarness>
        <ExportMenu
          dataset="search"
          query="needle"
          searchFilters={{
            agent: "claude",
            tag: "bugfix",
            tool: "bash",
            fileKind: "edit",
            costRange: "one_plus",
            sourceNodeId: "worker-2",
          }}
        />
      </ToastHarness>,
    );

    fireEvent.click(screen.getByRole("button", { name: "Export" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Export JSON" }));

    await waitFor(() => {
      expect(screen.getByRole("status").textContent).toContain("Exported JSON file.");
    });

    const firstExportCall = fetchSpy.mock.calls.find(([url]) =>
      String(url).startsWith("/api/export"),
    );
    expect(firstExportCall).toBeDefined();
    const parsed = new URL(String(firstExportCall![0]), "http://localhost");
    expect(parsed.searchParams.get("dataset")).toBe("search");
    expect(parsed.searchParams.get("format")).toBe("json");
    expect(parsed.searchParams.get("q")).toBe("needle");
    expect(parsed.searchParams.get("agent")).toBe("claude");
    expect(parsed.searchParams.get("tag")).toBe("bugfix");
    expect(parsed.searchParams.get("tool")).toBe("bash");
    expect(parsed.searchParams.get("fileKind")).toBe("edit");
    expect(parsed.searchParams.get("costMin")).toBe("1");
    expect(parsed.searchParams.get("sourceNodeId")).toBe("worker-2");

    // Second click triggers 401 -> error status notification
    fireEvent.click(screen.getByRole("button", { name: "Export" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Export JSON" }));

    await waitFor(() => {
      const statuses = screen.getAllByRole("status");
      expect(statuses.some((el) => el.textContent?.includes("Couldn't export JSON file."))).toBe(
        true,
      );
    });
  });
});
