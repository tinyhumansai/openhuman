#!/usr/bin/env node
// Coverage shards may be generated under a different checkout from diff-cover.
// Normalize only paths rooted in those checkouts; leave dependency paths alone.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, posix } from "node:path";
import { pathToFileURL } from "node:url";

export function normalizeLcovSourcePaths(text, checkoutRoots) {
  const prefixes = [
    ...new Set(checkoutRoots.map((root) => posix.normalize(root))),
  ]
    .filter((root) => posix.isAbsolute(root) && root !== "/")
    .map((root) => `${root.replace(/\/$/, "")}/`)
    .sort((a, b) => b.length - a.length);
  return text.replace(/^SF:([^\r\n]+)/gm, (record, source) => {
    if (!posix.isAbsolute(source)) return record;
    const normalized = posix.normalize(source);
    const prefix = prefixes.find((root) => normalized.startsWith(root));
    return prefix ? `SF:${normalized.slice(prefix.length)}` : record;
  });
}

export function normalizeLcovFile(input, output, localRoot) {
  const metadata = join(dirname(input), "checkout-root.txt");
  const roots = [localRoot];
  if (existsSync(metadata))
    roots.push(...readFileSync(metadata, "utf8").split(/\r?\n/));
  writeFileSync(output, normalizeLcovSourcePaths(readFileSync(input, "utf8"), roots));
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [input, output, localRoot] = process.argv.slice(2);
  if (!input || !output || !localRoot) {
    console.error(
      "usage: normalize-lcov-paths.mjs <input.info> <output.info> <checkout-root>",
    );
    process.exit(2);
  }
  normalizeLcovFile(input, output, localRoot);
}
