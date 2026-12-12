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
    version: "0.4.6",
    release_url: "https://github.com/tinyhumansai/tinyhosts/releases/tag/v0.4.6",
    assets: &[
        PlatformAsset {
            host_key: "archlinux-arm64",
            archive: "tinyhosts-0.4.6-archlinux-arm64.tar.gz",
            sha256: "86c400ebb50bfb44ba78db2f30fbab1593c2ac27d9a7f18a8fb297d9ab177573",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-x86_64",
            archive: "tinyhosts-0.4.6-archlinux-x86_64.tar.gz",
            sha256: "c79a0ff4c89b1a07abe962c89cc960731c8d03dcdc3c224d3144b960f746c4d6",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinyhosts-0.4.6-fedora-43-arm64.tar.gz",
            sha256: "34731376697380deb682a3b0e4eb112e6154c795a60374edba7602c141db257c",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinyhosts-0.4.6-fedora-43-x86_64.tar.gz",
            sha256: "eea28e3045f8a92ee4e91c90d60963a0517cc0cc6c428e20b06f33d77a844b84",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinyhosts-0.4.6-fedora-44-arm64.tar.gz",
            sha256: "0c9a40f3ac4012a48d93a9b99afd5eda9d6810a4b9917459a4cb5b657dac9206",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinyhosts-0.4.6-fedora-44-x86_64.tar.gz",
            sha256: "6ba31f17adbc07ec1fbf2bfd3cab25a6b8df9dcf844112206226328a2ea82400",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinyhosts-0.4.6-macos-15-arm64.tar.gz",
            sha256: "d8879188ed15cb8ca2a94116a965c622f6e21eae092a9fa98e06e374f8188598",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinyhosts-0.4.6-macos-15-x86_64.tar.gz",
            sha256: "ba134f10d3d9bc7cd60ddabea59caa1457ec91f0dfa916478f2417300cd1e94c",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinyhosts-0.4.6-macos-26-arm64.tar.gz",
            sha256: "554e61e29d3db27e4946118e193eb74df41194c360e7416b790cf77fa3d9d4e2",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinyhosts-0.4.6-macos-26-x86_64.tar.gz",
            sha256: "fe88e08e691341a180070b36e7612ca5629c479e7e8daf467d21afdb69870359",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinyhosts-0.4.6-ubuntu-22.04-arm64.tar.gz",
            sha256: "c1bd520099bcf0989673e5a2bd7e1db54d67aa4c523e5ca5f365c752c728ef20",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinyhosts-0.4.6-ubuntu-22.04-x86_64.tar.gz",
            sha256: "02d4b29debb5be65026ff9d57703a363d7ddb8c7bb0edfffbd9addd14b1bdaba",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinyhosts-0.4.6-ubuntu-24.04-arm64.tar.gz",
            sha256: "c3efc57e25e6d1f736884b784291e87103fb32beb535dccaa42e295f7e892566",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinyhosts-0.4.6-ubuntu-24.04-x86_64.tar.gz",
            sha256: "e41702d214a71ece7e39474389df50d7ca652fc0471603b78b4d4f0c210afc7b",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinyhosts-0.4.6-windows-11-arm64.zip",
            sha256: "cbf8439ed1c38a1eee8ac721409914e2b6623a0238ec57f6b1477980f13ae723",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinyhosts-0.4.6-windows-2022-x86_64.zip",
            sha256: "3ac46c30370516b4389f1f17580e12843293f43529094d7818bd90d4f6907d2f",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinyhosts-0.4.6-windows-2025-x86_64.zip",
            sha256: "f606cd368aa7ae0d6744f5089e6058514f9cb19a706a516c6115b1950c9f4523",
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
