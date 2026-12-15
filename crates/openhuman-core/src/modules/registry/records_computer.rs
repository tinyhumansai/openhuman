//! Native computer-use module (desktop and browser control). Published digests are added only from its release manifest.

use crate::modules::types::{LoadPolicy, ModuleRecord, PlatformAsset, SourceSpec};
use tinycomputer_bus::names;

pub(crate) const TINYCOMPUTER: ModuleRecord = ModuleRecord {
    id: "tinycomputer",
    description: "Permission-aware desktop and browser observation and control",
    bus_name: names::INTERFACE,
    object_path: names::OBJECT_PATH,
    version: "0.21.0",
    release_url: "https://github.com/tinyhumansai/tinycomputer/releases/tag/v0.21.0",
    // All seventeen published archives were checked against checksum.toml
    // and GitHub asset digests before pinning. Linux permission probes are
    // part of the shipped voice surface alongside macOS and Windows.
    assets: &[
        PlatformAsset {
            host_key: "archlinux-arm64",
            archive: "tinycomputer-0.21.0-archlinux-arm64.tar.gz",
            sha256: "7f194be3e4e817dae4f315cd828f48ddde5717fa5b49d34fb9af3c8dbee25443",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-x86_64",
            archive: "tinycomputer-0.21.0-archlinux-x86_64.tar.gz",
            sha256: "09ac53075d78ccaf5d4b5b1dc072ed1d23701553a44be406ba834cd7b7439e92",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinycomputer-0.21.0-fedora-43-arm64.tar.gz",
            sha256: "29d5c27e6fffd477fc0c9ab46351390db5d762b32ffbf9dfb489911df4da8347",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinycomputer-0.21.0-fedora-43-x86_64.tar.gz",
            sha256: "c9bdd12b1e2a50e7b28565db8a88ccb1020c22a883725c53269e65444fd87ec7",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinycomputer-0.21.0-fedora-44-arm64.tar.gz",
            sha256: "27789f3027acde86a9221b153007cd797d01aac644b54e0690d39e6ba80f9750",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinycomputer-0.21.0-fedora-44-x86_64.tar.gz",
            sha256: "ca16d359bfc523cbfd58b6097056117df629d4bd677479ff28bce60047679d30",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinycomputer-0.21.0-macos-15-arm64.tar.gz",
            sha256: "94a82ac022201bf6ef1f6c6be1a9a8a60e13de8dcca8f003b4b19954bd02e4ec",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinycomputer-0.21.0-macos-15-x86_64.tar.gz",
            sha256: "3f991634fe1d617365ce69bfbdb65e3da185a962f684c92abfe5eb2392de81a8",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinycomputer-0.21.0-macos-26-arm64.tar.gz",
            sha256: "4ffb621adf17242875265cfaad7266e2f42f3431e234c6f8a893a99d4b32da12",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinycomputer-0.21.0-macos-26-x86_64.tar.gz",
            sha256: "1453c9437a0be84af86a6031226879990446c653d87719d8ab15d08a82beffc7",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinycomputer-0.21.0-ubuntu-22.04-arm64.tar.gz",
            sha256: "fff51dd8fd779f5c1dbfe253cf7a28ca380ed87cd2c279488238f4d32edcbbdb",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinycomputer-0.21.0-ubuntu-22.04-x86_64.tar.gz",
            sha256: "fb31c56d3902af82107de8e623a40c837350920647dbbf1896ef12a377e6d4b1",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinycomputer-0.21.0-ubuntu-24.04-arm64.tar.gz",
            sha256: "0957e820535b54d6f9c1b06ddf92513f575e5d3875b8cfc45f5ea3134d572821",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinycomputer-0.21.0-ubuntu-24.04-x86_64.tar.gz",
            sha256: "0cfdd6f224bf526ea01046ada0aed6932ce038ffa4c41f4993996be754f4c9e1",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinycomputer-0.21.0-windows-11-arm64.zip",
            sha256: "ab47ab49e83ea091d2f244f5e3fff90865c20a15110074d1dbd3a2c41289c2dc",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinycomputer-0.21.0-windows-2022-x86_64.zip",
            sha256: "4262e38496b78a8c95e65efcdc80065c0ee3fa0da38368d2c6269a46c24bdd5f",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinycomputer-0.21.0-windows-2025-x86_64.zip",
            sha256: "9430b1ac77077343bed92406fada5fe011dd20a568fa5264b8ab6e750d44ab50",
            library_sha256: None,
        },
    ],
    load: LoadPolicy::Lazy,
    source: SourceSpec {
        submodule: "tinycomputer",
        manifest: "crates/tinycomputer/Cargo.toml",
        package: "tinycomputer",
        lib_name: "tinycomputer",
        features: &[],
    },
};
