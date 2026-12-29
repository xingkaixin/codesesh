import { Errored, type Accessor } from "solid-js";
import type { JSX } from "@solidjs/web";
import {
  browserHistory,
  createRouter,
  useLocation,
  type RouteDefinition,
  type RouterHistory,
} from "@solidjs/router";
import App from "./App";
import { t } from "./i18n/translate";
import {
  appRouteChildren,
  assertValidPathnameEncoding,
  isRouteErrorResponse,
} from "./lib/app-routes";

export function RouteErrorFallback(props: { error: unknown }): JSX.Element {
  const message = () =>
    isRouteErrorResponse(props.error)
      ? `${props.error.status} ${props.error.statusText}`
      : t("The application route failed to render.");
  return <div role="alert">{message()}</div>;
}

function ValidatedAppShell(): JSX.Element {
  const location = useLocation();
  assertValidPathnameEncoding(location.pathname);
  return <App />;
}

export const appRouterRoutes: RouteDefinition[] = [
  {
    path: "/",
    info: { id: "app-shell" },
    children: appRouteChildren,
  },
];

export function createAppRouter(history?: RouterHistory) {
  return createRouter({
    history: history ?? browserHistory(),
    routes: appRouterRoutes,
  });
}

const defaultRouter = typeof window !== "undefined" ? createAppRouter() : null;

export function AppRouter(props: { router?: ReturnType<typeof createAppRouter> }): JSX.Element {
  const Router = props.router ?? defaultRouter ?? createAppRouter();
  return (
    <Errored
      fallback={(errorAccessor: Accessor<unknown>) => (
        <RouteErrorFallback error={errorAccessor()} />
      )}
    >
      <Router>{() => <ValidatedAppShell />}</Router>
    </Errored>
  );
}
