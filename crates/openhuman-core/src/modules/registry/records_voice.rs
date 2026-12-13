//! Registry record for the `tinyvoice` module.

#[cfg(feature = "voice")]
use crate::modules::types::{LoadPolicy, ModuleRecord, PlatformAsset, SourceSpec};

#[cfg(feature = "voice")]
/// The `tinyvoice` module: the host-agnostic half of the voice pipeline.
///
/// STT hallucination detection used by the voice transcription pipeline.
///
/// Lazy: transcript screening loads the module only when voice transcription
/// needs it.
pub(crate) const TINYVOICE: ModuleRecord = ModuleRecord {
    id: "tinyvoice",
    description: "Voice transcript hallucination detection",
    bus_name: tinyvoice_bus::names::BUS_NAME,
    object_path: tinyvoice_bus::names::OBJECT_PATH,
    version: "0.4.4",
    release_url: "https://github.com/tinyhumansai/tinyvoice/releases/tag/v0.4.4",
    assets: &[
        PlatformAsset {
            host_key: "archlinux-arm64",
            archive: "tinyvoice-module-0.4.4-archlinux-arm64.tar.gz",
            sha256: "436c3bb16da6cd2f1a1b464824c6858a6328dda901c6c4aa5b5b43ba84dc2f6a",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-x86_64",
            archive: "tinyvoice-module-0.4.4-archlinux-x86_64.tar.gz",
            sha256: "dbde1ebf00d4a37fe1693cd1ba40579df977b73ff93da1f6ac0166ae310c8da9",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinyvoice-module-0.4.4-fedora-43-arm64.tar.gz",
            sha256: "1071c911f5d031e2b85ca00ddbe651cd9881f902e059e9eb52024153bd8fa1c5",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinyvoice-module-0.4.4-fedora-43-x86_64.tar.gz",
            sha256: "48005863105041c93734f6211e02df577bea2f76ee98e68c426233ccb072f2cd",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinyvoice-module-0.4.4-fedora-44-arm64.tar.gz",
            sha256: "4f71613c26ea620eca41e3561f55c3e496dcb60895991b2af93b43f81e8c8922",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinyvoice-module-0.4.4-fedora-44-x86_64.tar.gz",
            sha256: "4e2e55f93a98c367a004d7c880251b138e426da4a5cb352fc0f352bccfda5dc4",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinyvoice-module-0.4.4-macos-15-arm64.tar.gz",
            sha256: "7b42528b1eb3f71f80b37a0fe3a4b8305a780c12b29b3fb7d8582018d7409e4d",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinyvoice-module-0.4.4-macos-15-x86_64.tar.gz",
            sha256: "ace11a3bbc407f489051bd33206e525cfb176d07c4ff8544852dc425387de0af",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinyvoice-module-0.4.4-macos-26-arm64.tar.gz",
            sha256: "f789e35f209bfd055532fc8d982529acceaf791b8f9c7a45b06d80fe578a401d",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinyvoice-module-0.4.4-macos-26-x86_64.tar.gz",
            sha256: "50a7290feda8258ab44d736188cd6e7def9f87263b44437b8a8400d2c224ba8f",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinyvoice-module-0.4.4-ubuntu-22.04-arm64.tar.gz",
            sha256: "2955407077d89b29f19a82f693e2189201131b3415fa525f3f1077bf27198638",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinyvoice-module-0.4.4-ubuntu-22.04-x86_64.tar.gz",
            sha256: "973c10d36651515016853804d696bcc0ac199700a12e7004f9bc9b27039f2aaf",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinyvoice-module-0.4.4-ubuntu-24.04-arm64.tar.gz",
            sha256: "80f335294826d40ecd2327f5c9f953549a17d51de4f197346c4d43f4aff6e0a0",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinyvoice-module-0.4.4-ubuntu-24.04-x86_64.tar.gz",
            sha256: "4d4af5cc3caf06391165bc7c0318f88fb855219f50ec8e00e21fa4d60a6e7b2f",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinyvoice-module-0.4.4-windows-11-arm64.zip",
            sha256: "6c30bd3ced79fb8181aa5abb29bcd7b82d27f50e8baccdcbb84b9476a1d72a67",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinyvoice-module-0.4.4-windows-2022-x86_64.zip",
            sha256: "10212207d3e30c45025f5a124de543ea11803853c528f25937c380b7270641cc",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinyvoice-module-0.4.4-windows-2025-x86_64.zip",
            sha256: "a1a6f9a161d858fa0d3da00d3d5a11a7af962bc99ff106cd2bbf58a4fe768d64",
            library_sha256: None,
        },
    ],
    load: LoadPolicy::Lazy,
    source: SourceSpec {
        submodule: "tinyvoice",
        manifest: "crates/tinyvoice-module/Cargo.toml",
        package: "tinyvoice-module",
        lib_name: "tinyvoice_module",
        features: &[],
    },
};
