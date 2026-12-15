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
/// The pinned v0.30.1 release (contract 1.16) carries the native wallet, Web3,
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
    version: "0.30.1",
    release_url: "https://github.com/tinyhumansai/tinywallet/releases/tag/v0.30.1",
    assets: &[
        PlatformAsset {
            host_key: "archlinux-arm64",
            archive: "tinywallet-module-0.30.1-archlinux-arm64.tar.gz",
            sha256: "f49630c0433fbdf4c048974904731118d2b633617753048e1b7c6818a24de719",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "archlinux-x86_64",
            archive: "tinywallet-module-0.30.1-archlinux-x86_64.tar.gz",
            sha256: "e2d9e21d437f222c848f52af975b0764106486cc2595b55e6d6b27924dd1641b",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-arm64",
            archive: "tinywallet-module-0.30.1-fedora-43-arm64.tar.gz",
            sha256: "51284db3fe59f60d28d09f3f8d1802539a478d7edf113d787fbf759d5ff019f3",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-43-x86_64",
            archive: "tinywallet-module-0.30.1-fedora-43-x86_64.tar.gz",
            sha256: "320710a3cb9bfbf24a095234e2bc7bd06c3ba605571474979b671b6e4deae168",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-arm64",
            archive: "tinywallet-module-0.30.1-fedora-44-arm64.tar.gz",
            sha256: "49f0b1c6dbb454eb1aa9abd7f51e99fad6c92e245c6de9550ad95acd8012c14f",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "fedora-44-x86_64",
            archive: "tinywallet-module-0.30.1-fedora-44-x86_64.tar.gz",
            sha256: "3dd7588bcf6b2b5ad4720892f9513a12fd6e5f4b7c0be418b4bcf3e808ddfb4e",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-arm64",
            archive: "tinywallet-module-0.30.1-macos-15-arm64.tar.gz",
            sha256: "8577f4fe71cac23e37e7aaa9d60a328e3754a5df488540fdc55069d36d67a5e7",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-15-x86_64",
            archive: "tinywallet-module-0.30.1-macos-15-x86_64.tar.gz",
            sha256: "c9be1266337f0272162906d846f6d2cd71106f6c4b1df50692c0b89c8c438bc4",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-arm64",
            archive: "tinywallet-module-0.30.1-macos-26-arm64.tar.gz",
            sha256: "e53d8d5c44d7e22e2dfcc0108edec488bb957f2b0acd882c28013d3cc0bb82ea",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "macos-26-x86_64",
            archive: "tinywallet-module-0.30.1-macos-26-x86_64.tar.gz",
            sha256: "e5886fa75211d9fc64da2d8d8c1ce58761c1f31050481a75d53153372599815f",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-arm64",
            archive: "tinywallet-module-0.30.1-ubuntu-22.04-arm64.tar.gz",
            sha256: "7d56f1ccb7ea84335a4371e18484cb73aad1ff2fd744bebb155fa6ac93117ea1",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-22.04-x86_64",
            archive: "tinywallet-module-0.30.1-ubuntu-22.04-x86_64.tar.gz",
            sha256: "373f4d317ccdc6f1b5c12849ee5ddac03591b48b15f7ca9016222ea17851b720",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-arm64",
            archive: "tinywallet-module-0.30.1-ubuntu-24.04-arm64.tar.gz",
            sha256: "a96ccc6975a7f69d310a752515ed3fd52cdee9d84bf8c686256b5cd881c95cb5",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "ubuntu-24.04-x86_64",
            archive: "tinywallet-module-0.30.1-ubuntu-24.04-x86_64.tar.gz",
            sha256: "a90c058cf549f28c9092c629299a3bc7c8ed99114b11fad34ac30628d1de4fe1",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-11-arm64",
            archive: "tinywallet-module-0.30.1-windows-11-arm64.zip",
            sha256: "fbadd74049901eb74a2741ad8af28241f5a856445d6dd65906bef8d314287afc",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2022-x86_64",
            archive: "tinywallet-module-0.30.1-windows-2022-x86_64.zip",
            sha256: "0e5f7ef529019c70939862c16944648145cb7aa8cb67007f4aafa50c27371d52",
            library_sha256: None,
        },
        PlatformAsset {
            host_key: "windows-2025-x86_64",
            archive: "tinywallet-module-0.30.1-windows-2025-x86_64.zip",
            sha256: "4e9b92a6c1480410fe0296c6d4905cd0234f169b2cb6db69042deab57a881323",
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
