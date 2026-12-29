import type { RouteDefinition } from "@solidjs/router";

export const APP_ROUTE_IDS = {
  agent: "agent",
  notFound: "not-found",
  project: "project",
  projects: "projects",
  root: "root",
  session: "session",
  sourceSession: "source-session",
} as const;

export const appRouteChildren: RouteDefinition[] = [
  { path: "/", info: { id: APP_ROUTE_IDS.root } },
  {
    path: "/projects",
    children: [
      { path: "/", info: { id: APP_ROUTE_IDS.projects } },
      { path: "/:projectKind/:projectKey", info: { id: APP_ROUTE_IDS.project } },
    ],
  },
  { path: "/:agentKey", info: { id: APP_ROUTE_IDS.agent } },
  { path: "/:agentKey/:sessionId", info: { id: APP_ROUTE_IDS.session } },
  {
    path: "/nodes/:sourceNodeId/:agentKey/:sessionId",
    info: { id: APP_ROUTE_IDS.sourceSession },
  },
  { path: "*notFound", info: { id: APP_ROUTE_IDS.notFound } },
];

export class RouteHttpError extends Error {
  readonly status: number;
  readonly statusText: string;

  constructor(status: number, statusText: string, message?: string) {
    super(message ?? `${status} ${statusText}`);
    this.status = status;
    this.statusText = statusText;
  }
}

export function isRouteErrorResponse(error: unknown): error is RouteHttpError {
  return error instanceof RouteHttpError;
}

export function assertValidPathnameEncoding(pathname: string): void {
  try {
    decodeURI(pathname);
  } catch {
    throw new RouteHttpError(400, "Bad Request", "Malformed URL");
  }
}

export function assertValidRouteEncoding(request: Request): void {
  assertValidPathnameEncoding(new URL(request.url).pathname);
}
