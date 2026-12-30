import { CODESESH_OPERATION_ID_HEADER, sessionRoutePath } from "@codesesh/contract";
import type {
  HubNodes,
  OfficialModelListResponse,
  PricingRefreshResponse,
  PricingOverridesResponse,
  RescanHistory,
  AgentInfo,
  ApiProjectGroup,
  ApiProjectPage,
  AppConfig,
  BookmarkRecord,
  BookmarkView,
  DashboardData,
  FileActivityKind,
  ProjectIdentityKind,
  ProjectIdentityRef,
  ScanStatusEvent,
  SearchResult,
  SessionDetail,
  SessionHead,
  SessionListPage,
  SessionMessageMatches,
  SessionReference,
  SmartTag,
  UnmatchedModelsResponse,
  UpsertPricingOverrideRequest,
} from "@codesesh/contract";
import type { RemoteAccess } from "./remote-access";

export interface SearchRequestOptions {
  sourceNodeId?: string;
  agent?: string;
  projectKind?: ProjectIdentityKind;
  projectKey?: string;
  tag?: SmartTag;
  tool?: string;
  fileKind?: FileActivityKind;
  costMin?: number;
  costMax?: number;
  from?: number;
  to?: number;
  days?: number;
}

export interface FetchOptions {
  signal?: AbortSignal;
}

export interface SessionDetailFetchOptions extends FetchOptions {
  sourceNodeId?: string;
  messageCursor?: string;
  messageLimit?: number;
  messageTarget?: number;
  operationId?: string;
}

const sessionDetailOffsets = new WeakMap<SessionDetail, number>();

export function getSessionDetailMessageOffset(detail: SessionDetail): number {
  return sessionDetailOffsets.get(detail) ?? 0;
}

export function setSessionDetailMessageOffset(detail: SessionDetail, offset: number): void {
  if (offset > 0) sessionDetailOffsets.set(detail, offset);
  else sessionDetailOffsets.delete(detail);
}

export type ProjectSort = "latest" | "sessions" | "cost";

export interface ProjectPageOptions extends FetchOptions {
  cursor?: string;
  project?: ProjectIdentityRef;
  sourceNodeId?: string;
  sort?: ProjectSort;
}

export interface SessionFetchProgress {
  onFirstPage?: (sessions: SessionHead[]) => void;
}

export interface DashboardFilters {
  sourceNodeId?: string;
  timeZone?: string;
  project?: { kind: ProjectIdentityKind; key: string };
  agent?: string;
}

const SESSION_PAGE_SIZE = 500;
const SESSION_STALE_RETRY_LIMIT = 2;
const SESSION_PAGE_RETRY_LIMIT = 2;
const SESSION_PAGE_RETRY_BASE_MS = 250;

function isTransientPageError(error: unknown): boolean {
  if (error instanceof DOMException && error.name === "AbortError") return false;
  if (error instanceof ApiRequestError) {
    return (
      error.status === 429 || error.status === 502 || error.status === 503 || error.status === 504
    );
  }
  return error instanceof TypeError;
}

function waitForRetryDelay(ms: number, signal?: AbortSignal): Promise<void> {
  if (signal?.aborted) {
    return Promise.reject(signal.reason ?? new DOMException("Aborted", "AbortError"));
  }
  return new Promise((resolve, reject) => {
    const onAbort = () => {
      clearTimeout(timer);
      reject(signal?.reason ?? new DOMException("Aborted", "AbortError"));
    };
    const timer = setTimeout(() => {
      signal?.removeEventListener("abort", onAbort);
      resolve();
    }, ms);
    signal?.addEventListener("abort", onAbort, { once: true });
  });
}

export class ApiRequestError extends Error {
  constructor(
    message: string,
    readonly status: number,
  ) {
    super(message);
  }
}

function appendTimeWindow(params: URLSearchParams, window?: AppConfig["window"]): void {
  if (window?.from != null) params.set("from", new Date(window.from).toISOString());
  else if (window?.days === 0 && window?.to == null) params.set("days", "0");
  if (window?.to != null) params.set("to", new Date(window.to).toISOString());
}

function buildPricingWindowQuery(from?: number, to?: number, days?: number): string {
  const params = new URLSearchParams();
  if (days === 0) {
    params.set("days", "0");
  } else if (from != null) {
    params.set("from", new Date(from).toISOString());
    if (to != null) params.set("to", new Date(to).toISOString());
  } else {
    if (to != null) params.set("to", new Date(to).toISOString());
    if (days != null) params.set("days", String(days));
  }
  return params.size ? `?${params}` : "";
}

export function createApiClient(access: RemoteAccess) {
  let minPreLiveRevision: number | null = null;
  let liveRevisionFloor: number | null = null;
  let onStaleRevision: (() => void) | null = null;
  let staleScheduled = false;

  function scheduleStaleResync(): void {
    if (staleScheduled) return;
    staleScheduled = true;
    queueMicrotask(() => {
      staleScheduled = false;
      onStaleRevision?.();
    });
  }

  function observeSnapshotRevision(res: Response): void {
    const raw = res.headers?.get("x-codesesh-revision");
    if (!raw) return;
    const rev = Number(raw);
    if (!Number.isFinite(rev)) return;
    if (liveRevisionFloor === null) {
      minPreLiveRevision = minPreLiveRevision === null ? rev : Math.min(minPreLiveRevision, rev);
    } else if (rev < liveRevisionFloor) {
      // Schedule after fetchJson resolves so resync cancels/replaces any stale result.
      scheduleStaleResync();
    }
  }

  function resetLiveSnapshotRevision(): void {
    liveRevisionFloor = null;
    minPreLiveRevision = null;
    onStaleRevision = null;
    staleScheduled = false;
  }

  function reconcileLiveSnapshotRevision(
    serverRevision: number,
    onStale: () => void,
    checkPreLive = true,
  ): () => void {
    liveRevisionFloor = serverRevision;
    onStaleRevision = onStale;
    staleScheduled = false;
    if (checkPreLive && minPreLiveRevision !== null && minPreLiveRevision < serverRevision) {
      scheduleStaleResync();
    }
    minPreLiveRevision = null;
    return () => {
      if (onStaleRevision === onStale) {
        resetLiveSnapshotRevision();
      }
    };
  }

  async function fetchJson<T>(path: string, init?: RequestInit): Promise<T> {
    const res = await fetch(path, access.authorize(init));
    if (!res.ok) {
      const method = init?.method ?? "GET";
      throw new ApiRequestError(
        `${method} ${path} failed: ${res.status} ${res.statusText}`,
        res.status,
      );
    }
    const data = (await res.json()) as T;
    if (!init?.signal?.aborted) {
      observeSnapshotRevision(res);
    }
    return data;
  }

  async function fetchNodes(options?: FetchOptions): Promise<HubNodes> {
    return fetchJson("/api/nodes", options);
  }

  async function fetchRescanHistory(nodeId: string, before?: string): Promise<RescanHistory> {
    const query = before ? `?before=${encodeURIComponent(before)}` : "";
    return fetchJson(`/api/nodes/${encodeURIComponent(nodeId)}/tasks${query}`);
  }

  async function cancelRescan(nodeId: string, taskId: string): Promise<void> {
    await fetchJson(
      `/api/nodes/${encodeURIComponent(nodeId)}/tasks/${encodeURIComponent(taskId)}/cancel`,
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: "{}",
      },
    );
  }

  async function fetchPairingStatus(token: string): Promise<{ nodeId: string | null }> {
    return fetchJson("/api/nodes/pairing-status", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ token }),
    });
  }

  async function createPairingToken(
    nodeId?: string,
    replaceToken?: string,
  ): Promise<{ token: string; expiresInSeconds: number }> {
    return fetchJson(
      nodeId
        ? `/api/nodes/${encodeURIComponent(nodeId)}/replacement-token`
        : "/api/nodes/pairing-token",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(!nodeId && replaceToken ? { replaceToken } : {}),
      },
    );
  }

  async function updateNode(
    nodeId: string,
    action: "revoke" | "name",
    name?: string,
  ): Promise<void> {
    await fetchJson(`/api/nodes/${encodeURIComponent(nodeId)}/${action}`, {
      method: action === "name" ? "PUT" : "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(name == null ? {} : { name }),
    });
  }

  async function removeNode(nodeId: string): Promise<void> {
    await fetchJson(`/api/nodes/${encodeURIComponent(nodeId)}`, {
      method: "DELETE",
    });
  }

  async function setSourceIgnored(nodeId: string, agent: string, ignored: boolean): Promise<void> {
    await fetchJson(
      `/api/nodes/${encodeURIComponent(nodeId)}/sources/${encodeURIComponent(agent)}/ignored`,
      {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ ignored }),
      },
    );
  }

  async function requestRescan(nodeIds: string[], agents: string[] = []): Promise<void> {
    await fetchJson("/api/nodes/rescan", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ nodeIds, agents }),
    });
  }

  async function fetchSourceSessions(
    sourceNodeId?: string,
    cursor?: string,
    signal?: AbortSignal,
  ): Promise<SessionListPage> {
    const params = new URLSearchParams({ days: "0", limit: "50" });
    if (sourceNodeId) params.set("sourceNodeId", sourceNodeId);
    if (cursor) params.set("cursor", cursor);
    return fetchJson(`/api/sessions?${params}`, { signal });
  }

  async function fetchConfig(options?: FetchOptions): Promise<AppConfig> {
    return fetchJson("/api/config", options);
  }

  async function fetchScanStatus(): Promise<ScanStatusEvent> {
    return fetchJson("/api/status");
  }

  async function fetchAgents(
    window?: AppConfig["window"],
    options?: FetchOptions,
  ): Promise<AgentInfo[]> {
    const params = new URLSearchParams();
    appendTimeWindow(params, window);
    return fetchJson(`/api/agents?${params}`, options);
  }

  async function fetchProjects(
    window?: AppConfig["window"],
    options?: ProjectPageOptions,
  ): Promise<ApiProjectPage> {
    const params = new URLSearchParams();
    appendTimeWindow(params, window);
    params.set("limit", options?.project ? "1" : "100");
    if (options?.cursor) params.set("cursor", options.cursor);
    if (options?.sourceNodeId) params.set("sourceNodeId", options.sourceNodeId);
    if (options?.sort && options.sort !== "latest") params.set("sort", options.sort);
    if (options?.project) {
      params.set("projectKind", options.project.kind);
      params.set("projectKey", options.project.key);
    }
    return fetchJson(
      `/api/projects?${params}`,
      options?.signal ? { signal: options.signal } : undefined,
    );
  }

  async function fetchProject(
    window: AppConfig["window"],
    project: ProjectIdentityRef,
    options?: FetchOptions & { sourceNodeId?: string },
  ): Promise<ApiProjectGroup | null> {
    const page = await fetchProjects(window, { ...options, project });
    return page.projects[0] ?? null;
  }

  async function fetchSessions(
    options: {
      agent?: string;
      sourceNodeId?: string;
      projectKind?: ProjectIdentityKind;
      projectKey?: string;
      from?: number;
      to?: number;
      days?: number;
    } = {},
    fetchOptions?: FetchOptions,
    progress?: SessionFetchProgress,
  ): Promise<{ sessions: SessionHead[] }> {
    const baseParams = new URLSearchParams();
    if (options.agent) baseParams.set("agent", options.agent);
    if (options.sourceNodeId) baseParams.set("sourceNodeId", options.sourceNodeId);
    if (options.projectKind) baseParams.set("projectKind", options.projectKind);
    if (options.projectKey) baseParams.set("projectKey", options.projectKey);
    appendTimeWindow(baseParams, options);

    let staleRetries = 0;
    while (true) {
      try {
        const sessions: SessionHead[] = [];
        let cursor: string | undefined;
        do {
          const params = new URLSearchParams(baseParams);
          params.set("limit", String(SESSION_PAGE_SIZE));
          if (cursor) params.set("cursor", cursor);
          const pagePath = `/api/sessions?${params}`;
          let page: SessionListPage;
          let pageAttempt = 0;
          while (true) {
            try {
              page = await fetchJson<SessionListPage>(pagePath, fetchOptions);
              break;
            } catch (pageError) {
              if (
                pageAttempt >= SESSION_PAGE_RETRY_LIMIT ||
                fetchOptions?.signal?.aborted ||
                !isTransientPageError(pageError)
              ) {
                throw pageError;
              }
              pageAttempt += 1;
              await waitForRetryDelay(
                SESSION_PAGE_RETRY_BASE_MS * pageAttempt,
                fetchOptions?.signal,
              );
            }
          }
          sessions.push(...page.sessions);
          if (!cursor) progress?.onFirstPage?.([...sessions]);
          cursor = page.nextCursor;
        } while (cursor);
        return { sessions };
      } catch (error) {
        if (
          !(error instanceof ApiRequestError) ||
          error.status !== 409 ||
          staleRetries >= SESSION_STALE_RETRY_LIMIT
        ) {
          throw error;
        }
        staleRetries += 1;
      }
    }
  }

  async function fetchSessionData(
    agent: string,
    sessionId: string,
    options?: SessionDetailFetchOptions,
  ): Promise<SessionDetail> {
    const path = `/api/sessions${sessionRoutePath({ agentName: agent, sessionId, sourceNodeId: options?.sourceNodeId })}`;
    const fetchOptions: RequestInit | undefined = options
      ? {
          signal: options.signal,
          ...(options.operationId
            ? { headers: { [CODESESH_OPERATION_ID_HEADER]: options.operationId } }
            : {}),
        }
      : undefined;
    const params = new URLSearchParams();
    if (options?.messageCursor) params.set("messageCursor", options.messageCursor);
    if (options?.messageLimit != null) params.set("messageLimit", String(options.messageLimit));
    if (options?.messageTarget != null) params.set("messageTarget", String(options.messageTarget));
    const url = params.size ? `${path}?${params}` : path;
    const res = await fetch(url, access.authorize(fetchOptions));
    if (!res.ok) {
      throw new ApiRequestError(`GET ${url} failed: ${res.status} ${res.statusText}`, res.status);
    }
    const data = (await res.json()) as SessionDetail;
    const rawOffset = res.headers?.get("x-codesesh-message-offset");
    if (rawOffset) {
      const parsedOffset = Number(rawOffset);
      if (Number.isSafeInteger(parsedOffset) && parsedOffset > 0) {
        setSessionDetailMessageOffset(data, parsedOffset);
      }
    }
    if (!fetchOptions?.signal?.aborted) {
      observeSnapshotRevision(res);
    }
    return data;
  }

  async function fetchSessionMatches(
    agent: string,
    sessionId: string,
    query: string,
    options?: FetchOptions & { sourceNodeId?: string },
  ): Promise<SessionMessageMatches> {
    const path = `/api/sessions${sessionRoutePath({ agentName: agent, sessionId, sourceNodeId: options?.sourceNodeId })}/matches`;
    const params = new URLSearchParams({ q: query });
    return fetchJson(`${path}?${params}`, options?.signal ? { signal: options.signal } : undefined);
  }

  async function fetchDashboard(
    window: AppConfig["window"] | undefined,
    filters: DashboardFilters,
    options?: FetchOptions,
  ): Promise<DashboardData> {
    const params = new URLSearchParams();
    if (window?.days === 0) {
      params.set("days", "0");
    } else if (window?.from != null) {
      appendTimeWindow(params, window);
    } else {
      if (window?.to != null) params.set("to", String(window.to));
      if (window?.days != null) params.set("days", String(window.days));
    }
    if (filters.project) {
      params.set("projectKind", filters.project.kind);
      params.set("projectKey", filters.project.key);
    }
    if (filters.agent) params.set("agent", filters.agent);
    if (filters.sourceNodeId) params.set("sourceNodeId", filters.sourceNodeId);
    params.set("timeZone", filters.timeZone ?? Intl.DateTimeFormat().resolvedOptions().timeZone);
    const suffix = params.toString();
    return fetchJson(suffix ? `/api/dashboard?${suffix}` : "/api/dashboard", options);
  }

  async function fetchSearchResults(
    query: string,
    options: SearchRequestOptions = {},
    fetchOptions?: FetchOptions,
  ): Promise<{ results: SearchResult[] }> {
    const params = new URLSearchParams();
    params.set("q", query);
    if (options.agent) params.set("agent", options.agent);
    if (options.sourceNodeId) params.set("sourceNodeId", options.sourceNodeId);
    if (options.projectKind) params.set("projectKind", options.projectKind);
    if (options.projectKey) params.set("projectKey", options.projectKey);
    if (options.tag) params.set("tag", options.tag);
    if (options.tool) params.set("tool", options.tool);
    if (options.fileKind) params.set("fileActivity", options.fileKind);
    if (options.costMin != null) params.set("costMin", String(options.costMin));
    if (options.costMax != null) params.set("costMax", String(options.costMax));
    if (options.from != null) {
      params.set("from", new Date(options.from).toISOString());
    } else if (options.days === 0 && options.to == null) {
      // /api/search falls back to server default_from when `from` is omitted.
      params.set("from", new Date(0).toISOString());
    }
    if (options.to != null) params.set("to", new Date(options.to).toISOString());
    return fetchJson(`/api/search?${params}`, fetchOptions);
  }

  async function fetchBookmarks(options?: FetchOptions): Promise<{ bookmarks: BookmarkView[] }> {
    return fetchJson("/api/bookmarks", options);
  }

  async function upsertBookmark(
    reference: SessionReference,
  ): Promise<{ bookmark: BookmarkRecord }> {
    return fetchJson("/api/bookmarks", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ reference }),
    });
  }

  async function importBookmarks(
    bookmarks: BookmarkRecord[],
  ): Promise<{ bookmarks: BookmarkView[] }> {
    return fetchJson("/api/bookmarks/import", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(bookmarks),
    });
  }

  async function deleteBookmark(reference: SessionReference): Promise<void> {
    await fetchJson(`/api/bookmarks${sessionRoutePath(reference)}`, { method: "DELETE" });
  }

  async function upsertSessionAlias(
    agentKey: string,
    sessionId: string,
    alias: string,
    sourceNodeId?: string,
  ): Promise<void> {
    await fetchJson(
      `/api/session-aliases${sessionRoutePath({ agentName: agentKey, sessionId, sourceNodeId })}`,
      {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ alias }),
      },
    );
  }

  async function deleteSessionAlias(
    agentKey: string,
    sessionId: string,
    sourceNodeId?: string,
  ): Promise<void> {
    await fetchJson(
      `/api/session-aliases${sessionRoutePath({ agentName: agentKey, sessionId, sourceNodeId })}`,
      {
        method: "DELETE",
      },
    );
  }

  async function refreshModelPricing(): Promise<PricingRefreshResponse> {
    return fetchJson("/api/pricing/refresh", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
    });
  }

  async function fetchPricingOverrides(): Promise<PricingOverridesResponse> {
    return fetchJson("/api/pricing/overrides");
  }

  async function fetchUnmatchedModels(
    from?: number,
    to?: number,
    days?: number,
  ): Promise<UnmatchedModelsResponse> {
    return fetchJson(`/api/pricing/unmatched${buildPricingWindowQuery(from, to, days)}`);
  }

  async function fetchOfficialPricingModels(
    q?: string,
    limit?: number,
  ): Promise<OfficialModelListResponse> {
    const params = new URLSearchParams();
    if (q) params.set("q", q);
    if (limit != null) params.set("limit", String(limit));
    const suffix = params.size ? `?${params}` : "";
    return fetchJson(`/api/pricing/models${suffix}`);
  }

  async function savePricingOverride(
    request: UpsertPricingOverrideRequest,
  ): Promise<PricingOverridesResponse> {
    return fetchJson("/api/pricing/overrides", {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(request),
    });
  }

  async function acknowledgeOfficialPricing(model: string): Promise<PricingOverridesResponse> {
    return fetchJson("/api/pricing/overrides/acknowledge", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ model }),
    });
  }

  async function deletePricingOverride(model: string): Promise<PricingOverridesResponse> {
    return fetchJson("/api/pricing/overrides/delete", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ model }),
    });
  }

  return Object.freeze({
    fetchNodes,
    fetchRescanHistory,
    cancelRescan,
    createPairingToken,
    fetchPairingStatus,
    updateNode,
    removeNode,
    setSourceIgnored,
    requestRescan,
    fetchSourceSessions,
    fetchConfig,
    fetchScanStatus,
    fetchAgents,
    fetchProjects,
    fetchProject,
    fetchSessions,
    fetchSessionData,
    fetchSessionMatches,
    fetchDashboard,
    fetchSearchResults,
    fetchBookmarks,
    upsertBookmark,
    importBookmarks,
    deleteBookmark,
    upsertSessionAlias,
    deleteSessionAlias,
    fetchPricingOverrides,
    refreshModelPricing,
    fetchUnmatchedModels,
    fetchOfficialPricingModels,
    savePricingOverride,
    acknowledgeOfficialPricing,
    deletePricingOverride,
    reconcileLiveSnapshotRevision,
    resetLiveSnapshotRevision,
  });
}

export type ApiClient = ReturnType<typeof createApiClient>;
