import { render } from "@solidjs/web";
import { preloadRouteChunk } from "./components/app/AppRouteContent.tsx";
import { RenderProfiler } from "./components/RenderProfiler.tsx";
import { fetchConfig, fetchSessionData } from "./lib/api.ts";
import { queryClient } from "./lib/query-client.ts";
import { queryKeys } from "./lib/query-keys.ts";
import { QueryClientProvider } from "./lib/solid-query.tsx";
import { AppRouter } from "./router.tsx";
import { ScanStatusProvider } from "./hooks/useScanStatus.tsx";
import { getLocale } from "./i18n/language.ts";
import { loadLocaleCatalog } from "./i18n/translate.ts";
import "./styles/fonts.css";
import "./index.css";

function parseInitialSessionRoute(
  pathname: string,
): { agent: string; sessionId: string; sourceNodeId?: string } | null {
  const segments = pathname.split("/").filter(Boolean);
  try {
    if (segments.length === 4 && segments[0] === "nodes") {
      return {
        sourceNodeId: decodeURIComponent(segments[1]!),
        agent: decodeURIComponent(segments[2]!).toLowerCase(),
        sessionId: decodeURIComponent(segments[3]!),
      };
    }
    if (segments.length === 2 && segments[0] !== "projects" && segments[0] !== "nodes") {
      return {
        agent: decodeURIComponent(segments[0]!).toLowerCase(),
        sessionId: decodeURIComponent(segments[1]!),
      };
    }
  } catch {
    return null;
  }
  return null;
}

function prefetchInitialData(): void {
  const hasBootstrappedConfig = Boolean(
    document.querySelector('meta[name="codesesh-config"]')?.getAttribute("content"),
  );
  if (!hasBootstrappedConfig) {
    void queryClient.prefetchQuery({
      queryKey: queryKeys.config,
      queryFn: ({ signal }) => fetchConfig({ signal }),
    });
  }
  const route = parseInitialSessionRoute(window.location.pathname);
  if (!route) return;
  const hash = window.location.hash;
  const messageTarget = /^#message-\d+$/.test(hash)
    ? Number(hash.slice("#message-".length))
    : undefined;
  void queryClient.prefetchQuery({
    queryKey: queryKeys.sessionDetail(route.agent, route.sessionId, route.sourceNodeId),
    staleTime: Infinity,
    queryFn: ({ signal }) =>
      fetchSessionData(route.agent, route.sessionId, {
        signal,
        ...(route.sourceNodeId ? { sourceNodeId: route.sourceNodeId } : {}),
        messageLimit: 200,
        ...(messageTarget != null ? { messageTarget } : {}),
      }),
  });
}

function mountApp() {
  const root = document.getElementById("root")!;
  root.replaceChildren();
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <ScanStatusProvider>
          <RenderProfiler id="App">
            <AppRouter />
          </RenderProfiler>
        </ScanStatusProvider>
      </QueryClientProvider>
    ),
    root,
  );
}

// iOS Safari only applies :active press feedback on touch when a touchstart listener exists.
if (typeof document !== "undefined") {
  document.addEventListener("touchstart", () => {}, { passive: true });
}

if (typeof window !== "undefined") {
  preloadRouteChunk(window.location.pathname);
}

const initialLocale = getLocale();
if (initialLocale === "en") {
  mountApp();
} else {
  // Start API fetches in parallel with the locale catalog chunk so non-English cold boots
  // avoid an extra round-trip without flashing untranslated strings before mount.
  if (typeof window !== "undefined") {
    prefetchInitialData();
  }
  void loadLocaleCatalog(initialLocale).finally(mountApp);
}
