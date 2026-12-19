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

test("diff-cover.sh hands diff-cover repo-relative paths", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "diff-cover-paths-"));
  try {
    const checkout = path.join(dir, "checkout");
    fs.mkdirSync(path.join(checkout, "crates/openhuman-core/src"), { recursive: true });
    fs.writeFileSync(path.join(checkout, "crates/openhuman-core/src/lib.rs"), "fn a() {}\n");
    execFileSync("git", ["init", "-q"], { cwd: checkout });
    execFileSync("git", ["add", "."], { cwd: checkout });

    // A lane's lcov, written under that lane's own checkout root.
    const lcovDir = path.join(dir, "ci-artifacts/ci-out-rust-cov-a/lcov");
    fs.mkdirSync(lcovDir, { recursive: true });
    fs.writeFileSync(
      path.join(lcovDir, "lcov-core.info"),
      "SF:/home/lane/work/openhuman/crates/openhuman-core/src/lib.rs\nDA:1,0\nend_of_record\n",
    );

    // Stub diff-cover: records the SF paths it is given, reports nothing measured.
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

    execFileSync("bash", [script, path.join(dir, "ci-artifacts"), "origin/main", path.join(dir, "report")], {
      cwd: checkout,
      env: { ...process.env, PATH: `${bin}:${process.env.PATH}`, GITHUB_STEP_SUMMARY: "" },
      stdio: "pipe",
    });
    assert.equal(fs.readFileSync(seen, "utf8"), "SF:crates/openhuman-core/src/lib.rs\n");
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
