import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  relativizeLcov,
  relativizeSourcePath,
} from "../ci/self-hosted/relativize-lcov.mjs";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const script = path.join(repoRoot, "scripts/ci/self-hosted/diff-cover.sh");
const tracked = new Set(["crates/openhuman-core/src/lib.rs", "src/lib.rs"]);

test("an absolute path from another checkout names the tracked file", () => {
  assert.equal(
    relativizeSourcePath("/home/runner/_work/openhuman/openhuman/crates/openhuman-core/src/lib.rs", tracked),
    "crates/openhuman-core/src/lib.rs",
  );
  assert.equal(
    relativizeSourcePath("C:\\a\\openhuman\\crates\\openhuman-core\\src\\lib.rs", tracked),
    "crates/openhuman-core/src/lib.rs",
  );
});

test("the longest tracked suffix wins over a shorter one", () => {
  // `src/lib.rs` is tracked too, but the crate's own file is the one meant.
  assert.equal(
    relativizeSourcePath("/x/crates/openhuman-core/src/lib.rs", tracked),
    "crates/openhuman-core/src/lib.rs",
  );
});

test("relative paths and untracked files are left alone", () => {
  assert.equal(relativizeSourcePath("src/lib.rs", tracked), "src/lib.rs");
  const registry = "/home/u/.cargo/registry/src/serde-1.0.0/src/de.rs";
  assert.equal(relativizeSourcePath(registry, tracked), registry);
});

test("only SF records are rewritten", () => {
  const lcov = "TN:\nSF:/r/crates/openhuman-core/src/lib.rs\nDA:1,1\nend_of_record\n";
  assert.equal(
    relativizeLcov(lcov, tracked),
    "TN:\nSF:crates/openhuman-core/src/lib.rs\nDA:1,1\nend_of_record\n",
  );
});

test("dot segments are resolved before the tracked suffix is matched", () => {
  assert.equal(
    relativizeSourcePath("/home/lane/work/openhuman/crates/openhuman-core/src/config/../lib.rs", tracked),
    "crates/openhuman-core/src/lib.rs",
  );
});

/**
 * A checkout with one tracked file, a lane's lcov files written under that
 * lane's own checkout root, and a stub diff-cover that records the SF paths
 * it is given.
 * @param {string} dir
 * @param {string[]} lcovNames
 */
function laneArtifacts(dir, lcovNames) {
  const checkout = path.join(dir, "checkout");
  fs.mkdirSync(path.join(checkout, "crates/openhuman-core/src"), { recursive: true });
  fs.writeFileSync(path.join(checkout, "crates/openhuman-core/src/lib.rs"), "fn a() {}\n");
  execFileSync("git", ["init", "-q"], { cwd: checkout });
  execFileSync("git", ["add", "."], { cwd: checkout });

  const lcovDir = path.join(dir, "ci-artifacts/ci-out-rust-cov-a/lcov");
  fs.mkdirSync(lcovDir, { recursive: true });
  for (const name of lcovNames) {
    fs.writeFileSync(
      path.join(lcovDir, name),
      "SF:/home/lane/work/openhuman/crates/openhuman-core/src/lib.rs\nDA:1,0\nend_of_record\n",
    );
  }

  const bin = path.join(dir, "bin");
  fs.mkdirSync(bin);
  const seen = path.join(dir, "seen.txt");
  fs.writeFileSync(
    path.join(bin, "diff-cover"),
    [
      "#!/usr/bin/env bash",
      "set -euo pipefail",
      "for a in \"$@\"; do",
      "  case \"$a\" in",
      `    *.info) grep '^SF:' "$a" >> ${JSON.stringify(seen)} ;;`,
      "    json:*) echo '{\"total_num_lines\": 0}' > \"${a#json:}\" ;;",
      "  esac",
      "done",
    ].join("\n"),
    { mode: 0o755 },
  );
  const run = (reportArgs = [path.join(dir, "report")], lcovArg = path.join(dir, "ci-artifacts")) =>
    execFileSync("bash", [script, lcovArg, "origin/main", ...reportArgs], {
      cwd: checkout,
      env: { ...process.env, PATH: `${bin}:${process.env.PATH}`, GITHUB_STEP_SUMMARY: "" },
      stdio: "pipe",
    });
  return { run, seen };
}

test("diff-cover.sh hands diff-cover repo-relative paths", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "diff-cover-paths-"));
  try {
    const { run, seen } = laneArtifacts(dir, ["lcov-core.info"]);
    run();
    assert.equal(fs.readFileSync(seen, "utf8"), "SF:crates/openhuman-core/src/lib.rs\n");
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("diff-cover.sh stops when a later report cannot be rewritten", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "diff-cover-paths-"));
  try {
    const { run, seen } = laneArtifacts(dir, ["a.info", "b.info"]);
    // The copy of the second report cannot be written; the first one already was.
    fs.mkdirSync(path.join(dir, "report/lcov-relative/1-b.info"), { recursive: true });
    assert.throws(run);
    assert.equal(fs.existsSync(seen), false);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("diff-cover.sh does not read back the copies of an earlier run", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "diff-cover-paths-"));
  try {
    const { run, seen } = laneArtifacts(dir, ["lcov-core.info"]);
    // Without a report dir the copies go under the lcov dir itself.
    const stale = path.join(dir, "ci-artifacts/lcov-relative");
    fs.mkdirSync(stale, { recursive: true });
    fs.writeFileSync(path.join(stale, "0-old.info"), "SF:crates/openhuman-core/src/old.rs\nDA:1,1\nend_of_record\n");
    for (const lcovArg of [path.join(dir, "ci-artifacts"), `${path.join(dir, "ci-artifacts")}/`]) {
      fs.rmSync(seen, { force: true });
      run([], lcovArg);
      assert.equal(fs.readFileSync(seen, "utf8"), "SF:crates/openhuman-core/src/lib.rs\n", lcovArg);
    }
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
