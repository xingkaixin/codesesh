import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { defineConfig, devices, type PlaywrightTestConfig } from "playwright/test";

const FIXTURE_PROJECT_DIR_TOKEN = "__E2E_PROJECT_DIR__";
const E2E_HOME_ENV = "CODESESH_PLAYWRIGHT_HOME";
const E2E_STARTUP_URL_ENV = "CODESESH_E2E_STARTUP_URL_PATH";
const target = process.env.CODESESH_E2E_TARGET ?? "all";
const includeWeb = target !== "www";
const includeWww = target !== "web";
const port = Number(process.env.CODESESH_E2E_PORT ?? 4387);
const wwwPort = Number(process.env.CODESESH_WWW_E2E_PORT ?? 4388);
// Reuse the preinstalled Google Chrome on GitHub Ubuntu runners to avoid installing Chromium per shard.
const ciChromeChannel =
  process.env.CI && process.platform === "linux" && existsSync("/opt/google/chrome/chrome")
    ? "chrome"
    : undefined;

let e2eHome = "";
let fixtureRoot = "";
let startupUrlPath = "";
let fixtureSessionPath = "";

if (includeWeb) {
  const inheritedE2eHome = process.env[E2E_HOME_ENV];
  e2eHome = inheritedE2eHome ?? mkdtempSync(join(tmpdir(), "codesesh-e2e-home-"));
  const fixtureTemplateRoot = resolve("tests/e2e/fixtures");
  fixtureRoot = join(e2eHome, "fixtures");
  const e2eProjectDir = join(e2eHome, "codesesh-e2e");
  startupUrlPath = join(e2eHome, "startup-url.txt");
  fixtureSessionPath = join(fixtureRoot, "claude/projects/codesesh-e2e/e2e-dashboard.jsonl");
  const codexFixtureSessionPath = join(
    fixtureRoot,
    "codex/sessions/2026/04/20/rollout-2026-04-20T10-05-00-019daaaa-bbbb-7bbb-8bbb-bbbbbbbbbbbb.jsonl",
  );

  if (!inheritedE2eHome) {
    process.env[E2E_HOME_ENV] = e2eHome;
    cpSync(fixtureTemplateRoot, fixtureRoot, { recursive: true });
    process.once("exit", () => rmSync(e2eHome, { recursive: true, force: true }));

    mkdirSync(e2eProjectDir, { recursive: true });
    for (const tokenizedFixturePath of [fixtureSessionPath, codexFixtureSessionPath]) {
      const fixtureSessionTemplate = readFileSync(tokenizedFixturePath, "utf8");
      if (!fixtureSessionTemplate.includes(FIXTURE_PROJECT_DIR_TOKEN)) {
        throw new Error(`E2E fixture is missing ${FIXTURE_PROJECT_DIR_TOKEN}`);
      }
      writeFileSync(
        tokenizedFixturePath,
        fixtureSessionTemplate.replaceAll(FIXTURE_PROJECT_DIR_TOKEN, e2eProjectDir),
      );
    }
  }
  process.env[E2E_STARTUP_URL_ENV] = startupUrlPath;
}

const webServer: NonNullable<PlaywrightTestConfig["webServer"]> = [
  ...(includeWeb
    ? [
        {
          command: `node tests/e2e/start-cli-server.mjs --port ${port} --agent claudecode,codex --days 0 --noOpen --cache false`,
          url: `http://127.0.0.1:${port}`,
          reuseExistingServer: false,
          timeout: 300_000,
          // The default SIGKILL skips the CLI's removal of its `--cache false` temporary database.
          gracefulShutdown: { signal: "SIGTERM" as const, timeout: 10_000 },
          env: {
            HOME: e2eHome,
            USERPROFILE: e2eHome,
            XDG_DATA_HOME: join(e2eHome, ".local", "share"),
            XDG_CONFIG_HOME: join(e2eHome, ".config"),
            APPDATA: join(e2eHome, "AppData", "Roaming"),
            LOCALAPPDATA: join(e2eHome, "AppData", "Local"),
            CODESESH_STATE_STORE: "memory",
            CODESESH_STATE_DIR: join(e2eHome, "state"),
            CODESESH_E2E_STARTUP_URL_PATH: startupUrlPath,
            CLAUDE_CONFIG_DIR: join(fixtureRoot, "claude"),
            CODEX_HOME: join(fixtureRoot, "codex"),
            KIMI_SHARE_DIR: join(e2eHome, ".kimi"),
            CURSOR_DATA_PATH: join(e2eHome, "cursor"),
          },
        },
      ]
    : []),
  ...(includeWww
    ? [
        {
          command:
            process.env.CI && existsSync(resolve("apps/www/dist/index.html"))
              ? `pnpm --filter @codesesh/www preview --host 127.0.0.1 --port ${wwwPort}`
              : `pnpm --filter @codesesh/www dev --host 127.0.0.1 --port ${wwwPort}`,
          url: `http://127.0.0.1:${wwwPort}`,
          reuseExistingServer: false,
          timeout: 60_000,
          env: {
            ASTRO_DEV_BACKGROUND: "0",
            ASTRO_PREVIEW_BACKGROUND: "0",
          },
        },
      ]
    : []),
];

const projects = [
  ...(includeWeb
    ? [
        {
          name: "web-chromium",
          testIgnore: "www.spec.ts",
          metadata: { fixtureSessionPath },
          use: {
            ...devices["Desktop Chrome"],
            ...(ciChromeChannel ? { channel: ciChromeChannel } : {}),
            baseURL: `http://127.0.0.1:${port}`,
          },
        },
      ]
    : []),
  ...(includeWww
    ? [
        {
          name: "www-chromium",
          testMatch: "www.spec.ts",
          use: {
            ...devices["Desktop Chrome"],
            ...(ciChromeChannel ? { channel: ciChromeChannel } : {}),
            baseURL: `http://127.0.0.1:${wwwPort}`,
          },
        },
      ]
    : []),
];

export default defineConfig({
  testDir: "./tests/e2e",
  fullyParallel: false,
  timeout: 30_000,
  workers: 1,
  expect: {
    timeout: 10_000,
  },
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI
    ? [["github"], ["list"], ["html", { outputFolder: "playwright-report", open: "never" }]]
    : [["list"]],
  use: {
    screenshot: "only-on-failure",
    trace: "retain-on-failure",
  },
  webServer,
  projects,
});
