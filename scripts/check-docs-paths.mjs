/**
 * Verifies that repository paths quoted in documentation still exist.
 *
 * Docs drifted silently once code moved: `discovery/cache.ts` was deleted while
 * two documents still called it the stable entry point. This checks paths in
 * inline code and fenced command or structure blocks. Prose and external
 * references are left alone.
 */
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const ROOT_CHECKED_DOCUMENTS = [
  "AGENTS.md",
  "CONTEXT.md",
  "README.md",
  "README_CN.md",
  "crates/codesesh-cli/README.md",
  "packages/contract/README.md",
  "tools/oxlint/anti-slop/POLICY.md",
];

function listMarkdownFiles(root, base = root) {
  if (!existsSync(root)) return [];
  const files = [];
  for (const entry of readdirSync(root, { withFileTypes: true })) {
    const fullPath = join(root, entry.name);
    if (entry.isDirectory()) {
      files.push(...listMarkdownFiles(fullPath, base));
    } else if (entry.name.endsWith(".md")) {
      files.push(relative(base, fullPath).replaceAll("\\", "/"));
    }
  }
  return files.toSorted();
}

export function discoverCheckedDocuments(repoRoot) {
  return [...ROOT_CHECKED_DOCUMENTS, ...listMarkdownFiles(join(repoRoot, "docs"), repoRoot)];
}

/** Directories a repository path must start with to be checked. */
const REPO_ROOTS = ["packages/", "crates/", "apps/", "docs/", "scripts/", ".github/"];

const FENCED_CODE_BLOCK = /```[^\n]*\n([\s\S]*?)```/g;
const MARKDOWN_LINK = /(?<!!)\[[^\]\n]+\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g;

function cleanCodeToken(token) {
  return token.replace(/^[([{<'"`]+/, "").replace(/[\])}>'"`,;:]+$/, "");
}

function extractFencedCodePaths(markdown) {
  return [...markdown.matchAll(FENCED_CODE_BLOCK)].flatMap((match) =>
    (match[1] ?? "")
      .split(/\s+/)
      .map(cleanCodeToken)
      .filter((token) => REPO_ROOTS.some((root) => token.startsWith(root))),
  );
}

/** Paths that stand for a pattern or a placeholder rather than a file. */
function isTemplate(path) {
  return path.includes("*") || path.includes("<");
}

/**
 * Build output. Whether it exists depends on whether anything has been built,
 * not on whether the documentation is accurate.
 */
function isBuildOutput(path) {
  return path.includes("/dist/") || path.endsWith("/dist");
}

export function extractRepositoryPaths(markdown) {
  const quoted = markdown.match(/`[^`\n]+`/g) ?? [];
  return [
    ...new Set(
      [...quoted.map((token) => token.slice(1, -1).trim()), ...extractFencedCodePaths(markdown)]
        .filter((token) => REPO_ROOTS.some((root) => token.startsWith(root)))
        .filter((token) => !isTemplate(token) && !isBuildOutput(token)),
    ),
  ];
}

export function findMissingPaths(repoRoot, documents) {
  const missing = [];
  for (const document of documents) {
    const fullPath = join(repoRoot, document);
    if (!existsSync(fullPath)) {
      missing.push({ document, path: document, reason: "document not found" });
      continue;
    }
    for (const path of extractRepositoryPaths(readFileSync(fullPath, "utf8"))) {
      if (!existsSync(join(repoRoot, path))) missing.push({ document, path });
    }
  }
  return missing;
}

export function findDocsIndexIssues(repoRoot) {
  const indexPath = join(repoRoot, "docs/README.md");
  if (!existsSync(indexPath)) {
    return [{ document: "docs/README.md", path: "docs/README.md", reason: "document not found" }];
  }

  const docsDir = join(repoRoot, "docs");
  const indexContent = readFileSync(indexPath, "utf8");
  const issues = [];
  const linkedDocs = new Set();

  for (const match of indexContent.matchAll(MARKDOWN_LINK)) {
    const rawTarget = match[1].split("#")[0];
    if (!rawTarget || /^(?:https?:|mailto:)/.test(rawTarget)) continue;
    const resolved = resolve(docsDir, rawTarget);
    if (!existsSync(resolved)) {
      issues.push({ document: "docs/README.md", path: rawTarget, reason: "broken link" });
      continue;
    }
    const rel = relative(repoRoot, resolved).replaceAll("\\", "/");
    if (rel.startsWith("docs/") && rel.endsWith(".md")) linkedDocs.add(rel);
  }

  for (const doc of listMarkdownFiles(docsDir, repoRoot)) {
    if (doc === "docs/README.md") continue;
    if (!linkedDocs.has(doc)) {
      issues.push({
        document: "docs/README.md",
        path: doc,
        reason: "document not registered in docs/README.md",
      });
    }
  }

  return issues;
}

function main() {
  const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
  const documents = discoverCheckedDocuments(repoRoot);
  const missing = [...findMissingPaths(repoRoot, documents), ...findDocsIndexIssues(repoRoot)];

  if (missing.length > 0) {
    console.error("Documentation path or index check failed:");
    for (const entry of missing) {
      console.error(
        `  - ${entry.document}: ${entry.path}${entry.reason ? ` (${entry.reason})` : ""}`,
      );
    }
    process.exit(1);
  }

  console.log(
    `Documentation paths and docs/README.md index resolve across ${documents.length} files`,
  );
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
