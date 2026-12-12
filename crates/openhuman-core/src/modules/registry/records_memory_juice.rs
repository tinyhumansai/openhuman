//! Registry record for the `tinyjuice` module.

use crate::modules::types::{LoadPolicy, ModuleRecord, PlatformAsset, SourceSpec};

pub(crate) const TINYJUICE: ModuleRecord = ModuleRecord {
    id: "tinyjuice",
    description: "Content-aware tool-output compression and recoverable caching",
    bus_name: tinyjuice_bus::names::BUS_NAME,
    object_path: tinyjuice_bus::names::OBJECT_PATH,
    version: "0.11.7",
    release_url: "https://github.com/tinyhumansai/tinyjuice/releases/tag/v0.11.7",
    assets: &[
        PlatformAsset {
            host_key: "archlinux-arm64",
            archive: "tinyjuice-module-0.11.7-archlinux-arm64.tar.gz",
            sha256: "7974b5c7d8386f84148b69d8484eb04ab53cb32bbb78e78fcdf732b1e7f8ea9e",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-x86_64",
            archive: "tinyjuice-module-0.11.7-archlinux-x86_64.tar.gz",
            sha256: "e90c2adfd5bffdf65949ba0bbc2d9296e039f6cb8545f9387d61b2a4ee783901",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinyjuice-module-0.11.7-fedora-43-arm64.tar.gz",
            sha256: "380cfeac589e9b7e390991d8f2fad3554b8a5d080892d46baba3afc9ba8158e5",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinyjuice-module-0.11.7-fedora-43-x86_64.tar.gz",
            sha256: "df3d43857288c802dae70911b42689b214612b96ed632627b607a622db0152b2",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinyjuice-module-0.11.7-fedora-44-arm64.tar.gz",
            sha256: "0d4a5e2a696ee77e1ed6ab5d2251629cfd9afc87fcdf61227e97a21b9da5c72b",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinyjuice-module-0.11.7-fedora-44-x86_64.tar.gz",
            sha256: "964c417e18628000a0335ef9fca3af3ae52b511389790e290eb5140772eccbe5",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinyjuice-module-0.11.7-macos-15-arm64.tar.gz",
            sha256: "2c43e14cc8a9a27dadec0966b7206a51afd8eef50d93ffed24e22fec5c34f21c",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinyjuice-module-0.11.7-macos-15-x86_64.tar.gz",
            sha256: "5c71d77ec8f4897ef9799508e681c744afdbe8fae776c2a3e2fcf1336dbf278e",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinyjuice-module-0.11.7-macos-26-arm64.tar.gz",
            sha256: "527c9c8028f3060a7eb48b8a31eb8d423b172b250da8f645d4c89832f32c577c",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinyjuice-module-0.11.7-macos-26-x86_64.tar.gz",
            sha256: "57848a2076dc5f0461e5e1c372c74bbee4fd8f8b2b65d27866c923110da9fc76",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinyjuice-module-0.11.7-ubuntu-22.04-arm64.tar.gz",
            sha256: "5b3a30711351c9374269e363b8af9ca004a57b60bff0a2ccbaeadf9fd8327abb",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinyjuice-module-0.11.7-ubuntu-22.04-x86_64.tar.gz",
            sha256: "fdfc7e4225dff10d482ba997f64b7a0927c3edf1ba2caed78f246677f0e339d8",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinyjuice-module-0.11.7-ubuntu-24.04-arm64.tar.gz",
            sha256: "52d1c75011da36666145a880351b4bc71fa21aa0191f711b01661c9c8c75d911",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinyjuice-module-0.11.7-ubuntu-24.04-x86_64.tar.gz",
            sha256: "4d4ef70afcbc6705f702234f48d4ebf6769eaf74d736d473b9cfa10bda5f8e72",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinyjuice-module-0.11.7-windows-11-arm64.zip",
            sha256: "2f53369b9bee16773ace87d6f9b84a45c3b99d9435274dcb04c267573f1e75ec",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinyjuice-module-0.11.7-windows-2022-x86_64.zip",
            sha256: "14c71af427e49af55329dfab0a883f6f5fd686f486d02f08971be9d152b56ed5",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinyjuice-module-0.11.7-windows-2025-x86_64.zip",
            sha256: "6d93f855793626da4a2ac92b43637805de709d31d3978eca714b3ca50d6497b7",
            library_sha256: None,
        },
    ],
    load: LoadPolicy::Lazy,
    source: SourceSpec {
        submodule: "tinyjuice",
        manifest: "crates/tinyjuice-module/Cargo.toml",
        package: "tinyjuice-module",
        lib_name: "tinyjuice_module",
        features: &[],
    },
};
