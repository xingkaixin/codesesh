import { afterAll, vi } from "vitest";

afterAll(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();

  if (typeof document !== "undefined") {
    document.body.innerHTML = "";
    document.head.innerHTML = "";
    for (const attribute of Array.from(document.documentElement.attributes)) {
      document.documentElement.removeAttribute(attribute.name);
    }
  }
  if (typeof localStorage !== "undefined") localStorage.clear();
  if (typeof sessionStorage !== "undefined") sessionStorage.clear();
  if (typeof window !== "undefined" && window.location?.pathname !== "/") {
    window.history.replaceState(null, "", "/");
  }
});
