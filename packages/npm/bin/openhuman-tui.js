#!/usr/bin/env node
"use strict";

const { spawnSync } = require("child_process");
const path = require("path");

const isWin = process.platform === "win32";
const binName = isWin ? "openhuman-tui-bin.exe" : "openhuman-tui-bin";
const binPath = path.join(__dirname, binName);

const result = spawnSync(binPath, process.argv.slice(2), {
  stdio: "inherit",
  windowsHide: false,
});

if (result.error) {
  if (result.error.code === "ENOENT") {
    process.stderr.write(
      "openhuman-tui binary not found. Try reinstalling: npm install -g openhuman\n",
    );
  } else {
    process.stderr.write(`openhuman-tui: ${result.error.message}\n`);
  }
  process.exit(1);
}

if (result.signal) {
  process.stderr.write(`openhuman-tui terminated by signal ${result.signal}\n`);
  process.exit(1);
}

process.exit(result.status ?? 1);
