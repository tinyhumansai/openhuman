//! Registry records for the `tinydocs` and `tinywallet` modules.

#[cfg(any(feature = "documents", feature = "web3"))]
use crate::modules::types::{LoadPolicy, ModuleRecord, PlatformAsset, SourceSpec};

#[cfg(feature = "documents")]
/// The `tinydocs` module: document synthesis, bounded extraction, image facts,
/// and PDF rendering.
///
/// Lazy, because a user who never asks for a document should not pay a download,
/// a `dlopen`, and the resident cost of a library that is never unloaded.
pub(crate) const TINYDOCS: ModuleRecord = ModuleRecord {
    id: "tinydocs",
    description: "Document synthesis, Office/PDF extraction, image inspection, and PDF rendering",
    bus_name: tinydocs_bus::names::BUS_NAME,
    object_path: tinydocs_bus::names::OBJECT_PATH,
    version: "0.2.9",
    release_url: "https://github.com/tinyhumansai/tinydocs/releases/tag/v0.2.9",
    assets: &[
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinydocs-module-0.2.9-ubuntu-24.04-x86_64.tar.gz",
            sha256: "98c94cd932fcac5981fdbb39b51de2c912a8be8b89590d6807e53487364dbef5",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinydocs-module-0.2.9-ubuntu-24.04-arm64.tar.gz",
            sha256: "a83b0844b1074e09c310af5ea47fac1ebfb8bac95a5853eb8f4dda0922e467ef",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinydocs-module-0.2.9-ubuntu-22.04-x86_64.tar.gz",
            sha256: "766ade7037033363149abbb2dd9d613b40d48e0f004c1441639b428a3a8c04a4",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinydocs-module-0.2.9-ubuntu-22.04-arm64.tar.gz",
            sha256: "bbd5a0ed353f28b511fe5ede092440b480715e98a2a8846662cddf0fe9bf579e",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinydocs-module-0.2.9-macos-26-arm64.tar.gz",
            sha256: "91f0f621e4de3e4a69f3d1130f5b87de1f434a39c07eea206d7549e8898cb21d",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinydocs-module-0.2.9-macos-26-x86_64.tar.gz",
            sha256: "451ef7cca09d3a1e0cb217c430b9dceaaf3d6803936755bef9051b44ed005d32",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinydocs-module-0.2.9-macos-15-arm64.tar.gz",
            sha256: "35997862b08d7e11bc8270366cb83a3ab99c37975de3defc33fc51153d01512a",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinydocs-module-0.2.9-macos-15-x86_64.tar.gz",
            sha256: "a601d6639cf1b4a578b173fb23e4abcc50de99fa80f4617e258f294970516664",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinydocs-module-0.2.9-windows-2025-x86_64.zip",
            sha256: "d97272be283de647996ee9bb11c016c0d702a7d67508056a7130d00b23a1a396",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinydocs-module-0.2.9-windows-2022-x86_64.zip",
            sha256: "5ebe29c4e1be1ca8775e95eaf31516f5c7c73ca9026be3ef95ebde084d7d3deb",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinydocs-module-0.2.9-windows-11-arm64.zip",
            sha256: "3d45d8729dbeeb63e827b7fd2ac251d1b2e7c595ca152ba4dcdad3eb159940e4",
            library_sha256: None,
        },
    ],
    load: LoadPolicy::Lazy,
    source: SourceSpec {
        submodule: "tinydocs",
        manifest: "crates/tinydocs-module/Cargo.toml",
        package: "tinydocs-module",
        lib_name: "tinydocs_module",
        features: &[],
    },
};

#[cfg(feature = "web3")]
/// The `tinywallet` module: native wallet, Web3 quote, and x402 operations.
///
/// Lazy for the same reason as [`TINYDOCS`], and more so: most sessions never
/// touch a wallet, and this artifact carries `bitcoin` and a native `secp256k1`
/// build that would otherwise be resident for all of them.
///
/// **This host sends it the recovery phrase, over confidential calls, and never
/// derives or signs itself.** All four chains — Bitcoin, EVM, Solana and Tron —
/// derive and sign inside the module. Web3 quotes and x402 payments, budgets,
/// and ledger state also live there. The host supplies credential custody,
/// authenticated transports, and exact-facts approval callbacks. This binary
/// depends on `tinywallet-bus` for the wire contract rather than implementation
/// crates.
///
/// The phrase is only sent to a module tinybus has attested *and* whose digest
/// matches one of the entries below — `super::wallet::attested_proxy` checks
/// this table itself rather than trusting that some check happened.
///
/// The contract also exposes `ExportKey` for downstream hosts that must drive
/// a signer locally; OpenHuman itself does not call it.
///
/// The pinned v0.31.0 release (contract 1.17) carries the native wallet, Web3,
/// and x402 bus operations, including mnemonic word-count validation, the
/// `NativeWalletTokenBalances` SPL token-balance read, x402 `upto` (Permit2)
/// payments, the prepare-time `network` pin and the confidential
/// `X402SignIn` (Sign-In-With-X). Secret-bearing
/// operations remain confidential and require both attestation and a matching
/// pinned digest.
pub(crate) const TINYWALLET: ModuleRecord = ModuleRecord {
    id: "tinywallet",
    description: "Transaction building and assembly for Bitcoin, EVM, Solana and Tron",
    bus_name: tinywallet_bus::names::BUS_NAME,
    object_path: tinywallet_bus::names::OBJECT_PATH,
    version: "0.31.0",
    release_url: "https://github.com/tinyhumansai/tinywallet/releases/tag/v0.31.0",
    assets: &[
        PlatformAsset {
            host_key: "archlinux-arm64",
            archive: "tinywallet-module-0.31.0-archlinux-arm64.tar.gz",
            sha256: "dbb03f9c1367a965119229338cce06dbfaccc5990fc89e23fa964cb5d01e0c15",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-x86_64",
            archive: "tinywallet-module-0.31.0-archlinux-x86_64.tar.gz",
            sha256: "93a6b89fb1e6a79fcf3f9041f2dd8b106f6e7c54fd307587401eaa46d77d3c44",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinywallet-module-0.31.0-fedora-43-arm64.tar.gz",
            sha256: "303bb89a29aef37882fe56cf335bb70bb8b834340afcea6ae29b912426cffc0e",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinywallet-module-0.31.0-fedora-43-x86_64.tar.gz",
            sha256: "d832399e8cc7cafe9e6be1c9c748a99dc484dee4b1beee99ef94350d47c55dca",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinywallet-module-0.31.0-fedora-44-arm64.tar.gz",
            sha256: "7888050f6f98cacf9affb8b7156ebff767d025fba7187eefabdaab8494ca8e7b",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinywallet-module-0.31.0-fedora-44-x86_64.tar.gz",
            sha256: "c08e0e5c2f0bb1e2d1cc8d659348c012632a2c5a748b287a4e3fb1c3e0a40897",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinywallet-module-0.31.0-macos-15-arm64.tar.gz",
            sha256: "37fdf22dcd2b49fbc7cbf00c686a7d58f01e8326621b0750620ea35bf2a927ef",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinywallet-module-0.31.0-macos-15-x86_64.tar.gz",
            sha256: "2e3e988a0b2d7199c4ebc03e33af9417c0a19d4489db2ffa4432414631ad8789",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinywallet-module-0.31.0-macos-26-arm64.tar.gz",
            sha256: "bbfa2d150cbed6f5ed486a09878450789f154ccae65c8b67977575b10606632c",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinywallet-module-0.31.0-macos-26-x86_64.tar.gz",
            sha256: "9d0744e83737b189298ca52700d9a01687fe017305976cdbfed7dff9f1a4efe0",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinywallet-module-0.31.0-ubuntu-22.04-arm64.tar.gz",
            sha256: "039405c3a83050f5bc422f1868ebe3095348eeeb1064c3ab1bae2d73d1804b5d",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinywallet-module-0.31.0-ubuntu-22.04-x86_64.tar.gz",
            sha256: "5f46a3ad5a5635721b60078fa8f93ffdc49ff4ffef68bf0561bfa0ed3452a746",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinywallet-module-0.31.0-ubuntu-24.04-arm64.tar.gz",
            sha256: "7332134e26851020e5f681f84b6b683d0e7bb79eaf8c4e86376e61818b0f1bdb",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinywallet-module-0.31.0-ubuntu-24.04-x86_64.tar.gz",
            sha256: "55d64d08f9a29456776d96cdadb862dc9e938990cd7f0eae605f716131b83dab",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinywallet-module-0.31.0-windows-11-arm64.zip",
            sha256: "e8c0c0319cc8df03afeff85a4ef1e8a7f2682b3c1afef669bda7303e1f5eb38c",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinywallet-module-0.31.0-windows-2022-x86_64.zip",
            sha256: "e0d3cc96c1d2755de4c22edf67db4b002928d2c682787408d7c6b1018a1c2c24",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinywallet-module-0.31.0-windows-2025-x86_64.zip",
            sha256: "09541cf01b66d4a929011c7ce75a02c85f1ed1ed718081d55858515bcaf05e3e",
            library_sha256: None,
        },
    ],
    load: LoadPolicy::Lazy,
    source: SourceSpec {
        submodule: "tinywallet",
        manifest: "crates/tinywallet-module/Cargo.toml",
        package: "tinywallet-module",
        lib_name: "tinywallet_module",
        features: &[],
    },
};
