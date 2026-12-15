#!/usr/bin/env bash
# shellcheck shell=bash
# linuxdeploy AppRun hook: report a WebKitGTK sandbox that cannot start (#8363).
#
# WebKitGTK sandboxes the web process with bubblewrap (`BubblewrapLauncher`,
# `--unshare-*`), which needs either usable unprivileged user namespaces or a
# setuid `bwrap`. On hosts that restrict them - Fedora 40+ defaults, Ubuntu
# 24.04+ with AppArmor's `kernel.apparmor_restrict_unprivileged_userns=1` - the
# helper process dies before OpenHuman's own crash reporter runs, so the user
# only sees a kernel-level `unshare`/namespace error with nothing actionable in
# it.
#
# Probing the sandbox itself, not the user-namespace policy, is deliberate: a
# host can deny `unshare --map-root-user` yet still run a setuid `bwrap`, and
# blocking there would break a working install.
#
# strip-appimage-graphics-libs.sh installs this as
# apprun-hooks/openhuman-preflight.sh and makes AppRun source it before every
# other hook, which is the last point that still runs as plain shell before the
# application binary starts. AppRun provides `$this_dir` (the AppDir).
#
# Only the linuxdeploy layout can carry this hook: a sharun AppDir's AppRun is
# the launcher ELF itself. OPENHUMAN_APPIMAGE_PREFLIGHT=off skips the probe for
# hosts where the sandbox is disabled by other means.

OPENHUMAN_PREFLIGHT_RELEASES_URL='https://github.com/tinyhumansai/openhuman/releases/latest'
OPENHUMAN_PREFLIGHT_DOCS_URL='https://github.com/tinyhumansai/openhuman/blob/main/docs/gitbooks/en/features/platform.md#linux-appimage-notes'

# True when something other than the host's own bubblewrap provides the
# web-process sandbox, so `bwrap` does not decide whether the launch works.
# Mirrors `shouldUseBubblewrap` in WTF/wtf/glib/Sandbox.cpp: Flatpak and Snap
# spawn the helper through the portal, and a container keeps bubblewrap only
# when it can actually run there - otherwise WebKit disables the sandbox and
# starts anyway. `$1` prefixes the container sentinels so tests can exercise
# these cases on an ordinary host; the caller passes the empty string.
openhuman_container_provides_sandbox() {
  local root="$1"
  [ -e "$root/.flatpak-info" ] && return 0
  # Snap needs all three: SNAP alone is regularly set by unrelated tooling.
  [ -n "${SNAP:-}" ] && [ -n "${SNAP_NAME:-}" ] && [ -n "${SNAP_REVISION:-}" ] && return 0
  if [ -e "$root/run/.containerenv" ]; then
    bwrap --ro-bind / / --proc /proc --dev /dev --unshare-all true >/dev/null 2>&1 && return 1
    return 0
  fi
  return 1
}

# True when a bubblewrap sandbox cannot be created, so WebKitGTK cannot start
# its web process. An absent `bwrap` is not treated as blocked: WebKitGTK
# decides for itself in that case, and guessing would be worse than its own
# diagnostic.
openhuman_sandbox_blocked() {
  [ "${OPENHUMAN_APPIMAGE_PREFLIGHT:-}" = "off" ] && return 1
  openhuman_container_provides_sandbox "" && return 1
  command -v bwrap >/dev/null 2>&1 || return 1
  # The namespace set BubblewrapLauncher uses for the web process.
  bwrap --ro-bind / / \
    --unshare-pid --unshare-ipc --unshare-net --unshare-uts \
    true >/dev/null 2>&1 && return 1
  return 0
}

openhuman_report_blocked_sandbox() {
  local cause='unprivileged user namespaces are restricted on this host'
  if [ "$(cat /proc/sys/kernel/apparmor_restrict_unprivileged_userns 2>/dev/null)" = "1" ]; then
    cause='AppArmor restricts unprivileged user namespaces (kernel.apparmor_restrict_unprivileged_userns=1)'
  fi
  {
    echo "[openhuman] Cannot start: WebKitGTK's web-process sandbox cannot start here."
    echo "[openhuman] Cause: $cause."
    echo "[openhuman] OpenHuman stops inside that sandbox, before it can open a window or"
    echo "[openhuman] report the failure itself."
    echo "[openhuman] On Debian or Ubuntu, install the .deb instead:"
    echo "[openhuman]   $OPENHUMAN_PREFLIGHT_RELEASES_URL"
    echo "[openhuman] Other distributions and workarounds:"
    echo "[openhuman]   $OPENHUMAN_PREFLIGHT_DOCS_URL"
    echo "[openhuman] Re-run with OPENHUMAN_APPIMAGE_PREFLIGHT=off to skip this check."
  } >&2
  exit 1
}

if openhuman_sandbox_blocked; then
  openhuman_report_blocked_sandbox
fi
