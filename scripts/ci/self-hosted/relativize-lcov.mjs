#!/usr/bin/env node
// Rewrite the `SF:` paths of lcov files to repo-relative paths for diff-cover.
//
// Usage: relativize-lcov.mjs <out-dir> <lcov>...
//   Run from the repository checkout. Writes one rewritten copy per input
//   into <out-dir> and prints the copies' paths, one per line.
//
// cargo-llvm-cov records absolute source paths, and the hosted gate reads
// lcov files that the lanes wrote in their own checkouts. diff-cover matches
// those paths against the repo-relative paths of the PR diff, so a lane's
// checkout root never matches and every changed line goes unmeasured (#8874).
// The lane's root is not known here, so an absolute path is matched by its
// longest suffix that names a file tracked in this checkout; anything else
// (a registry crate, a generated file) is kept as is.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

/**
 * @param {string} sourcePath  an lcov `SF:` value
 * @param {Set<string>} tracked  repo-relative paths, `/`-separated
 * @returns {string} the tracked path it names, or `sourcePath` unchanged
 */
export function relativizeSourcePath(sourcePath, tracked) {
  const normalized = sourcePath.replace(/\\/g, "/");
  if (!normalized.startsWith("/") && !/^[A-Za-z]:\//.test(normalized)) return sourcePath;
  // rustc keeps the `..` of a `#[path = "../x.rs"]` module in the path it records.
  const parts = path.posix.normalize(normalized).split("/").filter(Boolean);
  for (let i = 0; i < parts.length; i++) {
    const candidate = parts.slice(i).join("/");
    if (tracked.has(candidate)) return candidate;
  }
  return sourcePath;
}

/**
 * @param {string} text  lcov file contents
 * @param {Set<string>} tracked
 * @returns {string}
 */
export function relativizeLcov(text, tracked) {
  return text.replace(
    /^SF:(.*?)(\r?)$/gm,
    (_, sf, cr) => `SF:${relativizeSourcePath(sf, tracked)}${cr}`,
  );
}

function main(argv) {
  const [outDir, ...inputs] = argv;
  if (!outDir || inputs.length === 0) {
    console.error("usage: relativize-lcov.mjs <out-dir> <lcov>...");
    return 2;
  }
  const tracked = new Set(
    execFileSync("git", ["ls-files", "-z"], { encoding: "utf8", maxBuffer: 1 << 28 })
      .split("\0")
      .filter(Boolean),
  );
  mkdirSync(outDir, { recursive: true });
  inputs.forEach((input, index) => {
    const out = path.join(outDir, `${index}-${path.basename(input)}`);
    writeFileSync(out, relativizeLcov(readFileSync(input, "utf8"), tracked));
    console.log(out);
  });
  return 0;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  process.exit(main(process.argv.slice(2)));
}
