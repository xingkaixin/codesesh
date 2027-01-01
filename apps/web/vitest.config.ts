import { globSync, readFileSync } from "node:fs";
import path from "node:path";
import solid from "@solidjs/vite-plugin";
import { defineConfig } from "vitest/config";

const WEB_ROOT = import.meta.dirname;
const ISOLATED_RE = /\bvi\.(?:mock|doMock)\(|^\/\/ vitest: isolated\b/m;

// Files that mock modules or opt in with `// vitest: isolated` get a fresh module graph;
// the rest share workers so Vitest evaluates the module graph and happy-dom once per worker.
const isolatedFiles = globSync("src/**/*.test.{ts,tsx}", { cwd: WEB_ROOT })
  .filter((file) => ISOLATED_RE.test(readFileSync(path.join(WEB_ROOT, file), "utf8")))
  .toSorted();

const shared = {
  root: WEB_ROOT,
  plugins: [solid()],
  resolve: {
    alias: {
      "@": path.resolve(WEB_ROOT, "./src"),
    },
  },
  define: {
    __APP_VERSION__: JSON.stringify("0.0.0-test"),
  },
};

export const webProjects = [
  {
    ...shared,
    test: {
      name: "web-isolated",
      passWithNoTests: true,
      include: isolatedFiles,
      environment: "happy-dom",
      isolate: true,
      setupFiles: ["./src/test/happy-dom-setup.ts"],
    },
  },
  {
    ...shared,
    test: {
      name: "web",
      passWithNoTests: true,
      include: ["src/**/*.test.{ts,tsx}"],
      exclude: isolatedFiles,
      environment: "happy-dom",
      isolate: false,
      restoreMocks: true,
      unstubEnvs: true,
      unstubGlobals: true,
      setupFiles: ["./src/test/happy-dom-setup.ts", "./src/test/shared-setup.ts"],
    },
  },
];

export default defineConfig({
  test: {
    projects: webProjects,
  },
});
