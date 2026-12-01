//! Native computer-use module (desktop and browser control). Published digests are added only from its release manifest.

use crate::modules::types::{LoadPolicy, ModuleRecord, PlatformAsset, SourceSpec};
use tinycomputer_bus::names;

pub(crate) const TINYCOMPUTER: ModuleRecord = ModuleRecord {
    id: "tinycomputer",
    description: "Permission-aware desktop and browser observation and control",
    bus_name: names::INTERFACE,
    object_path: names::OBJECT_PATH,
    version: "0.20.0",
    release_url: "https://github.com/tinyhumansai/tinycomputer/releases/tag/v0.20.0",
    // All seventeen published archives were checked against checksum.toml
    // and GitHub asset digests before pinning. Linux permission probes are
    // part of the shipped voice surface alongside macOS and Windows.
    assets: &[
        PlatformAsset {
            host_key: "archlinux-arm64",
            archive: "tinycomputer-0.20.0-archlinux-arm64.tar.gz",
            sha256: "c7b1dc902eb966079e6a5e98a001758c14b2249cb1507d6856bdbd1d162336fb",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-x86_64",
            archive: "tinycomputer-0.20.0-archlinux-x86_64.tar.gz",
            sha256: "e5e2a86709f20a63070d72681845fdcd6e693dc26ff89da98b5ffd3ea5ea96fd",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinycomputer-0.20.0-fedora-43-arm64.tar.gz",
            sha256: "8968c8373c512574b16a4ec878bae05b86c89b96b1baea0624da9c7ca52b63a7",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinycomputer-0.20.0-fedora-43-x86_64.tar.gz",
            sha256: "24d2817e5db7e3275f32e15fc5fa0f56a3b78d8b5a854965bec62f4fe86e89ea",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinycomputer-0.20.0-fedora-44-arm64.tar.gz",
            sha256: "d715e69c6374236de154095c47ba4229b2161bec0737d61240ea448025b26839",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinycomputer-0.20.0-fedora-44-x86_64.tar.gz",
            sha256: "14d7dbece8ab1bf0e4cf01375f097102762ed656a6dd4a1405e3ab92f654632a",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinycomputer-0.20.0-macos-15-arm64.tar.gz",
            sha256: "e45cd1094d0517e2a74f4014f2eb7a58c159bb9cc5edbdc8c00796b19055ffc3",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinycomputer-0.20.0-macos-15-x86_64.tar.gz",
            sha256: "09adc15f8b258b392180e6f2ef92a47af6d42720072a4ba0a8bd4fb06cb6be90",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinycomputer-0.20.0-macos-26-arm64.tar.gz",
            sha256: "793fd83f1dd984eeeb45d377f8ff6fe6457e104efdbab53b34f65b289d89cc66",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinycomputer-0.20.0-macos-26-x86_64.tar.gz",
            sha256: "cc147cd0e71e511ecff516067eab09fc2be6e7642bc1235cd7ebb397a1ce3c8d",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinycomputer-0.20.0-ubuntu-22.04-arm64.tar.gz",
            sha256: "c45cd4f257286a7cebf6e00d83e833a2752c034724def9fd1970bfd1011789cf",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinycomputer-0.20.0-ubuntu-22.04-x86_64.tar.gz",
            sha256: "a30ec896e11823b6226e163d8f84d6dfb89e17c6b3dff749bf6114a4abbdac09",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinycomputer-0.20.0-ubuntu-24.04-arm64.tar.gz",
            sha256: "336bde0b66ca2bc8772af6944c18ff2d210bb8f3a0cbf8eb568a0813609a888f",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinycomputer-0.20.0-ubuntu-24.04-x86_64.tar.gz",
            sha256: "8b8ca5fa4accc01573fdd29c1cad4f9f8e4fa0ecbd1210781dc3317c114ffff7",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinycomputer-0.20.0-windows-11-arm64.zip",
            sha256: "9a772c44db67d8db72512a3a93b14ffa15a325bebf5e6665ee0b075e4c7a949c",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinycomputer-0.20.0-windows-2022-x86_64.zip",
            sha256: "7b43999f068dce867c505807e870e1fe5a0bdcf5a39127ee1e0adc34da95ec1c",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinycomputer-0.20.0-windows-2025-x86_64.zip",
            sha256: "656146334a94158645367880c787dd4eba19854f5d08d1e33bb7736838b99d81",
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
