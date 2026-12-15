//! Published TinySecurity admission pins copied verbatim from v0.21.2/checksum.toml.
//!
//! `LoadPolicy::Eager` is the "load at boot" policy (the issue calls it Boot): a missing
//! security module changes behaviour, so it must be serving before the first request.
use crate::modules::types::{LoadPolicy, ModuleRecord, PlatformAsset, SourceSpec};

pub(crate) const TINYSECURITY: ModuleRecord = ModuleRecord {
    id: "tinysecurity",
    description: "Native security policy and durable approval tool grants",
    bus_name: tinysecurity_bus::names::INTERFACE,
    object_path: tinysecurity_bus::names::OBJECT_PATH,
    version: "0.21.2",
    release_url: "https://github.com/tinyhumansai/tinysecurity/releases/tag/v0.21.2",
    assets: &[
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinysecurity-module-0.21.2-ubuntu-24.04-x86_64.tar.gz",
            sha256: "02dc0e0768f444725c81f6c8770aa28ea74833248e4c0138266faf0bd20d375f",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinysecurity-module-0.21.2-ubuntu-24.04-arm64.tar.gz",
            sha256: "aee7dcd498a2bc04f93cc16e214eef22ff3cb7e3ed1f0f5813ae9d44816c9fbd",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinysecurity-module-0.21.2-ubuntu-22.04-x86_64.tar.gz",
            sha256: "98c2da0c4a30b0d458d33ae742420addec97e7f1e6d24d0c4b5cde696ad8afcc",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinysecurity-module-0.21.2-ubuntu-22.04-arm64.tar.gz",
            sha256: "91f0e3b98bb302f2d1f9d5f1d27e2e42c3b768496fa6c236ba3e28e5da389545",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinysecurity-module-0.21.2-macos-26-arm64.tar.gz",
            sha256: "5498c88c629540dcf00445cf8c97070ca816f095e6cad0232435fd8402b1bd68",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinysecurity-module-0.21.2-macos-26-x86_64.tar.gz",
            sha256: "1293d299b5af352567f43f59fdcb2e43bb94145712788b97d9ebda1164444beb",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinysecurity-module-0.21.2-macos-15-arm64.tar.gz",
            sha256: "479ee242c9c5982df4abccc4db67287ec7aaef0a5e7fa0a21281b629b97548b9",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinysecurity-module-0.21.2-macos-15-x86_64.tar.gz",
            sha256: "37bb53ace7184995a0bae4145a5f516c3467e90cbc56fef602329f44fe53dafc",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinysecurity-module-0.21.2-windows-2025-x86_64.zip",
            sha256: "162d666fb519e7f34dfa1213521e9d9de4c4e2ada02d5fcdd5bc08d61af4d8ee",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinysecurity-module-0.21.2-windows-2022-x86_64.zip",
            sha256: "52ef1135c094b81da72e86546055ca9bdb777208c9de00ed56daab04f88da5dc",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinysecurity-module-0.21.2-windows-11-arm64.zip",
            sha256: "7020fe672e632acc742392d43774b522d53e74acdb806e43da96c0b1a60976b9",
            library_sha256: None,
        },
    ],
    load: LoadPolicy::Eager,
    source: SourceSpec {
        submodule: "tinysecurity",
        manifest: "crates/tinysecurity-module/Cargo.toml",
        package: "tinysecurity-module",
        lib_name: "tinysecurity_module",
        features: &[],
    },
};
