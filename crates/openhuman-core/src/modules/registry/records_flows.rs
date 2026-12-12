//! TinyFlows module: scheduled job runtime and workflow authoring through its bus contract.
use crate::modules::types::{LoadPolicy, ModuleRecord, PlatformAsset, SourceSpec};

pub(crate) const TINYFLOWS: ModuleRecord = ModuleRecord {
    id: "tinyflows",
    description: "Scheduled jobs, workflow Catalog/Runs execution, and authoring through TinyFlows",
    bus_name: tinyflows_bus::BUS_NAME,
    object_path: tinyflows_bus::OBJECT_PATH,
    version: "0.9.7",
    release_url: "https://github.com/tinyhumansai/tinyflows/releases/tag/v0.9.7",
    // Verbatim from the published v0.9.7 checksum.toml.
    assets: &[
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinyflows-module-0.9.7-macos-26-arm64.tar.gz",
            sha256: "02ab806b492f5cbd5722071f0746d54d770409f873d796ed6a91ed6eec3e4bcb",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinyflows-module-0.9.7-macos-26-x86_64.tar.gz",
            sha256: "c8025fcd01d3026441508abc7ad860edefe106c102f873144198402feaa9cae8",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinyflows-module-0.9.7-macos-15-arm64.tar.gz",
            sha256: "ca407e347ee71985dc04ec5d5bc3aeb8ffa25e0d7c5f1074a80fed835325fc7b",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinyflows-module-0.9.7-macos-15-x86_64.tar.gz",
            sha256: "b84729c44e62d572580caf27ca97e175d49bba09d3fd50b7223585b8c718d6d1",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinyflows-module-0.9.7-ubuntu-24.04-x86_64.tar.gz",
            sha256: "fff88aa3307a1b13135b23401102b4a9e11d0efe6187278dde564054d5cd7cb2",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinyflows-module-0.9.7-ubuntu-24.04-arm64.tar.gz",
            sha256: "10c04c814f3e93b19b3e8b7bce9ec196c1171d976d4ac32f124ea761ffe034d3",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinyflows-module-0.9.7-ubuntu-22.04-x86_64.tar.gz",
            sha256: "4f66847777cf31fea963ac39b60892388c72ca4b5d4281c1b15d3f1fc40bdcf7",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinyflows-module-0.9.7-ubuntu-22.04-arm64.tar.gz",
            sha256: "de7b74767d8cc60e3d5be0672448d8b22b3623c862be6a6020b692f9313da18c",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinyflows-module-0.9.7-windows-2025-x86_64.zip",
            sha256: "854b81b3a711b72fc72a36b2a3b502f76ca4ac33c1806b433850b5860bacc390",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinyflows-module-0.9.7-windows-2022-x86_64.zip",
            sha256: "8edac5ae67b91c32798b57ff1164021cbcf67f70152dc82058c0871d1a0cadc3",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinyflows-module-0.9.7-windows-11-arm64.zip",
            sha256: "79c19a4554888ddfb098e4e38a09c06a3930084af0bc7bfbcbfe9c8d3ae822b2",
            library_sha256: None,
        },
    ],
    load: LoadPolicy::Lazy,
    source: SourceSpec {
        submodule: "tinyflows",
        manifest: "crates/tinyflows-module/Cargo.toml",
        package: "tinyflows-module",
        lib_name: "tinyflows_module",
        features: &[],
    },
};
