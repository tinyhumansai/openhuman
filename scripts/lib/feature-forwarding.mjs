// Detects drift between what the desktop product is supposed to ship and the
// gates the Tauri shell forwards to its embedded copy of the core crate.
//
// THREE ASSERTIONS, in order of strength:
//
//   1. The shell forwards EXACTLY `scripts/ci/product-features.txt` — set
//      equality, both directions. This is the load-bearing one.
//   2. Every name in that file is a gate the core actually declares.
//   3. Every core `[features] default` gate is forwarded or explicitly
//      allow-listed below. Retained from the original guard.
//
// Assertion 3 used to be the whole guard, and it was sound only while `default`
// meant "everything the product ships". It does not any more: `default` is the
// CONTRIBUTOR set (what a bare `cargo check` and rust-analyzer compile) and the
// product set is larger. A subset check against a shrinking list gets weaker
// every time the list shrinks, and would pass vacuously if `default` ever
// reached zero gates — silently re-arming the exact failure described below.
// That is why assertion 1 exists and why it compares an explicit list.
//
// Why this exists (#4919): the shell declares its one openhuman dependency
// (`openhuman_core` then; `openhuman-rpc` now, which forwards each gate down
// the chain rpc -> tinyhumans -> embed -> core) with
// `default-features = false`, so it does NOT inherit the core's `default` list.
// Every default-ON gate must be forwarded by hand, and nothing enforced that.
// When the two drift, the domain is compiled out of the shipped desktop app and
// the failure is invisible — no build error, no failing test:
//
//   - `voice`  shipped missing from v0.58.19 to v0.61.x. Every `openhuman.voice_*`
//              RPC answered "unknown method"; 56 users, ~93k Sentry events (#4901).
//   - `tokenjuice-treesitter` was never forwarded once since #4123 and failed
//              *soft* — AST compression silently degraded to a heuristic (#4918).
//
// Two of three gates were dropped, by two different authors, one of whom knew
// about the trap and documented it in a comment. A comment is documentation,
// not enforcement.
//
// This is a deliberately narrow TOML reader rather than a general parser: it
// only needs two well-known shapes, and the repo has no TOML dependency for
// Node. It is regex/scanner-based in the same spirit as `checklist-parser.mjs`.

/**
 * Gates the desktop shell intentionally does NOT forward, mapped to why.
 *
 * Adding an entry is a deliberate product decision, not a way to silence the
 * forwarding guard — the reason string is what a future reader (and reviewer)
 * relies on to tell "excluded on purpose" from "forgotten". That ambiguity is
 * exactly what let #4918 sit unnoticed since #4123.
 *
 * Lives here (not in the checker) so both the CI checker and the self-test read
 * the same source of truth — otherwise the self-test can demand a forward the
 * checker legitimately exempts.
 */
export const INTENTIONALLY_NOT_FORWARDED = {
  // 'some-gate': 'Reason it must not ship in the desktop build.',
};

/**
 * Gates the shell turns on on its `openhuman-rpc` dependency that are NOT
 * core gates, mapped to why. They are rpc's (and, for `jev`, tinyhumans')
 * own. Some, such as `os-keyring`, are also product gates; the
 * product assertion must not read them as "unexpected".
 */
export const SHELL_RPC_LOCAL_GATES = {
  'http-client':
    "openhuman-rpc's authenticated JSON-RPC client; the shell relays non-loopback runtimes through it.",
  server:
    "openhuman-rpc's JSON-RPC server and `host::desktop`, which the shell boots its embedded core with.",
  jev: 'The Jev-backed `tool_search` ranker (openhuman-tinyhumans), shipped by the product.',
};

/**
 * Strip TOML `#` comments while respecting quoted strings, so a `#` inside a
 * value (or an issue number in a comment) can't truncate a real line.
 */
export function stripComments(text) {
  const out = [];
  for (const line of text.split(/\r?\n/)) {
    let quote = null;
    let cut = -1;
    for (let i = 0; i < line.length; i++) {
      const ch = line[i];
      if (quote) {
        if (ch === quote && line[i - 1] !== '\\') quote = null;
      } else if (ch === '"' || ch === "'") {
        quote = ch;
      } else if (ch === '#') {
        cut = i;
        break;
      }
    }
    out.push(cut === -1 ? line : line.slice(0, cut));
  }
  return out.join('\n');
}

/**
 * Read a bracketed array starting at `open` (the index of `[`), returning its
 * raw inner text. Scans for the balanced close so multi-line arrays work.
 */
function readArray(text, open) {
  let depth = 0;
  for (let i = open; i < text.length; i++) {
    if (text[i] === '[') depth++;
    else if (text[i] === ']') {
      depth--;
      if (depth === 0) return text.slice(open + 1, i);
    }
  }
  return null;
}

/**
 * Pull the quoted string items out of a raw TOML array body.
 *
 * TOML has two single-line string forms and both are valid in a manifest:
 * basic `"voice"` and literal `'voice'`. Matching only the first reported
 * `default = ['voice']` as an EMPTY array — and empty is the answer that makes
 * every caller here pass vacuously, which is the failure mode this module
 * exists to prevent (`checkProductForwarding` has nothing to compare, and the
 * e2e coverage gate reads every feature as OFF and accepts its exclusions
 * unchecked). Basic strings are tried first at each position, so an apostrophe
 * inside `"don't"` cannot be mistaken for the start of a literal string.
 */
function arrayItems(raw) {
  if (raw === null) return [];
  return [...raw.matchAll(/"([^"]+)"|'([^']+)'/g)].map(m => m[1] ?? m[2]);
}

/**
 * The core crate's default-ON gates: `[features] default = [...]`.
 *
 * Scoped to the `[features]` table so an unrelated `default = [...]` in another
 * table cannot be picked up by mistake.
 */
export function parseCoreDefaultFeatures(coreToml) {
  const text = stripComments(coreToml);
  // NOTE: `[ \t]` not `\s` — `\s` matches newlines, so `^\s*\[features\]` would
  // happily anchor several lines early and slice the section to nothing.
  const header = text.match(/^[ \t]*\[features\][ \t]*$/m);
  if (!header) return [];
  // Bound the search at the next table header so we stay inside [features].
  const rest = text.slice(header.index + header[0].length);
  const nextTable = rest.search(/^[ \t]*\[[^[\]]+\][ \t]*$/m);
  const section = nextTable === -1 ? rest : rest.slice(0, nextTable);
  const defaultAt = section.search(/^[ \t]*default[ \t]*=[ \t]*\[/m);
  if (defaultAt === -1) return [];
  return arrayItems(readArray(section, section.indexOf('[', defaultAt)));
}

/**
 * What the shell forwards on its `openhuman-rpc` dependency — the only
 * openhuman crate it names (`scripts/ci/check-crate-chain.mjs`).
 *
 * Returns `{ defaultFeatures, features }`. `defaultFeatures: true` means the
 * shell inherits the core's defaults and forwarding is moot — there is nothing
 * to drift.
 */
export function parseShellForwardedFeatures(shellToml, depName = 'openhuman-rpc') {
  const text = stripComments(shellToml);
  // `[ \t]` not `\s`, for the same newline-matching reason as above.
  const declAt = text.search(new RegExp(`^[ \\t]*${depName}[ \\t]*=[ \\t]*\\{`, 'm'));
  if (declAt === -1) return null;
  const braceOpen = text.indexOf('{', declAt);
  // Scan to the matching close brace; the inline table spans lines.
  let depth = 0;
  let braceClose = -1;
  for (let i = braceOpen; i < text.length; i++) {
    if (text[i] === '{') depth++;
    else if (text[i] === '}') {
      depth--;
      if (depth === 0) {
        braceClose = i;
        break;
      }
    }
  }
  if (braceClose === -1) return null;
  const decl = text.slice(braceOpen, braceClose + 1);
  const defaultFeatures = !/default-features\s*=\s*false/.test(decl);
  const featuresAt = decl.search(/features\s*=\s*\[/);
  const features =
    featuresAt === -1 ? [] : arrayItems(readArray(decl, decl.indexOf('[', featuresAt)));
  return { defaultFeatures, features };
}

/**
 * Every gate name declared in the core's `[features]` table.
 *
 * Used to catch a product-feature entry that is a typo, or that names a gate
 * someone renamed or deleted. Without this, `DESKTOP_PRODUCT_FEATURES` could
 * quietly list a gate that no longer exists: cargo would reject it when the
 * shell is built, but this guard runs first and would already have said OK.
 */
export function parseCoreFeatureNames(coreToml) {
  const text = stripComments(coreToml);
  const header = text.match(/^[ \t]*\[features\][ \t]*$/m);
  if (!header) return [];
  const rest = text.slice(header.index + header[0].length);
  const nextTable = rest.search(/^[ \t]*\[[^[\]]+\][ \t]*$/m);
  const section = nextTable === -1 ? rest : rest.slice(0, nextTable);
  const names = [...section.matchAll(/^[ \t]*([A-Za-z0-9_-]+)[ \t]*=/gm)].map(m => m[1]);
  return names.filter(name => name !== 'default');
}

/**
 * The core's whole `[features]` table as `name -> [items]`, `default` included.
 *
 * `parseCoreDefaultFeatures` answers "what is directly in `default`", which is
 * not the same question as "what is ON". Cargo features are transitive:
 * `documents = ["modules", …]` turns `modules` on for anyone who enables
 * `documents`. A caller deciding whether some gate is compiled has to follow
 * those edges or it will read a gate as OFF while cargo has it ON — see
 * `resolveEnabledFeatures`.
 */
export function parseCoreFeatureGraph(coreToml) {
  const text = stripComments(coreToml);
  const header = text.match(/^[ \t]*\[features\][ \t]*$/m);
  if (!header) return new Map();
  const rest = text.slice(header.index + header[0].length);
  const nextTable = rest.search(/^[ \t]*\[[^[\]]+\][ \t]*$/m);
  const section = nextTable === -1 ? rest : rest.slice(0, nextTable);
  const graph = new Map();
  for (const match of section.matchAll(/^[ \t]*([A-Za-z0-9_-]+)[ \t]*=[ \t]*\[/gm)) {
    // `match[0]` ends on the `[` that opens the array, so its last index is
    // exactly where `readArray` must start scanning for the balanced close.
    const open = match.index + match[0].length - 1;
    graph.set(match[1], arrayItems(readArray(section, open)));
  }
  return graph;
}

/**
 * Every gate cargo has ON once `seeds` are enabled, following the graph.
 *
 * Two item shapes are deliberately NOT followed. `dep:foo` turns an optional
 * dependency on and `foo/bar` forwards a feature into a dependency; neither
 * names a gate in THIS crate, and a `#[cfg(feature = "…")]` here can only ever
 * read a local one. Following them would put `tinybus/modules` in the result
 * and let a caller believe a gate by that name exists.
 */
export function resolveEnabledFeatures(graph, seeds) {
  const enabled = new Set();
  const queue = [...seeds];
  while (queue.length > 0) {
    const name = queue.pop();
    if (name.startsWith('dep:') || name.includes('/')) continue;
    if (enabled.has(name)) continue;
    enabled.add(name);
    for (const item of graph.get(name) ?? []) queue.push(item);
  }
  return enabled;
}

/**
 * Parse `scripts/ci/product-features.txt`: one gate per line, `#` comments and
 * blank lines ignored. Mirrors `scripts/ci/product-features.sh` exactly — the
 * CI lanes build their `--features` list with that shell script while this
 * guard asserts against this function, so the two parsers must agree or a lane
 * could compile a different set than the one being checked.
 */
export function parseProductFeatures(text) {
  return text
    .split(/\r?\n/)
    .map(line => line.replace(/#.*/, '').trim())
    .filter(line => line.length > 0);
}

/**
 * Assertions 1 and 2: the shell forwards EXACTLY the product set, and every
 * product gate is a real core gate.
 *
 * This is the half of the guard that cannot pass vacuously. `diffForwarding`
 * below compares the shell against `[features] default`, which was sound while
 * `default` meant "everything the product ships" — but `default` is the
 * CONTRIBUTOR set now, and a subset check gets weaker every time that set
 * shrinks. Set EQUALITY against an explicit product list has no such property:
 * dropping a gate from the shell fails on `missing`, and adding one the
 * product never agreed to fails on `unexpected`.
 */
export function checkProductForwarding({
  productFeatures,
  coreFeatureNames,
  hostFeatureNames = [],
  shell,
  localGates = SHELL_RPC_LOCAL_GATES,
}) {
  const empty = { missing: [], unexpected: [], unknown: [] };
  if (shell === null) return { ok: false, reason: 'dependency-not-found', ...empty };
  if (shell.defaultFeatures) {
    // The shell would inherit `default`, which is now deliberately SMALLER
    // than the product set. That is a defect, not the benign "nothing to
    // drift" case it used to be.
    return { ok: false, reason: 'shell-inherits-defaults', ...empty };
  }
  const forwarded = new Set(shell.features);
  const product = new Set(productFeatures);
  const known = new Set([...coreFeatureNames, ...hostFeatureNames]);
  // In the product set, absent from the shell → compiled out of the shipped app.
  const missing = productFeatures.filter(gate => !forwarded.has(gate));
  // Forwarded by the shell but not in the product set → the product grew a
  // gate without anyone editing the file that says what the product is.
  // `openhuman-rpc`'s own gates (server, client, Jev ranker) are not core
  // gates and are exempt by name. Host gates explicitly listed in the product
  // file, such as os-keyring, still require shell forwarding.
  const unexpected = shell.features.filter(
    gate => !product.has(gate) && !Object.prototype.hasOwnProperty.call(localGates, gate)
  );
  // Named in the product set but not declared by core or a host → typo, or a gate
  // renamed/deleted without updating this list.
  const unknown = productFeatures.filter(gate => !known.has(gate));
  return {
    ok: missing.length === 0 && unexpected.length === 0 && unknown.length === 0,
    reason: null,
    missing,
    unexpected,
    unknown,
  };
}

export function formatProductReport(result, { productFeatures, shell }) {
  if (result.reason === 'dependency-not-found') {
    return 'FAIL: could not find the `openhuman-rpc` dependency in the shell manifest.\nThe guard cannot verify forwarding — fix the parser or the manifest.';
  }
  if (result.reason === 'shell-inherits-defaults') {
    return [
      'FAIL: the shell no longer sets `default-features = false` on `openhuman-rpc`.',
      'It would inherit `[features] default`, which is the CONTRIBUTOR set and is',
      'deliberately smaller than the product — voice, web3, documents, meet, contacts',
      'and crash-reporting would vanish from the shipped app.',
    ].join('\n');
  }
  const lines = [
    `Product gates (${productFeatures.length}, scripts/ci/product-features.txt): ${productFeatures.join(', ') || '(none)'}`,
    `Shell forwards (${shell.features.length}): ${shell.features.join(', ') || '(none)'}`,
  ];
  if (result.unknown.length > 0) {
    lines.push('', 'Product gates that are not declared in core or host `[features]` tables:');
    for (const gate of result.unknown) lines.push(`  - ${gate}`);
    lines.push('Either the name is a typo or the gate was renamed/deleted.');
  }
  if (result.missing.length > 0) {
    lines.push('', 'Product gates NOT forwarded by the desktop shell:');
    for (const gate of result.missing) lines.push(`  - ${gate}`);
    lines.push(
      '',
      'Each of these is compiled OUT of the shipped desktop app, silently.',
      'Add it to the `openhuman-rpc` features list in crates/openhuman-app/Cargo.toml.',
      'See #4901 (voice, 56 users) and #4918 (tokenjuice-treesitter).'
    );
  }
  if (result.unexpected.length > 0) {
    lines.push('', 'Gates the shell forwards that the product set does not list:');
    for (const gate of result.unexpected) lines.push(`  - ${gate}`);
    lines.push(
      '',
      'The shipped app would grow a domain that scripts/ci/product-features.txt',
      'does not claim. Either add it there (a product decision — the CI product',
      'lanes will then cover it too) or drop it from the shell.'
    );
  }
  if (result.ok) lines.push('', 'OK: the shell forwards exactly the product gate set.');
  return lines.join('\n');
}

/**
 * Compare the two lists.
 *
 * `allowlist` maps a gate name to the reason it is intentionally NOT forwarded.
 * An intentional exclusion must be explicit and carry a reason, so that
 * "deliberately excluded" and "forgotten" stop looking identical — which is the
 * ambiguity that let #4918 sit unnoticed.
 */
export function diffForwarding({ coreDefaults, shell, allowlist = {} }) {
  if (shell === null) {
    return { ok: false, reason: 'dependency-not-found', missing: [], stale: [], allowed: [] };
  }
  // Inheriting defaults means there is no forwarding list to drift.
  if (shell.defaultFeatures) {
    return { ok: true, reason: 'inherits-defaults', missing: [], stale: [], allowed: [] };
  }
  const forwarded = new Set(shell.features);
  const missing = [];
  const allowed = [];
  for (const gate of coreDefaults) {
    if (forwarded.has(gate)) continue;
    if (Object.prototype.hasOwnProperty.call(allowlist, gate)) allowed.push(gate);
    else missing.push(gate);
  }
  // A gate that is allow-listed AND forwarded is a contradiction: the allow-list
  // entry is stale and would mask a real drop if the gate were later removed.
  const stale = Object.keys(allowlist).filter(gate => forwarded.has(gate));
  return { ok: missing.length === 0 && stale.length === 0, reason: null, missing, stale, allowed };
}

export function formatReport(result, { coreDefaults, shell, allowlist = {} }) {
  if (result.reason === 'dependency-not-found') {
    return 'FAIL: could not find the `openhuman-rpc` dependency in the shell manifest.\nThe guard cannot verify forwarding — fix the parser or the manifest.';
  }
  if (result.reason === 'inherits-defaults') {
    return 'OK: the shell inherits the core default features (no `default-features = false`), so no forwarding is required.';
  }
  const lines = [
    `Core default gates (${coreDefaults.length}): ${coreDefaults.join(', ') || '(none)'}`,
    `Shell forwards (${shell.features.length}): ${shell.features.join(', ') || '(none)'}`,
  ];
  for (const gate of result.allowed) {
    lines.push(`  allowed: ${gate} — ${allowlist[gate]}`);
  }
  if (result.stale.length > 0) {
    lines.push('', 'Stale allow-list entries (gate is forwarded, so the entry is wrong):');
    for (const gate of result.stale) lines.push(`  - ${gate}`);
  }
  if (result.missing.length > 0) {
    lines.push('', 'Default-ON core gates NOT forwarded by the desktop shell:');
    for (const gate of result.missing) lines.push(`  - ${gate}`);
    lines.push(
      '',
      'Each of these is compiled OUT of the shipped desktop app, silently.',
      'Fix by adding the gate to the `openhuman-rpc` features list in',
      'crates/openhuman-app/Cargo.toml — or, if the exclusion is deliberate, add it to',
      'INTENTIONALLY_NOT_FORWARDED in scripts/ci/check-feature-forwarding.mjs',
      'with a reason. See #4901 (voice) and #4918 (tokenjuice-treesitter).'
    );
  }
  if (result.ok)
    lines.push('', 'OK: every default-ON core gate is forwarded to the desktop shell.');
  return lines.join('\n');
}

// ── the library chain: core → embed → tinyhumans → rpc → cli/tui (#6364) ──
//
// The shell is not the only manifest that re-declares the core's gates. The
// library layers and the other hosts forward them 1:1:
//
//   openhuman-embed       <gate> = ["openhuman-core/<gate>"]
//   openhuman-tinyhumans  <gate> = ["openhuman-embed/<gate>"]
//   openhuman-rpc         <gate> = ["openhuman-tinyhumans/<gate>"]
//   openhuman-cli         <gate> = ["openhuman-rpc/<gate>"]
//   openhuman-tui         <gate> = ["openhuman-rpc/<gate>"]
//
// (The desktop shell forwards on its `openhuman-rpc` dependency line instead
// of a features table; `checkProductForwarding` covers it.)
//
// Nothing enforced those three lists, and they fail in both directions:
//
//   - A gate REMOVED from the core and left in a layer is a hard cargo error
//     ("package openhuman-cli depends on openhuman with feature peripheral-rpi
//     but openhuman does not have that feature") — loud, but only once someone
//     builds that crate, and it reads as a dependency problem rather than
//     drift. That is #6360.
//   - A gate ADDED to the core and forgotten by a layer fails SILENTLY. The
//     product lanes pass `--features "$(scripts/ci/product-features.sh)"` to
//     `openhuman-cli`, where the name still resolves, so CI stays green while
//     the gate is off for every embedder.
//
// Same failure shape as #4901/#4918 one layer down, so it gets the same
// treatment: an explicit list, and an exclusion that must carry a reason.

/**
 * Core gates a layer deliberately does NOT carry, mapped to why.
 *
 * Keyed by the crate that omits the gate. Like `INTENTIONALLY_NOT_FORWARDED`,
 * the reason string is the whole point: it is what lets a reviewer tell
 * "excluded on purpose" from "forgotten" without going archaeology.
 */
export const CHAIN_GATES_NOT_FORWARDED = {
  'openhuman-tinyhumans': {
    profiles: 'The headless ProfileRuntime API belongs to openhuman-embed; the TinyHumans layer does not expose a standalone profiles gate. Its channels gate already enables embed profiles for channel relays.',
    testkit:
      'Test scaffolding for the session testkit is only used by embed-local tests and is not a TinyHumans or host runtime capability.',
  },
  'openhuman-embed': {
    'test-keyring-consent':
      'Answers keyring prompts in the in-process integration tests only; the CLI, embed and tinyhumans enable it on their core dev-dependencies, and no host or product build may (see checkTestOnlyGatesIsolation).',
    'rss-bench':
      'Library-side hook for the embedded-RSS benchmark (#5046). Its binaries live in tinyhumansai/openhuman-benchmarks (`profile/`, #6944), which enables the core gate directly; no host in this repository turns it on.',
  },
};

/**
 * Gates a crate declares that belong to it alone, mapped to why.
 *
 * These have no twin upstream, so the chain check would otherwise read them as
 * a stale forward of a deleted core gate — the exact #6360 symptom it exists to
 * catch. An entry here says "this one is local by design".
 */
export const CHAIN_LOCAL_GATES = {
  'openhuman-embed': {
    profiles: 'The in-process ProfileRuntime facade is implemented in openhuman-embed and has no core gate; channels also enables it for profile relays.',
    testkit:
      'Test-only session-store scaffolding for embed tests; it does not enable a runtime or product capability.',
  },
  'openhuman-tinyhumans': {
    jev: 'This crate owns the gate: the Jev-backed `tool_search` ranker (`tinytools-jev` over the TinyHumans System One proxy).',
  },
  'openhuman-rpc': {
    'os-keyring': 'Host-owned native secret storage and master-key providers; the core exposes only install ports.',
    'http-client':
      'The authenticated JSON-RPC HTTP client (`post_json_rpc`); transport code this crate owns, with no core twin.',
    server:
      "The core's JSON-RPC server (router, Socket.IO, listener) and the shared host boot; lives only in this crate.",
    'session-store':
      'The on-disk session store (`session_store`) behind the TinyAgents port; a host-side provider, not a core gate.',
  },
  'openhuman-cli': {
    'bin-tools': 'CLI argument parsing + logger init for the `openhuman-fleet` binary.',
    'linked-modules':
      'Local development only: links module implementation crates into this binary through `openhuman-modules-linked`. Never a product gate (see checkLinkedModulesIsolation).',
  },
};

/** The non-product feature that links module implementations, and its crate. */
export const LINKED_MODULES_FEATURE = 'linked-modules';
export const LINKED_MODULES_CRATE = 'openhuman-modules-linked';

/**
 * `linked-modules` is a local-development gate and must never ship. Returns a
 * list of human-readable violations:
 *
 *   * it appears in the product feature set (`product-features.txt`), which the
 *     CI product lanes pass to cargo and the app must forward;
 *   * the desktop app manifest names the gate or the bridge crate at all;
 *   * the CLI's `default` features enable it (a bare `cargo build` would link
 *     every module).
 */
export function checkLinkedModulesIsolation({ productFeatures, shellToml, cliFeatures }) {
  const violations = [];
  if (productFeatures.includes(LINKED_MODULES_FEATURE)) {
    violations.push(`${LINKED_MODULES_FEATURE} is listed in the product feature set`);
  }
  const shell = stripComments(shellToml);
  for (const needle of [LINKED_MODULES_FEATURE, LINKED_MODULES_CRATE]) {
    if (shell.includes(needle)) {
      violations.push(`the desktop app manifest names \`${needle}\``);
    }
  }
  const defaults = cliFeatures.get('default') ?? [];
  if (defaults.includes(LINKED_MODULES_FEATURE)) {
    violations.push(`the CLI's default features enable ${LINKED_MODULES_FEATURE}`);
  }
  return violations;
}

/**
 * Gates for test builds only: `e2e-test-support` (the E2E apps' test RPCs and
 * keyring prompt answers) and `test-keyring-consent` (keyring prompt answers
 * for the in-process integration tests, enabled on dev-dependencies only).
 */
export const TEST_ONLY_GATES = ['e2e-test-support', 'test-keyring-consent'];

/**
 * The test-only gates must never ship. Returns human-readable violations: a
 * test-only gate in the product feature set, or reached from any crate's
 * `default` features (transitively, so a default that turns on another gate
 * that turns one on is caught too). `featureTables` maps a crate name to its
 * parsed `[features]` table.
 */
export function checkTestOnlyGatesIsolation({ productFeatures, featureTables }) {
  const violations = [];
  for (const gate of TEST_ONLY_GATES) {
    if (productFeatures.includes(gate)) {
      violations.push(`${gate} is listed in the product feature set`);
    }
    for (const [crate, table] of Object.entries(featureTables)) {
      if (resolveEnabledFeatures(table, ['default']).has(gate)) {
        violations.push(`${crate}'s default features enable ${gate}`);
      }
    }
  }
  return violations;
}

/**
 * Host crates whose `default` may leave a core default gate off, gate -> why.
 */
export const HOST_DEFAULT_EXCEPTIONS = {
  'openhuman-tui': {
    'http-server': 'The TUI drives the core in-process and never serves JSON-RPC over HTTP.',
    'inbound-queues':
      'The TUI runs no channel listeners, so inbound events take the direct triage path; the queues are not shipped in the TUI build.',
  },
};

/**
 * Every gate in the core's `[features] default` must be ON in each host's own
 * `default` (directly or through another gate), unless `exceptions` names it
 * for that host. Hosts depend on `openhuman-rpc` with `default-features =
 * false`, so their `default` is exactly the set a plain `cargo build` of the
 * host ships. Returns human-readable violations, stale exceptions included.
 */
export function checkHostDefaultParity({ coreDefault, featureTables, exceptions = HOST_DEFAULT_EXCEPTIONS }) {
  const violations = [];
  for (const [crate, table] of Object.entries(featureTables)) {
    if (!table.has('default')) {
      violations.push(`${crate} declares no default features`);
      continue;
    }
    const enabled = resolveEnabledFeatures(table, ['default']);
    const allowed = exceptions[crate] ?? {};
    for (const gate of coreDefault) {
      if (!enabled.has(gate) && !(gate in allowed)) {
        violations.push(`${crate}'s default features do not enable the core default gate ${gate}`);
      }
    }
    for (const gate of Object.keys(allowed)) {
      if (!coreDefault.includes(gate)) {
        violations.push(`${crate}'s exception for ${gate} is stale: ${gate} is not a core default gate`);
      } else if (enabled.has(gate)) {
        violations.push(`${crate}'s exception for ${gate} is stale: its default enables it`);
      }
    }
  }
  return violations;
}

/**
 * The `[features]` table of any manifest, as `name -> [items]`.
 *
 * Same scanner as `parseCoreFeatureGraph` (which now delegates here) — the
 * shape is not core-specific, and the chain check reads three more manifests
 * with it.
 */
export function parseFeatureTable(toml) {
  return parseCoreFeatureGraph(toml);
}

/**
 * Assertion 4: one link of the chain forwards its sources' gates.
 *
 * `sources` are the crates this one sits on top of:
 *
 *   `{ crate, gates, required: true }`  — every gate must be declared here and
 *      must forward to `<crate>/<gate>`. That is core → embed, embed →
 *      tinyhumans, tinyhumans → rpc, rpc → cli and rpc → tui.
 *   `{ crate, gates, required: false }` — only gates this crate ALREADY
 *      declares have to carry the forward: for a crate that forwards to a
 *      second parent only where that parent has the gate.
 *
 * A forward is checked by TARGET, not just by name: a gate declared as
 * `voice = ["openhuman-core/web3"]` is as broken as a missing one and looks
 * identical to a name-only check.
 */
export function diffChainForwarding({
  crate,
  features,
  sources,
  notForwarded = {},
  localGates = {},
}) {
  const declared = new Set([...features.keys()].filter(name => name !== 'default'));
  const missing = [];
  const misrouted = [];
  const allowed = [];
  for (const source of sources) {
    for (const gate of source.gates) {
      if (gate === 'default') continue;
      if (!declared.has(gate)) {
        // Only a required source can be missing from here: an optional source
        // (tinyhumans → cli) says nothing about gates this crate never took.
        if (!source.required) continue;
        if (Object.prototype.hasOwnProperty.call(notForwarded, gate)) allowed.push(gate);
        else missing.push({ gate, source: source.crate });
        continue;
      }
      const forward = `${source.crate}/${gate}`;
      if (!(features.get(gate) ?? []).includes(forward)) {
        misrouted.push({ gate, source: source.crate, expected: forward });
      }
    }
  }
  // A forward to a gate the crate below does not declare. This is the #6360
  // error verbatim — cargo refuses it — but it surfaces there as a dependency
  // resolution failure on whoever builds that crate first, with nothing naming
  // it as forwarding drift. Catching it here says what it is.
  const dangling = [];
  for (const gate of declared) {
    for (const item of features.get(gate) ?? []) {
      const slash = item.indexOf('/');
      if (slash === -1) continue;
      const source = sources.find(candidate => candidate.crate === item.slice(0, slash));
      if (!source) continue;
      const target = item.slice(slash + 1);
      if (!source.gates.includes(target)) dangling.push({ gate, item });
    }
  }
  const upstream = new Set(sources.flatMap(source => source.gates));
  // Declared here, in no source, and not claimed as local: either a gate the
  // core dropped (the #6360 shape) or a local gate nobody documented.
  const unknown = [...declared].filter(
    gate =>
      !upstream.has(gate) && !Object.prototype.hasOwnProperty.call(localGates, gate)
  );
  // A "local" gate an upstream crate now declares is no longer local, and the
  // entry would hide a genuinely missing forward for it. One this crate has
  // since dropped is stale for the opposite reason: it describes nothing, and
  // would silently excuse a gate by that name the day one reappears.
  const staleLocal = Object.keys(localGates).filter(
    gate => upstream.has(gate) || !declared.has(gate)
  );
  // Mirrors `diffForwarding`'s stale check, in both directions: an exclusion
  // for a gate that IS carried here is wrong and would mask the day it gets
  // dropped, and an exclusion for a gate no source declares any more excuses a
  // name that no longer exists — it also stops appearing in the `allowed:`
  // report, so nothing draws attention to it.
  const requiredUpstream = new Set(
    sources.filter(source => source.required).flatMap(source => source.gates)
  );
  const staleExclusion = Object.keys(notForwarded).filter(
    gate => declared.has(gate) || !requiredUpstream.has(gate)
  );
  return {
    ok:
      missing.length === 0 &&
      misrouted.length === 0 &&
      dangling.length === 0 &&
      unknown.length === 0 &&
      staleLocal.length === 0 &&
      staleExclusion.length === 0,
    crate,
    missing,
    misrouted,
    dangling,
    unknown,
    staleLocal,
    staleExclusion,
    allowed,
  };
}

export function formatChainReport(result, { notForwarded = {} } = {}) {
  const lines = [`${result.crate}:`];
  for (const gate of result.allowed) {
    lines.push(`  allowed: ${gate} — ${notForwarded[gate]}`);
  }
  if (result.missing.length > 0) {
    lines.push('', `Gates ${result.crate} does not forward:`);
    for (const { gate, source } of result.missing) lines.push(`  - ${gate} (declared by ${source})`);
    lines.push(
      '',
      `Add \`${result.missing[0].gate} = ["${result.missing[0].source}/${result.missing[0].gate}"]\` to that crate's [features] table,`,
      'or, if the omission is deliberate, add it to CHAIN_GATES_NOT_FORWARDED in',
      'scripts/lib/feature-forwarding.mjs with a reason. A gate missing here is off',
      'for every embedder while the CLI product lanes still resolve the name.'
    );
  }
  if (result.misrouted.length > 0) {
    lines.push('', `Gates ${result.crate} declares but does not forward to their source:`);
    for (const { gate, expected } of result.misrouted) lines.push(`  - ${gate} (expected "${expected}")`);
  }
  if (result.dangling.length > 0) {
    lines.push('', `Forwards from ${result.crate} to a gate that no longer exists:`);
    for (const { gate, item } of result.dangling) lines.push(`  - ${gate} -> "${item}"`);
    lines.push(
      '',
      'cargo rejects this outright ("depends on <crate> with feature <gate> but',
      '<crate> does not have that feature"), but only for whoever builds that crate',
      'first, and it reads as a dependency problem rather than forwarding drift (#6360).'
    );
  }
  if (result.unknown.length > 0) {
    lines.push('', `Gates ${result.crate} declares that no crate below it has:`);
    for (const gate of result.unknown) lines.push(`  - ${gate}`);
    lines.push(
      '',
      'Either the gate was removed from the core and this forward is stale (#6360:',
      'a `cargo check` error, not a gate check), or it is local to this crate and',
      'belongs in CHAIN_LOCAL_GATES with a reason.'
    );
  }
  if (result.staleLocal.length > 0) {
    lines.push(
      '',
      `Stale CHAIN_LOCAL_GATES entries (a crate below now declares the gate, or ${result.crate} no longer does):`
    );
    for (const gate of result.staleLocal) lines.push(`  - ${gate}`);
  }
  if (result.staleExclusion.length > 0) {
    lines.push(
      '',
      'Stale CHAIN_GATES_NOT_FORWARDED entries (the gate IS forwarded, or no crate below declares it any more):'
    );
    for (const gate of result.staleExclusion) lines.push(`  - ${gate}`);
  }
  if (result.ok) lines.push(`  OK: forwards every gate of the crates below it.`);
  return lines.join('\n');
}

/**
 * The gates a host must forward from `openhuman-rpc`: rpc's gates minus its
 * own local ones (`http-client`, `server`, `session-store`). A host turns those
 * on on its dependency line when it needs them; they are not product gates and
 * there is nothing to forward.
 */
export function rpcForwardedGates(rpcFeatures) {
  const local = CHAIN_LOCAL_GATES['openhuman-rpc'] ?? {};
  return [...rpcFeatures.keys()].filter(
    name => name !== 'default' && (name === 'os-keyring' || !Object.prototype.hasOwnProperty.call(local, name))
  );
}
