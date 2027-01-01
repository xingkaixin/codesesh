import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    name: "sound",
    include: ["src/**/*.test.ts"],
    environment: "happy-dom",
    isolate: false,
  },
});
