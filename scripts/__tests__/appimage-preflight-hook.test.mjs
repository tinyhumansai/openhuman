// Regression guard for #8363.
//
// On hosts whose WebKitGTK sandbox cannot start (Fedora 40+ defaults, Ubuntu
// 24.04+ with AppArmor's `kernel.apparmor_restrict_unprivileged_userns=1`) the
// AppImage used to die inside the sandboxed helper process, before any OpenHuman
// window or crash reporter existed, leaving the user with a raw kernel-level
// error.
//
// `appimage-preflight-hook.sh` is sourced by the linuxdeploy AppRun before the
// application binary starts, so its probe converts that environment into one
// actionable message. These tests pin the mapping in both directions: a broken
// sandbox must fail loudly with guidance, and a working one must stay silent so
// normal startup is unchanged.
//
// The probe is exercised through a stub `bwrap`, because the real one needs a
// host with a sandbox that actually cannot start.
//
// WebKitGTK also stops using bubblewrap in environments that provide the
// sandbox themselves (Flatpak, Snap, an unsupported container: see
// `shouldUseBubblewrap` in WTF/wtf/glib/Sandbox.cpp). Those hosts start fine,
// so the guard must stay out of the way there; the cases below pin that too.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";

const HERE = dirname(fileURLToPath(import.meta.url));
const HOOK = resolve(HERE, "..", "release", "appimage-preflight-hook.sh");

// Resolve bash before any test narrows PATH: spawnSync looks the executable up
// through the child env's PATH, which the "unknown probe" case deliberately
// strips down.
const BASH = spawnSync("bash", ["-c", "command -v bash"], {
  encoding: "utf8",
}).stdout?.trim();

// Bash-only; the hook runs on Linux and macOS release hosts.
const SKIP =
  process.platform === "win32" ? { skip: "requires a POSIX shell" } : {};

/** Run the hook exactly as AppRun does: sourced, with no wrapper of its own. */
function sourceHook({ bwrap, env = {}, hideHostBinaries = false }) {
  const stub = fs.mkdtempSync(join(os.tmpdir(), "openhuman-preflight-"));
  try {
    if (bwrap) {
      fs.writeFileSync(join(stub, "bwrap"), bwrap, { mode: 0o755 });
    }
    return spawnSync(BASH || "bash", ["-c", 'source "$1"', "_", HOOK], {
      encoding: "utf8",
      env: {
        // `stub` first so the fake shadows any real bwrap. The host PATH is
        // kept for the report branch's `cat` unless the case is about the
        // probe being unable to answer at all.
        PATH: hideHostBinaries ? stub : `${stub}:/usr/bin:/bin`,
        ...env,
      },
    });
  } finally {
    fs.rmSync(stub, { recursive: true, force: true });
  }
}

// The web-process probe fails. `--unshare-all` succeeds so that the result does
// not depend on whether the *test host* is itself a container (a container host
// would otherwise skip the probe before it could fail).
const DENIED =
  "#!/bin/sh\n" +
  'case " $* " in *" --unshare-all "*) exit 0 ;; esac\n' +
  "echo 'bwrap: Creating new namespace failed: Operation not permitted' >&2\n" +
  "exit 1\n";
const ALLOWED = "#!/bin/sh\nexit 0\n";
// WebKit's container probe uses `--unshare-all`, so a container can keep
// bubblewrap for the web process while the host still denies that full set.
const NO_FULL_UNSHARE =
  "#!/bin/sh\n" +
  'case " $* " in *" --unshare-all "*) echo "bwrap: Creating new namespace failed" >&2; exit 1 ;; esac\n' +
  "exit 0\n";

/** Source the hook (silent) and then call one of its functions directly. */
function sourceThenCall(call, { bwrap, root, env = {} }) {
  const stub = fs.mkdtempSync(join(os.tmpdir(), "openhuman-preflight-"));
  try {
    fs.writeFileSync(join(stub, "bwrap"), bwrap, { mode: 0o755 });
    return spawnSync(
      BASH || "bash",
      ["-c", `source "$1" || exit 90; ${call}`, "_", HOOK, root],
      { encoding: "utf8", env: { PATH: `${stub}:/usr/bin:/bin`, ...env } },
    );
  } finally {
    fs.rmSync(stub, { recursive: true, force: true });
  }
}

function sentinelRoot(files) {
  const root = fs.mkdtempSync(join(os.tmpdir(), "openhuman-sentinels-"));
  for (const file of files) {
    fs.mkdirSync(dirname(join(root, file)), { recursive: true });
    fs.writeFileSync(join(root, file), "");
  }
  return root;
}

test("a sandbox that cannot start exits with .deb guidance", SKIP, () => {
  const result = sourceHook({ bwrap: DENIED });

  assert.equal(result.status, 1, "the guard must not let startup continue");
  assert.equal(result.stdout, "", "the guard writes nothing to stdout");

  const err = result.stderr;
  assert.match(err, /^\[openhuman\] Cannot start:/m);
  assert.match(
    err,
    /https:\/\/github\.com\/tinyhumansai\/openhuman\/releases\/latest/,
    "the message must point at the release page carrying the .deb",
  );
  assert.match(
    err,
    /docs\/gitbooks\/en\/features\/platform\.md#linux-appimage-notes/,
    "the message must point at the documented AppImage notes",
  );
  assert.match(err, /OPENHUMAN_APPIMAGE_PREFLIGHT=off/);
  assert.doesNotMatch(
    err,
    /bwrap:/,
    "the probe's own sandbox error must stay suppressed, not leak as the user-facing error",
  );
});

test("a working sandbox adds no output and no exit", SKIP, () => {
  const result = sourceHook({ bwrap: ALLOWED });

  assert.equal(result.status, 0);
  assert.equal(result.stdout, "");
  assert.equal(result.stderr, "");
});

test("an unknown probe result is treated as healthy", SKIP, () => {
  // No `bwrap` on PATH: WebKitGTK decides for itself, so the guard stays out.
  const result = sourceHook({ hideHostBinaries: true });

  assert.equal(result.status, 0);
  assert.equal(result.stdout, "");
  assert.equal(result.stderr, "");
});

test("OPENHUMAN_APPIMAGE_PREFLIGHT=off bypasses the guard", SKIP, () => {
  const result = sourceHook({
    bwrap: DENIED,
    env: { OPENHUMAN_APPIMAGE_PREFLIGHT: "off" },
  });

  assert.equal(result.status, 0);
  assert.equal(result.stderr, "");
});
test("a Flatpak host provides its own sandbox", SKIP, () => {
  // WebKitGTK spawns the helper through the portal inside Flatpak
  // (`isInsideFlatpak`), so bubblewrap is not what decides the launch.
  const root = sentinelRoot([".flatpak-info"]);
  try {
    const result = sourceThenCall('openhuman_container_provides_sandbox "$2"', {
      bwrap: NO_FULL_UNSHARE,
      root,
    });
    assert.equal(
      result.status,
      0,
      "a Flatpak host must be treated as providing the sandbox",
    );
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("a full Snap environment provides its own sandbox", SKIP, () => {
  const result = sourceHook({
    bwrap: DENIED,
    env: { SNAP: "/snap/openhuman/1", SNAP_NAME: "openhuman", SNAP_REVISION: "1" },
  });

  assert.equal(result.status, 0);
  assert.equal(result.stderr, "");
});

test("SNAP alone is not a Snap environment", SKIP, () => {
  // `isInsideSnap` requires all three variables; SNAP is often set by
  // unrelated tooling, and treating it as a Snap would hide a real failure.
  const result = sourceHook({ bwrap: DENIED, env: { SNAP: "/snap/openhuman/1" } });

  assert.equal(result.status, 1);
  assert.match(result.stderr, /^\[openhuman\] Cannot start:/m);
});

test("a container whose bubblewrap cannot unshare is not blocked", SKIP, () => {
  // WebKit disables sandboxing in this container and starts anyway
  // (`isInsideUnsupportedContainer`), so the guard must not stop it.
  const root = sentinelRoot(["run/.containerenv"]);
  try {
    const result = sourceThenCall('openhuman_container_provides_sandbox "$2"', {
      bwrap: NO_FULL_UNSHARE,
      root,
    });
    assert.equal(
      result.status,
      0,
      "the container provides the sandbox when bubblewrap cannot run there",
    );
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("a container whose bubblewrap works keeps the bubblewrap probe", SKIP, () => {
  const root = sentinelRoot(["run/.containerenv"]);
  try {
    const result = sourceThenCall('openhuman_container_provides_sandbox "$2"', {
      bwrap: ALLOWED,
      root,
    });
    assert.equal(
      result.status,
      1,
      "a container that can run bubblewrap must still be probed",
    );
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
