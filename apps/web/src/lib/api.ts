export {
  ApiRequestError,
  getSessionDetailMessageOffset,
  setSessionDetailMessageOffset,
} from "./api-client";
export type { DashboardFilters, ProjectSort, SearchRequestOptions } from "./api-client";

import { createApiClient } from "./api-client";
import { createClientTelemetry } from "./client-telemetry";
import { resolveRemoteAccess } from "./remote-access";
import { createSessionUpdateSubscriber } from "./session-updates";

const remoteAccess = resolveRemoteAccess();
export const apiClient = createApiClient(remoteAccess);

export const {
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
} = apiClient;

export const { logClientEvent } = createClientTelemetry(remoteAccess);
export const subscribeSessionUpdates = createSessionUpdateSubscriber(
  remoteAccess,
  resetLiveSnapshotRevision,
);
