import assert from "node:assert/strict";
import { test } from "node:test";
import { assertExampleOutput, cargoInvocation, discoverExamples, offlineEnvironment, runExamples } from "../run-embed-examples.mjs";

test("the runner strips inherited live credentials and operator workspace settings", () => {
  assert.deepEqual(offlineEnvironment({ PATH: "bin", OPENHUMAN_EXAMPLE_LIVE: "1", OPENHUMAN_EXAMPLE_API_KEY: "secret", OPENHUMAN_BACKEND_API_KEY: "secret", OPENHUMAN_STORAGE_URL: "remote", OPENHUMAN_WORKSPACE: "operator", OPENHUMAN_KEYRING_MASTER_KEY: "operator-key", OPENHUMAN_KEYRING_MASTER_KEY_FILE: "operator-file", OPENHUMAN_KEYRING_BACKEND: "os" }), { PATH: "bin" });
});
test("zero exit without the example's behavioral marker is a failure", () => {
  assert.throws(() => assertExampleOutput("hello", {status:0,stdout:"EXAMPLE_OK another\n",stderr:""}), /behavioral assertion marker/);
  assert.throws(() => assertExampleOutput("hello", {status:1,stdout:"EXAMPLE_OK hello\n",stderr:"failed"}), /exited 1/);
  assert.doesNotThrow(() => assertExampleOutput("hello", {status:0,stdout:"EXAMPLE_OK hello\n",stderr:""}));
});
test("runner executes feature gated examples and checks stdout", () => {
  const calls = [];
  runExamples({examples:[{name:"telegram",features:["channels"]}],environment:{OPENHUMAN_EXAMPLE_LIVE:"1"}, platform:"linux", run(command,args,options) {
    calls.push({command,args,options});
    return {status:0,stdout:"EXAMPLE_OK telegram\n",stderr:""};
  }});
  assert.ok(calls[0].command.endsWith("ci-cancel-aware.sh"));
  assert.ok(calls[0].args.includes("--features"));
  assert.ok(calls[0].args.includes("channels"));
  assert.equal(calls[0].options.env.OPENHUMAN_EXAMPLE_LIVE, undefined);
});
test("every discoverable example has an offline output contract", () => {
  const examples = discoverExamples();
  assert.ok(examples.length >= 18);
  assert.ok(examples.some((example) => example.name === "mcp" && example.features.includes("mcp")));
});

test("all example runs share the same required feature graph", () => {
  const featureArguments = [];
  runExamples({
    examples: [{name:"skills",features:["skills"]},{name:"mcp",features:["mcp"]}],
    environment: {},
    platform: "linux",
    run(_command,args) {
      featureArguments.push(args[args.indexOf("--features") + 1]);
      const name = args[args.indexOf("--example") + 1];
      return {status:0,stdout:`EXAMPLE_OK ${name}\n`,stderr:""};
    },
  });
  assert.deepEqual(featureArguments, ["mcp,skills", "mcp,skills"]);
});


const featureArgument = (args) => args[args.indexOf("--features") + 1];

test("fleet measurements retain their declared release and minimal-feature invocation", () => {
  const examples = discoverExamples().filter(({name}) => name === "linux_fleet" || name === "mcp");
  const fleet = examples.find(({name}) => name === "linux_fleet");
  assert.equal(fleet.profile, "release");
  assert.equal(fleet.defaultFeatures, false);
  const calls = new Map();
  runExamples({examples, environment: {}, platform: "linux", run(_command, args) {
    const name = args[args.indexOf("--example") + 1];
    calls.set(name, args);
    return {status: 0, stdout: `EXAMPLE_OK ${name}\n`, stderr: ""};
  }});
  assert.ok(calls.get("linux_fleet").includes("--release"));
  assert.ok(calls.get("linux_fleet").includes("--no-default-features"));
  assert.equal(featureArgument(calls.get("linux_fleet")), "mcp,storage-sqlite");
  assert.equal(calls.get("mcp").includes("--release"), false);
  assert.equal(calls.get("mcp").includes("--no-default-features"), false);
  assert.ok(featureArgument(calls.get("mcp")).split(",").includes("mcp"));
});

test("a forced dev profile builds release-declared measurements in the dev profile and keeps their feature graph", () => {
  const examples = discoverExamples().filter(({name}) => name === "linux_fleet" || name === "mcp");
  const calls = new Map();
  runExamples({examples, environment: {}, profile: "dev", platform: "linux", run(_command, args) {
    const name = args[args.indexOf("--example") + 1];
    calls.set(name, args);
    return {status: 0, stdout: `EXAMPLE_OK ${name}\n`, stderr: ""};
  }});
  for (const args of calls.values()) {
    assert.equal(args.includes("--release"), false);
    assert.equal(args.includes("--profile"), false);
  }
  assert.ok(calls.get("linux_fleet").includes("--no-default-features"));
  assert.equal(featureArgument(calls.get("linux_fleet")), "mcp,storage-sqlite");
  assert.ok(featureArgument(calls.get("mcp")).split(",").includes("mcp"));
});

test("win32 runs ci-cancel-aware.sh through bash when bash is available", () => {
  const calls = [];
  let bashProbes = 0;
  runExamples({
    examples: [{ name: "skills", features: ["skills"] }, { name: "mcp", features: ["mcp"] }],
    environment: { PATH: "C:\\Windows\\System32" },
    platform: "win32",
    run(command, args, options) {
      if (command === "bash" && args[0] === "-c") {
        bashProbes += 1;
        assert.ok(args[3].endsWith("ci-cancel-aware.sh"));
        assert.equal(options.timeout, 10000);
        return { status: 0, stdout: "", stderr: "" };
      }
      calls.push({ command, args, options });
      const name = args[args.indexOf("--example") + 1];
      return { status: 0, stdout: `EXAMPLE_OK ${name}\n`, stderr: "" };
    },
  });
  assert.equal(bashProbes, 1);
  assert.equal(calls.length, 2);
  assert.equal(calls[0].command, "bash");
  assert.ok(calls[0].args[0].endsWith("ci-cancel-aware.sh"));
  assert.equal(calls[0].args[1], "cargo");
});

test("win32 falls back to invoking cargo directly when bash is unavailable", () => {
  const calls = [];
  runExamples({
    examples: [{ name: "telegram", features: ["channels"] }],
    environment: { PATH: "C:\\Windows\\System32" },
    platform: "win32",
    run(command, args, options) {
      if (command === "bash" && args[0] === "-c") {
        return { error: Object.assign(new Error("spawnSync bash ENOENT"), { code: "ENOENT" }), status: null, stdout: "", stderr: "" };
      }
      calls.push({ command, args, options });
      return { status: 0, stdout: "EXAMPLE_OK telegram\n", stderr: "" };
    },
  });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].command, "cargo");
  assert.equal(calls[0].args[0], "run");
  assert.equal(calls[0].args.some((arg) => arg.endsWith("ci-cancel-aware.sh")), false);
});

test("win32 falls back to cargo when bash cannot read the Windows wrapper path (e.g. WSL bash.exe)", () => {
  const calls = [];
  runExamples({
    examples: [{ name: "telegram", features: ["channels"] }],
    environment: { PATH: "C:\\Windows\\System32" },
    platform: "win32",
    run(command, args, options) {
      if (command === "bash" && args[0] === "-c") {
        return { status: 1, stdout: "", stderr: "" };
      }
      calls.push({ command, args, options });
      return { status: 0, stdout: "EXAMPLE_OK telegram\n", stderr: "" };
    },
  });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].command, "cargo");
  assert.equal(calls[0].args[0], "run");
});

test("cargoInvocation preserves direct wrapper execution on non-win32 platforms", () => {
  const invocation = cargoInvocation(["run", "--quiet"], { platform: "linux", hasBash: false });
  assert.ok(invocation.command.endsWith("ci-cancel-aware.sh"));
  assert.deepEqual(invocation.args, ["cargo", "run", "--quiet"]);
});

test("win32 falls back to cargo when the bash readability probe times out (ETIMEDOUT)", () => {
  const calls = [];
  runExamples({
    examples: [{ name: "telegram", features: ["channels"] }],
    environment: { PATH: "C:\\Windows\\System32" },
    platform: "win32",
    run(command, args, options) {
      if (command === "bash" && args[0] === "-c") {
        assert.equal(options.timeout, 10000);
        return { error: Object.assign(new Error("spawnSync bash ETIMEDOUT"), { code: "ETIMEDOUT" }), status: null, stdout: "", stderr: "" };
      }
      calls.push({ command, args, options });
      return { status: 0, stdout: "EXAMPLE_OK telegram\n", stderr: "" };
    },
  });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].command, "cargo");
  assert.equal(calls[0].args[0], "run");
  assert.equal(calls[0].options.timeout, 1800000);
});
