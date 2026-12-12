//! Registry records for additional first-party TinyBus modules.

use crate::modules::types::{LoadPolicy, ModuleRecord, PlatformAsset, SourceSpec};

/// The `tinybox` module, loaded on demand.
#[cfg(feature = "modules")]
pub(crate) const TINYBOX: ModuleRecord = ModuleRecord {
    id: "tinybox",
    description: "Sandbox execution and lifecycle operations through TinyBox",
    bus_name: tinybox_bus::INTERFACE,
    object_path: tinybox_bus::OBJECT_PATH,
    version: "0.2.7",
    release_url: "https://github.com/tinyhumansai/tinybox/releases/tag/v0.2.7",
    assets: &[
        PlatformAsset {
            host_key: "archlinux-arm64",
            archive: "tinybox-0.2.7-archlinux-arm64.tar.gz",
            sha256: "ba9ec62b4b6a760abebb4ff2e246d710d7b3ff1243f95e91821c9c335a779821",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-x86_64",
            archive: "tinybox-0.2.7-archlinux-x86_64.tar.gz",
            sha256: "0383a231eadda30331403b014fde72e583ce9570e9b9c851c3774d7c12234dd1",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinybox-0.2.7-fedora-43-arm64.tar.gz",
            sha256: "b925a6108fc70d97ae01e57fe33b6fd058f75ef202476d21f8081c746834f609",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinybox-0.2.7-fedora-43-x86_64.tar.gz",
            sha256: "694daddaca9bcecacde21ce12d8c2e31f66b64ba7c95dac4f9799ad1e0ebca72",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinybox-0.2.7-fedora-44-arm64.tar.gz",
            sha256: "90ea1ef0169aa25d8f95d039e5251d8384e3b17380ca54a8b2202f846ef92012",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinybox-0.2.7-fedora-44-x86_64.tar.gz",
            sha256: "76ae5195077eae11538b86805d1e8aeebb1b424ff340d7e9cc44019a7203b03b",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinybox-0.2.7-macos-15-arm64.tar.gz",
            sha256: "8d4683f14d3461075f8f0c3dec854042c0571d51d6374fa1672d3faae6746e6a",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinybox-0.2.7-macos-15-x86_64.tar.gz",
            sha256: "038606bc3cf60bc08c0c59ae846edd0560ff0da5bcd083d23e69799143d4ce9a",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinybox-0.2.7-macos-26-arm64.tar.gz",
            sha256: "57c67081ff11e4e11ede814ef83e3f6c68bf6e955d68ace9eac06f906685a52c",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinybox-0.2.7-macos-26-x86_64.tar.gz",
            sha256: "0ecf77aaf89cfc58f4f23129263c2fd03b7a564a562e10183e3ef3f56bd964ef",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinybox-0.2.7-ubuntu-22.04-arm64.tar.gz",
            sha256: "05f69e0d687f3403c43d95bebd9296580cc44e8bb5ec5aeb5f9d01975624792d",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinybox-0.2.7-ubuntu-22.04-x86_64.tar.gz",
            sha256: "c651939a4849305bb6d3eaf08f9aac11eaa9490d0627c518ba8bb173717c45ad",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinybox-0.2.7-ubuntu-24.04-arm64.tar.gz",
            sha256: "227595108c671325b8432537951f3069630f31d77973ed666072a2c3fa0fdb26",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinybox-0.2.7-ubuntu-24.04-x86_64.tar.gz",
            sha256: "3b65fb2a8ba720d98af2ce3ce785f05d6080abc91bd68e9c3ba18032adc2bc53",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinybox-0.2.7-windows-11-arm64.zip",
            sha256: "32295ae268f4cc97b085d955f2d8fe6f90928e18c4afe4f98b0a4e580cc151bc",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinybox-0.2.7-windows-2022-x86_64.zip",
            sha256: "d39a317cfc06e4ac2c663ebb78a1f6482aa3e753b76d1ae5890fd24c5fefefe0",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinybox-0.2.7-windows-2025-x86_64.zip",
            sha256: "9d6382864034da3f951e415413b65192a2b54d6dd9c5ea84d6316dd69203ba33",
            library_sha256: None,
        },
    ],
    load: LoadPolicy::Lazy,
    source: SourceSpec {
        submodule: "tinybox",
        manifest: "crates/tinybox-module/Cargo.toml",
        package: "tinybox-module",
        lib_name: "tinybox",
        features: &[],
    },
};

/// The `tinychannels` module, loaded on demand.
pub(crate) const TINYCHANNELS: ModuleRecord = ModuleRecord {
    id: "tinychannels",
    description: "Channel provider lifecycle and message transport",
    bus_name: tinychannels_bus::names::BUS_NAME,
    object_path: tinychannels_bus::names::OBJECT_PATH,
    version: "0.2.2",
    release_url: "https://github.com/tinyhumansai/tinychannels/releases/tag/v0.2.2",
    assets: &[
        PlatformAsset {
            host_key: "archlinux-arm64",
            archive: "tinychannels-module-0.2.2-archlinux-arm64.tar.gz",
            sha256: "2895b9570f82d8aba2025a19fae5a88871f78fc0b23d885eb24c3919814b117a",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-x86_64",
            archive: "tinychannels-module-0.2.2-archlinux-x86_64.tar.gz",
            sha256: "12ca6f9b4db8f082836967bc2114b547e0fc517713a0889f960604e78b13fdd2",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinychannels-module-0.2.2-fedora-43-arm64.tar.gz",
            sha256: "792b5721843666043dd6b82e7ca4a2b27ba8a90db4b26581549ff683d2791935",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinychannels-module-0.2.2-fedora-43-x86_64.tar.gz",
            sha256: "eccb18a5a9fa538208fc1e11ad1347fd657c9c5570dc28af2f3806f88563940a",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinychannels-module-0.2.2-fedora-44-arm64.tar.gz",
            sha256: "a55abc74d4cd71a9063a9a408adc2c401cf1f8693d7b3efe41d1c87f44f0984a",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinychannels-module-0.2.2-fedora-44-x86_64.tar.gz",
            sha256: "9374e61ca21055d60a7ef06f6fce48a273cd597a3e301c8bfe49e256e2e25eb5",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinychannels-module-0.2.2-macos-15-arm64.tar.gz",
            sha256: "091b98ec7a2a8f758676330e6f790868f43eb51189acfefb60e6ce5540e11bf5",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinychannels-module-0.2.2-macos-15-x86_64.tar.gz",
            sha256: "603c8150554a6119e320ee1d9b0d82844e91cd0cac89bc68c3ac73d4509170c1",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinychannels-module-0.2.2-macos-26-arm64.tar.gz",
            sha256: "b23bb86a25261c9e33c85006f050cac6057bffe58f28c0bebdd35c4d3e4293d2",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinychannels-module-0.2.2-macos-26-x86_64.tar.gz",
            sha256: "4f771edf8e38c0964ecb4a1952b504640b99c53b44b351aa126b6a1f0788e1f5",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinychannels-module-0.2.2-ubuntu-22.04-arm64.tar.gz",
            sha256: "5c3ab9908768f1586eaa41fd7063df698a767c1d391c282a908ba9452150730d",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinychannels-module-0.2.2-ubuntu-22.04-x86_64.tar.gz",
            sha256: "72af42b603f6e3ddb98c1e6a9daefdbd023a81cf80da75de932decfbc4318daf",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinychannels-module-0.2.2-ubuntu-24.04-arm64.tar.gz",
            sha256: "64aa2754b641446c088f26dfd6c1cf8fd0eb3faf1f9f9c98a0f9b41f1e775891",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinychannels-module-0.2.2-ubuntu-24.04-x86_64.tar.gz",
            sha256: "fe9e57eaf3ae0fb209acfcd42c8a628205815b8ab6b300aad81adedcadc0c579",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinychannels-module-0.2.2-windows-11-arm64.zip",
            sha256: "fe48a46900a74450785886bf9fa498f319e805604ab3fed6273169836c51a3f2",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinychannels-module-0.2.2-windows-2022-x86_64.zip",
            sha256: "c508c98596b5ac42d0e3cf4132cfaf1fa4b100207b292f1dd73ae964c6e371db",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinychannels-module-0.2.2-windows-2025-x86_64.zip",
            sha256: "e773331a87fbe75906fbffeeba6759e1f643efea51e756020ac6ed6158524d16",
            library_sha256: None,
        },
    ],
    load: LoadPolicy::Lazy,
    source: SourceSpec {
        submodule: "tinychannels",
        manifest: "crates/tinychannels-module/Cargo.toml",
        package: "tinychannels-module",
        lib_name: "tinychannels_module",
        features: &[],
    },
};

#[cfg(feature = "hosting")]
/// The `tinyhosts` module, loaded on demand.
pub(crate) const TINYHOSTS: ModuleRecord = ModuleRecord {
    id: "tinyhosts",
    description: "Hosting provider operations",
    bus_name: tinyhosts_bus::BUS_NAME,
    object_path: tinyhosts_bus::OBJECT_PATH,
    version: "0.4.7",
    release_url: "https://github.com/tinyhumansai/tinyhosts/releases/tag/v0.4.7",
    assets: &[
        PlatformAsset {
            host_key: "archlinux-arm64",
            archive: "tinyhosts-0.4.7-archlinux-arm64.tar.gz",
            sha256: "a024393f94d281b404d44165029ec8e25ae1104233961db3063a3ceb78a66983",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-x86_64",
            archive: "tinyhosts-0.4.7-archlinux-x86_64.tar.gz",
            sha256: "5d03d1013bf445b8469a187d01b07700c5a2bfd46297c83a1e149e57c4adc613",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinyhosts-0.4.7-fedora-43-arm64.tar.gz",
            sha256: "b2a7a789fe2c7a99c67684b279d9e154b1ef29bd1e61a12311b4eb0666c33bf8",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinyhosts-0.4.7-fedora-43-x86_64.tar.gz",
            sha256: "452d735ef5a2f80d11b04ff56e7858bf9c1d525abcd132cfcb57423d22ee16c6",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinyhosts-0.4.7-fedora-44-arm64.tar.gz",
            sha256: "9e4f85a392db36fd4f7266e2fae0364b941d83c987a207ef08f8a2f571f90fe8",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinyhosts-0.4.7-fedora-44-x86_64.tar.gz",
            sha256: "94f36aa01e41d1b8c0da84dda1ed39caabbd3932f49e496674444948c4eeb80a",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinyhosts-0.4.7-macos-15-arm64.tar.gz",
            sha256: "1f2ff52b7ba56baecbf60c0e75b99613ef775734676f9eb8f383d930184f3866",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinyhosts-0.4.7-macos-15-x86_64.tar.gz",
            sha256: "78b37daa24a61affefd7829389d7a6a9155af9d9af2b32ac20c72b3abaa2ab1f",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinyhosts-0.4.7-macos-26-arm64.tar.gz",
            sha256: "dbab768922b266d0ce8b759669a39501aa2185bfe2a34a0f79140423617db841",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinyhosts-0.4.7-macos-26-x86_64.tar.gz",
            sha256: "959e2e832b28c9818fd3e6a2f24530868b76ecc554c66d352cf07b11aa6f8b61",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinyhosts-0.4.7-ubuntu-22.04-arm64.tar.gz",
            sha256: "9ecf3c175e507885c7f87df977b0cc3961328ce06dec5a8103d35a97b20081a7",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinyhosts-0.4.7-ubuntu-22.04-x86_64.tar.gz",
            sha256: "7a3615e28b7085f7aa39193d6b08c01112504449a72dc2a0128c09bf7755d269",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinyhosts-0.4.7-ubuntu-24.04-arm64.tar.gz",
            sha256: "33d5c8bbfcbcc9f08dd58facad8bbac9d242055d03c4d5ee80093e2b38b67f35",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinyhosts-0.4.7-ubuntu-24.04-x86_64.tar.gz",
            sha256: "ee655fbe08b9087a376a60a7bc4756b5fedb1b95f104f50a03a49531351a0945",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinyhosts-0.4.7-windows-11-arm64.zip",
            sha256: "5e553194febb489a11ff0c6b3f75b7f076ab558047c23daf1575b288c0e6fe79",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinyhosts-0.4.7-windows-2022-x86_64.zip",
            sha256: "9578b27470b5601e3740052bb3562c0849b6807fc467aa3cdd92819060c80cdf",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinyhosts-0.4.7-windows-2025-x86_64.zip",
            sha256: "0b1f2d921d0aac8b9943c1a854a470eeeb770d63942d28d72dfb34b381cb7658",
            library_sha256: None,
        },
    ],
    load: LoadPolicy::Lazy,
    source: SourceSpec {
        submodule: "tinyhosts",
        manifest: "Cargo.toml",
        package: "tinyhosts",
        lib_name: "tinyhosts",
        features: &[],
    },
};
