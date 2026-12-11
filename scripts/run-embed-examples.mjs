#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
export function discoverExamples(directory = resolve(root, "crates/openhuman-embed/examples")) {
  return readdirSync(directory).filter((file) => file.endsWith(".rs")).sort().map((file) => {
    const source = readFileSync(resolve(directory, file), "utf8");
    const feature = source.match(/^\/\/! Feature: (.+)$/m)?.[1]?.trim();
    if (!source.includes("//! Title:") || !source.includes("//! Run:") || !source.includes("// ANCHOR:")) {
      throw new Error(`${file}: missing example metadata or documentation anchor`);
    }
    const profile = source.match(/^\/\/! Profile: (.+)$/m)?.[1]?.trim() ?? "dev";
    const defaultFeatures = source.match(/^\/\/! Default features: (.+)$/m)?.[1]?.trim() !== "disabled";
    return { name: file.slice(0, -3), features: feature && feature !== "default" ? feature.split(",").map((name) => name.trim()) : [], profile, defaultFeatures };
  });
}
export function offlineEnvironment(environment) {
  return Object.fromEntries(Object.entries(environment).filter(([name]) =>
    !name.startsWith("OPENHUMAN_EXAMPLE_") && !name.startsWith("OPENHUMAN_BACKEND_") &&
    !name.startsWith("OPENHUMAN_KEYRING_") &&
    name !== "OPENHUMAN_STORAGE_URL" && name !== "OPENHUMAN_WORKSPACE"));
}
export function assertExampleOutput(name, result) {
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`${name} exited ${result.status}\n${result.stdout}\n${result.stderr}`);
  if (!result.stdout.split(/\r?\n/).includes(`EXAMPLE_OK ${name}`)) {
    throw new Error(`${name}: successful exit without behavioral assertion marker\n${result.stdout}`);
  }
}
export function probeBashShell({ run = spawnSync, environment = process.env, wrapper = resolve(root, "scripts/ci-cancel-aware.sh"), timeout = 10000 } = {}) {
  // Probe with the actual wrapper path so a WSL bash.exe on PATH that cannot
  // read Windows paths (e.g. C:\repo\scripts\ci-cancel-aware.sh) is rejected
  // and falls back to invoking cargo directly. Bound the probe with a timeout
  // so a stalled startup hook (e.g. BASH_ENV) cannot block the Cargo fallback.
  const probe = run("bash", ["-c", 'test -r "$1"', "_", wrapper], {
    cwd: root, encoding: "utf8", env: environment, stdio: "ignore", timeout,
  });
  const available = Boolean(probe && !probe.error && probe.status === 0);
  return {
    available,
    status: probe?.status ?? null,
    errorCode: probe?.error?.code ?? null,
  };
}
export function hasBashShell(options = {}) {
  return probeBashShell(options).available;
}
export function cargoInvocation(args, { platform = process.platform, hasBash = false } = {}) {
  const wrapper = resolve(root, "scripts/ci-cancel-aware.sh");
  if (platform !== "win32") return { command: wrapper, args: ["cargo", ...args] };
  if (hasBash) return { command: "bash", args: [wrapper, "cargo", ...args] };
  return { command: "cargo", args };
}
export function runExamples({ run = spawnSync, examples = discoverExamples(), environment = process.env, profile = null, platform = process.platform, hasBash } = {}) {
  // `profile` forces every example into one Cargo profile (PR CI passes "dev"
  // so a release-declared measurement shares the plain dev build instead of
  // paying a thin-LTO build nothing else can reuse). Without it each example
  // keeps its declared profile. Default-features-disabled stays per example:
  // it is a distinct feature graph, not a profile choice.
  const profileOf = (example) => profile ?? example.profile ?? "dev";
  // Share one feature graph per build configuration. Measurements retain their
  // minimal graph rather than inheriting other examples' features.
  const configuration = (example) => `${profileOf(example)}:${example.defaultFeatures !== false}`;
  const featureGroups = new Map();
  for (const example of examples) {
    const key = configuration(example);
    const features = featureGroups.get(key) ?? new Set();
    for (const feature of example.features) features.add(feature);
    featureGroups.set(key, features);
  }
  const env = offlineEnvironment(environment);
  let win32Bash = false;
  if (platform === "win32") {
    const probe = hasBash === undefined
      ? probeBashShell({ run, environment: env })
      : { available: Boolean(hasBash), status: null, errorCode: null };
    win32Bash = probe.available;
    console.debug(
      `[runExamples] platform=${platform} mode=${win32Bash ? "bash-wrapper" : "cargo-direct"} bash_probe_status=${probe.status} bash_probe_error=${probe.errorCode ?? "none"}`
    );
  }
  for (const example of examples) {
    const args = ["run", "--quiet", "-p", "openhuman-embed", "--example", example.name];
    const effective = profileOf(example);
    if (effective === "release") args.push("--release");
    else if (effective !== "dev") args.push("--profile", effective);
    if (example.defaultFeatures === false) args.push("--no-default-features");
    const features = [...featureGroups.get(configuration(example))].sort();
    if (features.length) args.push("--features", features.join(","));
    const invocation = cargoInvocation(args, { platform, hasBash: win32Bash });
    const result = run(invocation.command, invocation.args, {
      cwd: root, encoding: "utf8", env, timeout: 1800000, maxBuffer: 16 * 1024 * 1024,
    });
    assertExampleOutput(example.name, result);
    console.log(`PASS ${example.name}`);
  }
}
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  if (process.argv.includes("--list")) console.log(discoverExamples().map((example) => example.name).join("\n"));
  else {
    const at = process.argv.indexOf("--profile");
    if (at >= 0 && !process.argv[at + 1]) throw new Error("--profile needs a value");
    runExamples({ profile: at >= 0 ? process.argv[at + 1] : null });
  }
}
