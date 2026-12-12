//! TinySearch web-search module. Published digests are added only from its
//! release manifest.
use crate::modules::types::{LoadPolicy, ModuleRecord, PlatformAsset, SourceSpec};

pub(crate) const TINYSEARCH: ModuleRecord = ModuleRecord {
    id: "tinysearch",
    description:
        "Web search, grounded answers and page contents across providers through TinySearch",
    bus_name: tinysearch_bus::names::INTERFACE,
    object_path: tinysearch_bus::names::OBJECT_PATH,
    version: "0.5.8",
    release_url: "https://github.com/tinyhumansai/tinysearch/releases/tag/v0.5.8",
    // Verbatim from the published v0.5.6 checksum.toml; the same host set as
    // the other native modules (macOS, Ubuntu, Windows).
    assets: &[
        PlatformAsset {
            host_key: "archlinux-arm64",
            archive: "tinysearch-0.5.8-archlinux-arm64.tar.gz",
            sha256: "a37595b5b41f51112433f5f171abd6fc52df73c110d10f49c91a27e6b717b19b",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-x86_64",
            archive: "tinysearch-0.5.8-archlinux-x86_64.tar.gz",
            sha256: "ec672595cf2f70c0206f9754b8a6b0d12e3851796eb6f215338b250af19179ba",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinysearch-0.5.8-fedora-43-arm64.tar.gz",
            sha256: "e1ed0e7077d8cbfc53d26f1b10793b2da7386df181eab53211c54c01d675ea71",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinysearch-0.5.8-fedora-43-x86_64.tar.gz",
            sha256: "998a0cd7825ed20239d1b5a1cb793c6c51b77d6c933460e897975ecbb2e16652",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinysearch-0.5.8-fedora-44-arm64.tar.gz",
            sha256: "414e2d46913aa16ec827e93f123d08fe9ca09f1f0cfb4a541874e47be4139e43",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinysearch-0.5.8-fedora-44-x86_64.tar.gz",
            sha256: "0dd9b70d00591ee0c32e6487a189db91e6580ecba59f271799c6e3ca0ec1f13e",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinysearch-0.5.8-macos-15-arm64.tar.gz",
            sha256: "7549c7b9264ea99f472c173bec4bfcfb001a3919e9a8048c9271a012373de980",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinysearch-0.5.8-macos-15-x86_64.tar.gz",
            sha256: "e3a1926c47ad997947239da12cfd9f833c8fd124bd2176bf96fca5530b437ef9",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinysearch-0.5.8-macos-26-arm64.tar.gz",
            sha256: "aafe8c6392f409f7f7bfa97307d5b2ebb8cb721194b23af976990796e7dce0f5",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinysearch-0.5.8-macos-26-x86_64.tar.gz",
            sha256: "973f0dc7a5ec45c69dea651526a5515c6635ef5d0ae28349b9cef82c4ef66bde",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinysearch-0.5.8-ubuntu-22.04-arm64.tar.gz",
            sha256: "93d8ad6cb4c8f715301d6f51ee12be6aa1fe211e741d83549a26d44c1416a407",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinysearch-0.5.8-ubuntu-22.04-x86_64.tar.gz",
            sha256: "06839f63cc2aa2fa28e82caf32d8007391557906fbf78f7f36f59b9134e2f0ef",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinysearch-0.5.8-ubuntu-24.04-arm64.tar.gz",
            sha256: "830f006f37a2f2c59faa0f693cc8f5d454e1ce54ddad8eed8ffcd01c3518f83e",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinysearch-0.5.8-ubuntu-24.04-x86_64.tar.gz",
            sha256: "bf82d1eddffd9c6ff7e500aa6ada50877e4a106163c9b2e3420617885f27bb7d",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinysearch-0.5.8-windows-11-arm64.zip",
            sha256: "90c1441ea624431857daab925b74f56f2e3a54d2eca2981bdfb1cb22dbe2c78f",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinysearch-0.5.8-windows-2022-x86_64.zip",
            sha256: "03b8d83db22ddb0b640186e5e63afe9005e5f99bcf79e33ddcf05f17fb7f2451",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinysearch-0.5.8-windows-2025-x86_64.zip",
            sha256: "83ba0f2a787bac4a55eae6c91af8c7a28aeef92e892387012c98fc9cfcdda40a",
            library_sha256: None,
        },
    ],
    load: LoadPolicy::Lazy,
    source: SourceSpec {
        submodule: "tinysearch",
        manifest: "crates/tinysearch/Cargo.toml",
        package: "tinysearch",
        lib_name: "tinysearch",
        features: &[],
    },
};
