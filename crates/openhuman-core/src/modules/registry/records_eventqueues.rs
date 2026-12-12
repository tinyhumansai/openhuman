//! Registry record for the `tinyeventqueues` module.

use crate::modules::types::{LoadPolicy, ModuleRecord, PlatformAsset, SourceSpec};

/// The `tinyeventqueues` module: durable inbound event queues. It persists,
/// deduplicates, filters and paces inbound events (Composio triggers, agent
/// webhooks) on the host's storage, loaded on first ingest, and calls the
/// host back (`Deliver`, `ClassifySalience`) to run triage.
pub(crate) const TINYEVENTQUEUES: ModuleRecord = ModuleRecord {
    id: "tinyeventqueues",
    description: "Durable inbound event queues: dedupe, filtering, pacing and retry before triage",
    bus_name: tinyeventqueues_bus::INTERFACE,
    object_path: tinyeventqueues_bus::OBJECT_PATH,
    version: "0.2.5",
    release_url: "https://github.com/tinyhumansai/tinyeventqueues/releases/tag/v0.2.5",
    assets: &[
        PlatformAsset {
            host_key: "archlinux-rolling-x86_64",
            archive: "tinyeventqueues-0.2.5-archlinux-rolling-x86_64.tar.gz",
            sha256: "822a9f15a83e6266960e018f8c9179bea6d02a643b57a6e1fb57952bcfbc38bd",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinyeventqueues-0.2.5-fedora-43-arm64.tar.gz",
            sha256: "8f6deeebe6dcc6002ecb047affdf774c5bcb9cd9c0344422a4477ffbd252f696",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinyeventqueues-0.2.5-fedora-43-x86_64.tar.gz",
            sha256: "88ea25edc6078823df12dbc79337dc49e6e78780ddbd8c1e1cf2ba18ca7fedeb",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinyeventqueues-0.2.5-fedora-44-arm64.tar.gz",
            sha256: "27080252cbd24e9249d6645fda79c6677134f467261363f6a8e76f5a8a148687",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinyeventqueues-0.2.5-fedora-44-x86_64.tar.gz",
            sha256: "986e570a0e2a767ed37d99bcaea8a497019d3d376ab46aa498f5ebaf1717b161",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinyeventqueues-0.2.5-macos-15-arm64.tar.gz",
            sha256: "b15c7e01d7e5a429fbab42ed4ccce8a8709a2c98c37b0863dc1e7d87da6ce32e",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinyeventqueues-0.2.5-macos-15-x86_64.tar.gz",
            sha256: "e7518b8b79ec1ea3c016c00dab576974b2cd01d33e25e55c53ef2bf716bc8f56",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinyeventqueues-0.2.5-macos-26-arm64.tar.gz",
            sha256: "93d205816f36918a810b5e9ad38611097b59a3a013c122830ff2f5691301cf7f",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinyeventqueues-0.2.5-macos-26-x86_64.tar.gz",
            sha256: "f245784659bac0a6e6136f79980a416c99f91dc977479bff86453c5802b35464",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinyeventqueues-0.2.5-ubuntu-22.04-arm64.tar.gz",
            sha256: "2895a8b2efe34925e2c75cfb3e50abbcd03773fc4decfeba99b0e73513878a71",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinyeventqueues-0.2.5-ubuntu-22.04-x86_64.tar.gz",
            sha256: "6328d9a35f63af25f01e583405cc983153f4b4511f1c20109ae83e308bf75a6c",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinyeventqueues-0.2.5-ubuntu-24.04-arm64.tar.gz",
            sha256: "1a961c79712cdf26c73c50fe5702378bf22f33705f310f81bf5b949ad4bd0e0e",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinyeventqueues-0.2.5-ubuntu-24.04-x86_64.tar.gz",
            sha256: "256934ee664de4958f000e944f43ff477041a908746485fae2026bf6c67a3320",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinyeventqueues-0.2.5-windows-11-arm64.zip",
            sha256: "08fbf01e8d99ac5482d60243f3a9e6ab4fd9ff79c42751d3266ee5067cd1d674",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinyeventqueues-0.2.5-windows-2022-x86_64.zip",
            sha256: "e086abe3f97c4dcde686e1a3cecac63f9a05120f733cfb7076bbc045abe52877",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinyeventqueues-0.2.5-windows-2025-x86_64.zip",
            sha256: "e679b175f732f2f831a81a7cf404a1a5d69fd348a6f89b172277d00cee521bf0",
            library_sha256: None,
        },
    ],
    load: LoadPolicy::Lazy,
    source: SourceSpec {
        submodule: "tinyeventqueues",
        manifest: "crates/tinyeventqueues/Cargo.toml",
        package: "tinyeventqueues",
        lib_name: "tinyeventqueues",
        features: &[],
    },
};
