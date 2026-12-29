import { cp, mkdir, readdir, rm, writeFile } from "node:fs/promises";
import { basename } from "node:path";

const site = new URL("../apps/www/", import.meta.url);
const outputRoot = new URL(".cloudflare/output/", site);
const output = new URL("v1/", outputRoot);
const worker = new URL("workers/default/", output);
const assets = new URL("assets/", worker);

async function collectDirectoryRoutes(dirUrl, prefix = "") {
  const entries = await readdir(dirUrl, { withFileTypes: true });
  const routes = [];
  for (const entry of entries) {
    if (!entry.isDirectory() || entry.name === "_astro") continue;
    const nextPrefix = `${prefix}/${entry.name}`;
    const childUrl = new URL(`${entry.name}/`, dirUrl);
    const childEntries = await readdir(childUrl);
    if (childEntries.includes("index.html")) routes.push(nextPrefix);
    routes.push(...(await collectDirectoryRoutes(childUrl, nextPrefix)));
  }
  return routes;
}

// Prebuilt output avoids cf's automatic setup installing Wrangler for a static site.
// cf rejects output trees containing multiple format versions.
await rm(outputRoot, { recursive: true, force: true });
await mkdir(worker, { recursive: true });
await cp(new URL("dist/", site), assets, {
  recursive: true,
  filter: (source) => basename(source) !== ".DS_Store",
});
// Workers applies wildcard headers even to 404s, so cache only existing assets.
const fingerprintedAssets = await readdir(new URL("_astro/", assets));
await writeFile(
  new URL("_headers", assets),
  fingerprintedAssets
    .map((name) => `/_astro/${name}\n  Cache-Control: public, max-age=31536000, immutable\n`)
    .join("\n"),
);
// Asset-layer _redirects runs before force-trailing-slash (307), making slash normalization 301.
const directoryRoutes = (await collectDirectoryRoutes(assets)).toSorted();
await writeFile(
  new URL("_redirects", assets),
  directoryRoutes.map((route) => `${route} ${route}/ 301`).join("\n") + "\n",
);
await writeFile(
  new URL("config.json", output),
  JSON.stringify({ buildContext: { isPreview: false } }, null, 2),
);
await writeFile(
  new URL("worker.config.json", worker),
  JSON.stringify(
    {
      name: "codesesh",
      compatibilityDate: "2026-10-05",
      workersDev: false,
      previewUrls: false,
      domains: ["codesesh.xingkaixin.me"],
      assets: {
        htmlHandling: "force-trailing-slash",
        notFoundHandling: "404-page",
      },
    },
    null,
    2,
  ),
);
