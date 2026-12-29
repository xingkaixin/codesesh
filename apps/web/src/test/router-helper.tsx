import type { JSX } from "@solidjs/web";
import {
  createRouter,
  memoryHistory,
  type MemoryHistoryAdapter,
  type RouteDefinition,
} from "@solidjs/router";
import { appRouteChildren } from "../lib/app-routes";

export function createTestRouter(
  initialPath = "/",
  routes: RouteDefinition[] = [
    { path: "/", info: { id: "app-shell" }, children: appRouteChildren },
  ],
): {
  Router: ReturnType<typeof createRouter>;
  history: MemoryHistoryAdapter;
} {
  const history = memoryHistory(initialPath);
  const Router = createRouter({ history, routes });
  return { Router, history };
}

export function MemoryRouter(props: {
  initialPath?: string;
  routes?: RouteDefinition[];
  children: JSX.Element;
}): JSX.Element {
  const { Router } = createTestRouter(props.initialPath ?? "/", props.routes);
  return <Router>{() => props.children}</Router>;
}
