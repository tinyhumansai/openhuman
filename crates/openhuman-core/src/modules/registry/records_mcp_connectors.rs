//! Registry records for the `tinymcp` and `tinyconnectors` modules.

use crate::modules::types::{LoadPolicy, ModuleRecord, PlatformAsset, SourceSpec};

/// The `tinymcp` module: the Model Context Protocol client.
///
/// Owns both transports (Streamable HTTP and a subprocess over stdio), the
/// statically declared server set a host puts in its own configuration, the
/// dynamic registry of user-installed servers with its SQLite store, the
/// reconnect supervisor, the browser sign-in flow, and the write-audit log.
///
/// Lazy, because dialing an MCP server is something most sessions never do: a
/// host with no installed servers and no configured ones would otherwise pay a
/// download and a `dlopen` for a capability it never reaches. That differs from
/// the module's own `lazy = false` export hint, which speaks for a host whose
/// servers should be connected the moment it comes up — this host decides when
/// that moment is, and does so on the first ask.
///
/// **What stays out of the module is host policy**, and the split is the same
/// one the contract's own documentation draws: the prompt-injection scan over
/// remote tool definitions, the `mcp_clients` RPC surface, the
/// agent-facing tools, and the proxy *scoping* decision all belong to this
/// application's threat model, not to a protocol client. `tinymcp-bus` carries
/// the vocabulary; this table says which bytes may speak it.
pub(crate) const TINYMCP: ModuleRecord = ModuleRecord {
    id: "tinymcp",
    description: "Model Context Protocol client: transports, registry, and the write-audit log",
    bus_name: tinymcp_bus::names::INTERFACE,
    object_path: tinymcp_bus::names::OBJECT_PATH,
    version: "0.20.7",
    release_url: "https://github.com/tinyhumansai/tinymcp/releases/tag/v0.20.7",
    assets: &[
        PlatformAsset {
            host_key: "archlinux-rolling-arm64",
            archive: "tinymcp-0.20.7-archlinux-arm64.tar.gz",
            sha256: "52d58b47dc049883fc38d4061b9c3d0e428a0802bdd5f9311c3cbf4a0cced144",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-rolling-x86_64",
            archive: "tinymcp-0.20.7-archlinux-x86_64.tar.gz",
            sha256: "4dda0d6be56874158d088e09d32670b144c0a76b0e0beb04e27e441535d15142",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinymcp-0.20.7-fedora-43-arm64.tar.gz",
            sha256: "772b17bf751b70396de6054aecc79b39979dbd5660c6055ba5ce62edfd3c3db1",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinymcp-0.20.7-fedora-43-x86_64.tar.gz",
            sha256: "4350f41ebb2cd7c27c6c85cf666521611effd88c67411cb5385602652dc0a5a9",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinymcp-0.20.7-fedora-44-arm64.tar.gz",
            sha256: "e22ce2f5c01d12c6cf4b78d705512e60fca53a6b9e1e0e660948d827887f7b66",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinymcp-0.20.7-fedora-44-x86_64.tar.gz",
            sha256: "2da4fc37e80ff2eedb474f5b34b9ea6b3dedde5d63b9cf78ea4219a91c73f80a",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinymcp-0.20.7-macos-15-arm64.tar.gz",
            sha256: "96efbb3eea7345283b231efb4f00fa6547f77dbced8517f93fa42c15b39cd560",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinymcp-0.20.7-macos-15-x86_64.tar.gz",
            sha256: "2e1bdd7ea32ff4bebc2b52ccb82f84cfc73144823fab0ef6caecff2b3aa2cdd6",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinymcp-0.20.7-macos-26-arm64.tar.gz",
            sha256: "277a3ac228eda959d0cc2bbce8be821cedb3cdf5b34a12416a01163471fe3e82",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinymcp-0.20.7-macos-26-x86_64.tar.gz",
            sha256: "8bb28763903ff221ceedfa1d397c7b49dcafa1ec268174575f62243ba643ee2a",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinymcp-0.20.7-ubuntu-22.04-arm64.tar.gz",
            sha256: "2fa08482db5fcc34201bbbdaa8b584db285542b0741e40d5fc9c50399dc000a6",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinymcp-0.20.7-ubuntu-22.04-x86_64.tar.gz",
            sha256: "f29fe3e743a6c47b29fa314abad2ac82cc95618e03e03cf7b0fe5df46f14d008",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinymcp-0.20.7-ubuntu-24.04-arm64.tar.gz",
            sha256: "8931341c7fa83f78c41c177d0ab1019bce04bf4f8446f373c8d40b2e94150309",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinymcp-0.20.7-ubuntu-24.04-x86_64.tar.gz",
            sha256: "3acea494738ba99acecbe20c63191710e1366861b4d7075e05df5e6aaefd0337",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinymcp-0.20.7-windows-11-arm64.zip",
            sha256: "7304e873eab02ab078195ea7bf26c7b42312eb300a49ff45233ad49840ea7486",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinymcp-0.20.7-windows-2022-x86_64.zip",
            sha256: "c32f4b356644bf8ae54a8453abcb761dbce14dc693e3662ee6e719daf7288974",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinymcp-0.20.7-windows-2025-x86_64.zip",
            sha256: "1fb2b3261291c056ccda0af4f04e4752818439d7b6a5e18c41169f2fc8c67a9e",
            library_sha256: None,
        },
    ],
    load: LoadPolicy::Lazy,
    source: SourceSpec {
        submodule: "tinymcp",
        manifest: "crates/tinymcp/Cargo.toml",
        package: "tinymcp",
        lib_name: "tinymcp",
        features: &[],
    },
};

pub(crate) const TINYCONNECTORS: ModuleRecord = ModuleRecord {
    id: "tinyconnectors",
    description: "OAuth connector integrations: accounts, actions, and triggers",
    bus_name: tinyconnectors_bus::names::INTERFACE,
    object_path: tinyconnectors_bus::names::OBJECT_PATH,
    version: "0.23.0",
    release_url: "https://github.com/tinyhumansai/tinyconnectors/releases/tag/v0.23.0",
    assets: &[
        PlatformAsset {
            host_key: "archlinux-arm64",
            archive: "tinyconnectors-0.23.0-archlinux-arm64.tar.gz",
            sha256: "9c693f1dd0c72582d28a9f6996d7e2cf7d464554eb1674852672d97bfc3bd522",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-x86_64",
            archive: "tinyconnectors-0.23.0-archlinux-x86_64.tar.gz",
            sha256: "bb5ad88c1dcfff3cd45775a2c87f1d455d7c8aab9954dd42dafdae1cb449bdfe",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinyconnectors-0.23.0-fedora-43-arm64.tar.gz",
            sha256: "8fb689df5c0aac2c590255f847cbf6ce0c1f0743f440a1b178aa67008d08cda5",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinyconnectors-0.23.0-fedora-43-x86_64.tar.gz",
            sha256: "1af01b1e5f44ea8c3da4faeb6642ff9def9a8e2c7123470470c3d9fbfadbbe22",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinyconnectors-0.23.0-fedora-44-arm64.tar.gz",
            sha256: "c5e293ed41ec8484b1b10046b62c8a30a70ec54e3cd992fa9a947f729e9d54cd",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinyconnectors-0.23.0-fedora-44-x86_64.tar.gz",
            sha256: "ee74e00aca3c953dedc92edca384ee4dd02402264d39b39f3aa076e474d9c447",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinyconnectors-0.23.0-macos-15-arm64.tar.gz",
            sha256: "3df1d5e811ab7089d2671a1ae2ec1f0740a3e77b4e480207913f9a37bad33e4e",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinyconnectors-0.23.0-macos-15-x86_64.tar.gz",
            sha256: "3e95ee2253345f90dc4be789dd093a89d3ba5da8eeb56bcf83f536af81a0655a",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinyconnectors-0.23.0-macos-26-arm64.tar.gz",
            sha256: "1e81ed0cbadd520bf22b15fd139dbf8cbc953052dfec9f1073b8d1693340e28c",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinyconnectors-0.23.0-macos-26-x86_64.tar.gz",
            sha256: "6474ba0affc6002b12c37dd2b054b6bd29e38f53712330968994a1318bdac722",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinyconnectors-0.23.0-ubuntu-22.04-arm64.tar.gz",
            sha256: "fa7ba6f67a8206f5f366ae4586bf53ef21305f8bb2201acc0d3c8db1eda821d4",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinyconnectors-0.23.0-ubuntu-22.04-x86_64.tar.gz",
            sha256: "a79d594b091ad942673f970104e6bc6d096bd2af572d872fa9ad8a898dac8dbe",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinyconnectors-0.23.0-ubuntu-24.04-arm64.tar.gz",
            sha256: "fdd54195084444c21bcbad0c5e17955920cb44df0283b602f6a7d2016e7b8d9c",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinyconnectors-0.23.0-ubuntu-24.04-x86_64.tar.gz",
            sha256: "875bae144e7427910f8203efbe9d1e089c0474580c283a8f0bc48507ff4c87aa",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinyconnectors-0.23.0-windows-11-arm64.zip",
            sha256: "b869f1c5aeb102802b2ca7634231b67b2441bcf42413b759a6c92e9cd83f4752",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinyconnectors-0.23.0-windows-2022-x86_64.zip",
            sha256: "50b3f5bd5a1eb5ab0b375dc9841827db58091c6a3bad10d581c1617fa08eaad7",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinyconnectors-0.23.0-windows-2025-x86_64.zip",
            sha256: "35eb55252ce1376437278e77ee201fc6c6a7b149e75eee71b74acdb054ce3b0b",
            library_sha256: None,
        },
    ],
    // Lazy: a user with no connected accounts should not pay to load it, and
    // most sessions never touch a connector. Safe even signed out — the module
    // loads without configuration and still answers the capability members.
    load: LoadPolicy::Lazy,
    source: SourceSpec {
        submodule: "tinyconnectors",
        manifest: "crates/tinyconnectors/Cargo.toml",
        package: "tinyconnectors",
        lib_name: "tinyconnectors",
        features: &[],
    },
};
