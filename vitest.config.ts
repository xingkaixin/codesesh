import { statSync } from "node:fs";
import { defineConfig } from "vitest/config";
import { BaseSequencer, type TestSpecification } from "vitest/node";
import { webProjects } from "./apps/web/vitest.config.ts";

class LongestFirst extends BaseSequencer {
  override async sort(files: TestSpecification[]): Promise<TestSpecification[]> {
    const { cache } = this.ctx;
    const ranked = files.map((spec) => {
      let size = 0;
      try {
        size = statSync(spec.moduleId).size;
      } catch {}
      return {
        spec,
        duration: cache.getTestSpecificationResult(spec)?.duration,
        size,
      };
    });
    ranked.sort((a, b) => {
      if (a.duration !== undefined && b.duration !== undefined) return b.duration - a.duration;
      if (a.duration !== b.duration) return a.duration === undefined ? -1 : 1;
      return b.size - a.size;
    });
    return ranked.map(({ spec }) => spec);
  }
}

export default defineConfig({
  test: {
    sequence: { sequencer: LongestFirst },
    ...(process.env.GITHUB_ACTIONS
      ? { reporters: ["dot", "github-actions"], silent: "passed-only" as const }
      : {}),
    projects: [
      "packages/contract",
      "packages/sound",
      ...webProjects,
      {
        test: {
          name: "scripts",
          include: ["scripts/**/*.test.mjs"],
          exclude: ["scripts/rust/**"],
          isolate: false,
        },
      },
    ],
  },
});
