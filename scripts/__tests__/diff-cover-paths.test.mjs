import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import {
  normalizeLcovFile,
  normalizeLcovSourcePaths,
} from "../ci/self-hosted/normalize-lcov-paths.mjs";

test("lcov source records become repo-relative without changing counters or unrelated paths", () => {
  const input = [
    "TN:",
    "SF:/runner A/openhuman/crates/core/src/sub/../demo.rs",
    "DA:2,0",
    "LF:1",
    "LH:0",
    "end_of_record",
    "SF:/runner B/openhuman/app/src/demo.ts",
    "DA:3,1",
    "end_of_record",
    "SF:/runner A/openhuman-other/src/dependency.rs",
    "SF:/cargo/registry/dependency/src/demo.rs",
    "SF:crates/core/src/already-relative.rs",
    "",
  ].join("\n");
  const expected = input
    .replace("/runner A/openhuman/crates/core/src/sub/../demo.rs", "crates/core/src/demo.rs")
    .replace("/runner B/openhuman/app/src/demo.ts", "app/src/demo.ts");
  assert.equal(normalizeLcovSourcePaths(input, ["/runner A/openhuman/", "/runner B/openhuman"]), expected);
});

test("a downloaded shard uses its recorded root; in-place reports use the local checkout", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "lcov-paths-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const shard = join(dir, "shard");
  mkdirSync(shard);
  const input = join(shard, "core.info");
  const output = join(dir, "normalized.info");
  const foreign = "SF:/another/checkout/crates/core/src/demo.rs\nDA:2,0\nend_of_record\n";
  writeFileSync(input, foreign);
  writeFileSync(join(shard, "checkout-root.txt"), "/another/checkout\n");
  normalizeLcovFile(input, output, "/this/checkout");
  assert.equal(readFileSync(output, "utf8"), "SF:crates/core/src/demo.rs\nDA:2,0\nend_of_record\n");
  assert.equal(readFileSync(input, "utf8"), foreign, "uploaded report remains untouched");

  const local = join(dir, "local.info");
  writeFileSync(local, "SF:/this/checkout/app/src/demo.ts\nDA:1,1\nend_of_record\n");
  normalizeLcovFile(local, output, "/this/checkout");
  assert.equal(readFileSync(output, "utf8"), "SF:app/src/demo.ts\nDA:1,1\nend_of_record\n");
});
