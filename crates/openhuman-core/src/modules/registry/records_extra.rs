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
    version: "0.2.1",
    release_url: "https://github.com/tinyhumansai/tinychannels/releases/tag/v0.2.1",
    assets: &[
        PlatformAsset {
            host_key: "archlinux-arm64",
            archive: "tinychannels-module-0.2.1-archlinux-arm64.tar.gz",
            sha256: "2680ef5f51775adcf4d92c4cb228ed7518f8d0ec47fc93830c239569926cf98b",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-x86_64",
            archive: "tinychannels-module-0.2.1-archlinux-x86_64.tar.gz",
            sha256: "e8c5d4b98f1177a589f52b88bb0087c77370db37eab8387a177a86a3dab7a577",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinychannels-module-0.2.1-fedora-43-arm64.tar.gz",
            sha256: "31f1e49213391a5ef3c30d195dc18230305cd7d1096afc1a26d50b1cb1094655",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinychannels-module-0.2.1-fedora-43-x86_64.tar.gz",
            sha256: "d5c8093c19347f80f371dd192b634d6d1c381098e269a8469a1fb429ef8ed112",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinychannels-module-0.2.1-fedora-44-arm64.tar.gz",
            sha256: "c09fc5658b3db0d61a41592a0af985e01256ad1e57f4698956cd1aafbc50dbb8",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinychannels-module-0.2.1-fedora-44-x86_64.tar.gz",
            sha256: "224047a34161dea3918918623a907214ba37243ecd86470a9edd89974f335481",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinychannels-module-0.2.1-macos-15-arm64.tar.gz",
            sha256: "a5978525dec30a0179bb25c03dbddb7b188bc383ec609879ef4be2327ce37bfa",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinychannels-module-0.2.1-macos-15-x86_64.tar.gz",
            sha256: "76080dbcd6c0ff4a0c2eb591f23087bb238520658a19372ff1b5d328e15138e4",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinychannels-module-0.2.1-macos-26-arm64.tar.gz",
            sha256: "06722cfb0686534cbdbcc7a07f5613d8e4f692b7df6a4087fffd34669f8735c8",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinychannels-module-0.2.1-macos-26-x86_64.tar.gz",
            sha256: "450e65b3c2db1ad7a95bd2e9a97a90412d35808a55ca882ce2015e8683269704",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinychannels-module-0.2.1-ubuntu-22.04-arm64.tar.gz",
            sha256: "aa6fccae1e6762363c205c66be620fee096afabef0adb8652e0efe50b07d40ce",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinychannels-module-0.2.1-ubuntu-22.04-x86_64.tar.gz",
            sha256: "30ef63ef849ee8c7f959d1711a8f875629feb1643169ba4a1c5a6e75279ceebe",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinychannels-module-0.2.1-ubuntu-24.04-arm64.tar.gz",
            sha256: "d12dca9a9eee6bd487d45f845e9ee449f035049e8d47da1be26a2b2d5d282ad8",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinychannels-module-0.2.1-ubuntu-24.04-x86_64.tar.gz",
            sha256: "c22ab9d0342a7f24e37952665b8fd9ba7e51dbb11397c75f4e242bc228135a29",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinychannels-module-0.2.1-windows-11-arm64.zip",
            sha256: "ce07269fcda05f1ea4798fbf567cd26081d229c503a940981c48fbcd1d77771f",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinychannels-module-0.2.1-windows-2022-x86_64.zip",
            sha256: "03ce46d2e8e6728a531244d5e771ad26d082f490eab571079b051dc0aa323205",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinychannels-module-0.2.1-windows-2025-x86_64.zip",
            sha256: "fe8f9aaa89a3993df7c819a7fcdda4298c7f653116990a5355f0f726ba868d62",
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
