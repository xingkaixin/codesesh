import { render } from "@solidjs/web";
import { preloadRouteChunk } from "./components/app/AppRouteContent.tsx";
import { RenderProfiler } from "./components/RenderProfiler.tsx";
import { queryClient } from "./lib/query-client.ts";
import { QueryClientProvider } from "./lib/solid-query.tsx";
import { AppRouter } from "./router.tsx";
import { ScanStatusProvider } from "./hooks/useScanStatus.tsx";
import { getLocale } from "./i18n/language.ts";
import { loadLocaleCatalog } from "./i18n/translate.ts";
import "./styles/fonts.css";
import "./index.css";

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
  void loadLocaleCatalog(initialLocale).finally(mountApp);
}
