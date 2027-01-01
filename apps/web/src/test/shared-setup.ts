import { afterAll, vi } from "vitest";

const initialInnerHeight =
  typeof window !== "undefined"
    ? Object.getOwnPropertyDescriptor(window, "innerHeight")
    : undefined;
const initialScrollY =
  typeof window !== "undefined" ? Object.getOwnPropertyDescriptor(window, "scrollY") : undefined;
const initialScrollHeight =
  typeof document !== "undefined"
    ? Object.getOwnPropertyDescriptor(document.documentElement, "scrollHeight")
    : undefined;

function restoreProperty(
  target: Window | HTMLElement,
  key: string,
  descriptor: PropertyDescriptor | undefined,
) {
  if (descriptor) {
    Object.defineProperty(target, key, descriptor);
  } else {
    Reflect.deleteProperty(target, key);
  }
}

afterAll(() => {
  // Unstub before restoring real timers so a global stubbed while fake timers were active
  // cannot restore Sinon's fake timer handle on top of the real global.
  vi.unstubAllGlobals();
  vi.unstubAllEnvs();
  vi.useRealTimers();
  vi.restoreAllMocks();

  if (typeof document !== "undefined") {
    document.body.innerHTML = "";
    document.head.innerHTML = "";
    for (const attribute of Array.from(document.documentElement.attributes)) {
      document.documentElement.removeAttribute(attribute.name);
    }
    restoreProperty(document.documentElement, "scrollHeight", initialScrollHeight);
  }
  if (typeof localStorage !== "undefined") localStorage.clear();
  if (typeof sessionStorage !== "undefined") sessionStorage.clear();
  if (typeof window !== "undefined") {
    restoreProperty(window, "innerHeight", initialInnerHeight);
    restoreProperty(window, "scrollY", initialScrollY);
    if (window.location?.pathname !== "/") {
      window.history.replaceState(null, "", "/");
    }
  }
});
