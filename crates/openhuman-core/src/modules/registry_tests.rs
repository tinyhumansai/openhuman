use super::{find, ALL};
use tinybus::module::platform::candidates_for;

#[path = "registry_computer_release_tests.rs"]
mod computer_release_tests;

#[path = "registry_release_manifest_tests.rs"]
mod release_manifest_tests;

#[test]
#[cfg(feature = "web3")]
fn tinywallet_registry_matches_the_verified_v0300_release_manifest() {
    let wallet = find("tinywallet").expect("compiled TinyWallet module");
    assert_eq!(wallet.version, "0.30.1");
    #[cfg(feature = "web3")]
    assert_eq!(tinywallet_bus::CONTRACT_VERSION, (1, 16));
    assert_eq!(
        wallet.release_url,
        "https://github.com/tinyhumansai/tinywallet/releases/tag/v0.30.1"
    );

    let mut actual = wallet
        .assets
        .iter()
        .map(|asset| (asset.host_key, asset.archive, asset.sha256))
        .collect::<Vec<_>>();
    assert_eq!(wallet.assets.len(), 17);
    let mut published = [
        (
            "archlinux-arm64",
            "tinywallet-module-0.30.1-archlinux-arm64.tar.gz",
            "f49630c0433fbdf4c048974904731118d2b633617753048e1b7c6818a24de719",
        ),
        (
            "archlinux-x86_64",
            "tinywallet-module-0.30.1-archlinux-x86_64.tar.gz",
            "e2d9e21d437f222c848f52af975b0764106486cc2595b55e6d6b27924dd1641b",
        ),
        (
            "fedora-43-arm64",
            "tinywallet-module-0.30.1-fedora-43-arm64.tar.gz",
            "51284db3fe59f60d28d09f3f8d1802539a478d7edf113d787fbf759d5ff019f3",
        ),
        (
            "fedora-43-x86_64",
            "tinywallet-module-0.30.1-fedora-43-x86_64.tar.gz",
            "320710a3cb9bfbf24a095234e2bc7bd06c3ba605571474979b671b6e4deae168",
        ),
        (
            "fedora-44-arm64",
            "tinywallet-module-0.30.1-fedora-44-arm64.tar.gz",
            "49f0b1c6dbb454eb1aa9abd7f51e99fad6c92e245c6de9550ad95acd8012c14f",
        ),
        (
            "fedora-44-x86_64",
            "tinywallet-module-0.30.1-fedora-44-x86_64.tar.gz",
            "3dd7588bcf6b2b5ad4720892f9513a12fd6e5f4b7c0be418b4bcf3e808ddfb4e",
        ),
        (
            "macos-15-arm64",
            "tinywallet-module-0.30.1-macos-15-arm64.tar.gz",
            "8577f4fe71cac23e37e7aaa9d60a328e3754a5df488540fdc55069d36d67a5e7",
        ),
        (
            "macos-15-x86_64",
            "tinywallet-module-0.30.1-macos-15-x86_64.tar.gz",
            "c9be1266337f0272162906d846f6d2cd71106f6c4b1df50692c0b89c8c438bc4",
        ),
        (
            "macos-26-arm64",
            "tinywallet-module-0.30.1-macos-26-arm64.tar.gz",
            "e53d8d5c44d7e22e2dfcc0108edec488bb957f2b0acd882c28013d3cc0bb82ea",
        ),
        (
            "macos-26-x86_64",
            "tinywallet-module-0.30.1-macos-26-x86_64.tar.gz",
            "e5886fa75211d9fc64da2d8d8c1ce58761c1f31050481a75d53153372599815f",
        ),
        (
            "ubuntu-22.04-arm64",
            "tinywallet-module-0.30.1-ubuntu-22.04-arm64.tar.gz",
            "7d56f1ccb7ea84335a4371e18484cb73aad1ff2fd744bebb155fa6ac93117ea1",
        ),
        (
            "ubuntu-22.04-x86_64",
            "tinywallet-module-0.30.1-ubuntu-22.04-x86_64.tar.gz",
            "373f4d317ccdc6f1b5c12849ee5ddac03591b48b15f7ca9016222ea17851b720",
        ),
        (
            "ubuntu-24.04-arm64",
            "tinywallet-module-0.30.1-ubuntu-24.04-arm64.tar.gz",
            "a96ccc6975a7f69d310a752515ed3fd52cdee9d84bf8c686256b5cd881c95cb5",
        ),
        (
            "ubuntu-24.04-x86_64",
            "tinywallet-module-0.30.1-ubuntu-24.04-x86_64.tar.gz",
            "a90c058cf549f28c9092c629299a3bc7c8ed99114b11fad34ac30628d1de4fe1",
        ),
        (
            "windows-11-arm64",
            "tinywallet-module-0.30.1-windows-11-arm64.zip",
            "fbadd74049901eb74a2741ad8af28241f5a856445d6dd65906bef8d314287afc",
        ),
        (
            "windows-2022-x86_64",
            "tinywallet-module-0.30.1-windows-2022-x86_64.zip",
            "0e5f7ef529019c70939862c16944648145cb7aa8cb67007f4aafa50c27371d52",
        ),
        (
            "windows-2025-x86_64",
            "tinywallet-module-0.30.1-windows-2025-x86_64.zip",
            "4e9b92a6c1480410fe0296c6d4905cd0234f169b2cb6db69042deab57a881323",
        ),
    ];
    actual.sort_unstable();
    published.sort_unstable();
    assert_eq!(actual, published);
}

#[test]
fn tinybox_registry_matches_the_published_v027_release_manifest() {
    let record = find("tinybox").expect("compiled TinyBox module");
    assert_eq!(record.version, "0.2.7");
    assert_eq!(tinybox_bus::CONTRACT_VERSION, (2, 6));
    assert_eq!(
        record.release_url,
        "https://github.com/tinyhumansai/tinybox/releases/tag/v0.2.7"
    );

    let actual = record
        .assets
        .iter()
        .map(|asset| (asset.host_key, asset.archive, asset.sha256))
        .collect::<Vec<_>>();
    let published = [
        (
            "archlinux-arm64",
            "tinybox-0.2.7-archlinux-arm64.tar.gz",
            "ba9ec62b4b6a760abebb4ff2e246d710d7b3ff1243f95e91821c9c335a779821",
        ),
        (
            "archlinux-x86_64",
            "tinybox-0.2.7-archlinux-x86_64.tar.gz",
            "0383a231eadda30331403b014fde72e583ce9570e9b9c851c3774d7c12234dd1",
        ),
        (
            "fedora-43-arm64",
            "tinybox-0.2.7-fedora-43-arm64.tar.gz",
            "b925a6108fc70d97ae01e57fe33b6fd058f75ef202476d21f8081c746834f609",
        ),
        (
            "fedora-43-x86_64",
            "tinybox-0.2.7-fedora-43-x86_64.tar.gz",
            "694daddaca9bcecacde21ce12d8c2e31f66b64ba7c95dac4f9799ad1e0ebca72",
        ),
        (
            "fedora-44-arm64",
            "tinybox-0.2.7-fedora-44-arm64.tar.gz",
            "90ea1ef0169aa25d8f95d039e5251d8384e3b17380ca54a8b2202f846ef92012",
        ),
        (
            "fedora-44-x86_64",
            "tinybox-0.2.7-fedora-44-x86_64.tar.gz",
            "76ae5195077eae11538b86805d1e8aeebb1b424ff340d7e9cc44019a7203b03b",
        ),
        (
            "macos-15-arm64",
            "tinybox-0.2.7-macos-15-arm64.tar.gz",
            "8d4683f14d3461075f8f0c3dec854042c0571d51d6374fa1672d3faae6746e6a",
        ),
        (
            "macos-15-x86_64",
            "tinybox-0.2.7-macos-15-x86_64.tar.gz",
            "038606bc3cf60bc08c0c59ae846edd0560ff0da5bcd083d23e69799143d4ce9a",
        ),
        (
            "macos-26-arm64",
            "tinybox-0.2.7-macos-26-arm64.tar.gz",
            "57c67081ff11e4e11ede814ef83e3f6c68bf6e955d68ace9eac06f906685a52c",
        ),
        (
            "macos-26-x86_64",
            "tinybox-0.2.7-macos-26-x86_64.tar.gz",
            "0ecf77aaf89cfc58f4f23129263c2fd03b7a564a562e10183e3ef3f56bd964ef",
        ),
        (
            "ubuntu-22.04-arm64",
            "tinybox-0.2.7-ubuntu-22.04-arm64.tar.gz",
            "05f69e0d687f3403c43d95bebd9296580cc44e8bb5ec5aeb5f9d01975624792d",
        ),
        (
            "ubuntu-22.04-x86_64",
            "tinybox-0.2.7-ubuntu-22.04-x86_64.tar.gz",
            "c651939a4849305bb6d3eaf08f9aac11eaa9490d0627c518ba8bb173717c45ad",
        ),
        (
            "ubuntu-24.04-arm64",
            "tinybox-0.2.7-ubuntu-24.04-arm64.tar.gz",
            "227595108c671325b8432537951f3069630f31d77973ed666072a2c3fa0fdb26",
        ),
        (
            "ubuntu-24.04-x86_64",
            "tinybox-0.2.7-ubuntu-24.04-x86_64.tar.gz",
            "3b65fb2a8ba720d98af2ce3ce785f05d6080abc91bd68e9c3ba18032adc2bc53",
        ),
        (
            "windows-11-arm64",
            "tinybox-0.2.7-windows-11-arm64.zip",
            "32295ae268f4cc97b085d955f2d8fe6f90928e18c4afe4f98b0a4e580cc151bc",
        ),
        (
            "windows-2022-x86_64",
            "tinybox-0.2.7-windows-2022-x86_64.zip",
            "d39a317cfc06e4ac2c663ebb78a1f6482aa3e753b76d1ae5890fd24c5fefefe0",
        ),
        (
            "windows-2025-x86_64",
            "tinybox-0.2.7-windows-2025-x86_64.zip",
            "9d6382864034da3f951e415413b65192a2b54d6dd9c5ea84d6316dd69203ba33",
        ),
    ];

    assert_eq!(actual.len(), 17);
    assert_eq!(actual, published);
}
#[test]
fn tinymcp_registry_matches_the_published_v0207_release_manifest() {
    let record = find("tinymcp").expect("compiled TinyMCP module");
    assert_eq!(record.version, "0.20.7");
    assert_eq!(tinymcp_bus::CONTRACT_VERSION, (1, 32));
    assert_eq!(
        record.release_url,
        "https://github.com/tinyhumansai/tinymcp/releases/tag/v0.20.7"
    );
    let actual = record
        .assets
        .iter()
        .map(|asset| (asset.host_key, asset.archive, asset.sha256))
        .collect::<Vec<_>>();
    let published = [
        (
            "archlinux-rolling-arm64",
            "tinymcp-0.20.7-archlinux-arm64.tar.gz",
            "52d58b47dc049883fc38d4061b9c3d0e428a0802bdd5f9311c3cbf4a0cced144",
        ),
        (
            "archlinux-rolling-x86_64",
            "tinymcp-0.20.7-archlinux-x86_64.tar.gz",
            "4dda0d6be56874158d088e09d32670b144c0a76b0e0beb04e27e441535d15142",
        ),
        (
            "fedora-43-arm64",
            "tinymcp-0.20.7-fedora-43-arm64.tar.gz",
            "772b17bf751b70396de6054aecc79b39979dbd5660c6055ba5ce62edfd3c3db1",
        ),
        (
            "fedora-43-x86_64",
            "tinymcp-0.20.7-fedora-43-x86_64.tar.gz",
            "4350f41ebb2cd7c27c6c85cf666521611effd88c67411cb5385602652dc0a5a9",
        ),
        (
            "fedora-44-arm64",
            "tinymcp-0.20.7-fedora-44-arm64.tar.gz",
            "e22ce2f5c01d12c6cf4b78d705512e60fca53a6b9e1e0e660948d827887f7b66",
        ),
        (
            "fedora-44-x86_64",
            "tinymcp-0.20.7-fedora-44-x86_64.tar.gz",
            "2da4fc37e80ff2eedb474f5b34b9ea6b3dedde5d63b9cf78ea4219a91c73f80a",
        ),
        (
            "macos-15-arm64",
            "tinymcp-0.20.7-macos-15-arm64.tar.gz",
            "96efbb3eea7345283b231efb4f00fa6547f77dbced8517f93fa42c15b39cd560",
        ),
        (
            "macos-15-x86_64",
            "tinymcp-0.20.7-macos-15-x86_64.tar.gz",
            "2e1bdd7ea32ff4bebc2b52ccb82f84cfc73144823fab0ef6caecff2b3aa2cdd6",
        ),
        (
            "macos-26-arm64",
            "tinymcp-0.20.7-macos-26-arm64.tar.gz",
            "277a3ac228eda959d0cc2bbce8be821cedb3cdf5b34a12416a01163471fe3e82",
        ),
        (
            "macos-26-x86_64",
            "tinymcp-0.20.7-macos-26-x86_64.tar.gz",
            "8bb28763903ff221ceedfa1d397c7b49dcafa1ec268174575f62243ba643ee2a",
        ),
        (
            "ubuntu-22.04-arm64",
            "tinymcp-0.20.7-ubuntu-22.04-arm64.tar.gz",
            "2fa08482db5fcc34201bbbdaa8b584db285542b0741e40d5fc9c50399dc000a6",
        ),
        (
            "ubuntu-22.04-x86_64",
            "tinymcp-0.20.7-ubuntu-22.04-x86_64.tar.gz",
            "f29fe3e743a6c47b29fa314abad2ac82cc95618e03e03cf7b0fe5df46f14d008",
        ),
        (
            "ubuntu-24.04-arm64",
            "tinymcp-0.20.7-ubuntu-24.04-arm64.tar.gz",
            "8931341c7fa83f78c41c177d0ab1019bce04bf4f8446f373c8d40b2e94150309",
        ),
        (
            "ubuntu-24.04-x86_64",
            "tinymcp-0.20.7-ubuntu-24.04-x86_64.tar.gz",
            "3acea494738ba99acecbe20c63191710e1366861b4d7075e05df5e6aaefd0337",
        ),
        (
            "windows-11-arm64",
            "tinymcp-0.20.7-windows-11-arm64.zip",
            "7304e873eab02ab078195ea7bf26c7b42312eb300a49ff45233ad49840ea7486",
        ),
        (
            "windows-2022-x86_64",
            "tinymcp-0.20.7-windows-2022-x86_64.zip",
            "c32f4b356644bf8ae54a8453abcb761dbce14dc693e3662ee6e719daf7288974",
        ),
        (
            "windows-2025-x86_64",
            "tinymcp-0.20.7-windows-2025-x86_64.zip",
            "1fb2b3261291c056ccda0af4f04e4752818439d7b6a5e18c41169f2fc8c67a9e",
        ),
    ];

    assert_eq!(actual, published);
}

#[test]
fn ids_and_bus_names_are_unique() {
    // Two records claiming one bus name is a conflict tinybus would only
    // surface at load time, on whichever one happened to be second.
    for (i, record) in ALL.iter().enumerate() {
        for other in &ALL[i + 1..] {
            assert_ne!(record.id, other.id, "duplicate module id");
            assert_ne!(record.bus_name, other.bus_name, "duplicate bus name");
        }
    }
}

#[test]
fn every_object_path_matches_its_bus_name() {
    // tinybus derives a module's object path from its bus name by replacing
    // dots with slashes, and admission compares the two. A mismatch here is
    // a module that downloads and then refuses to load.
    for record in ALL {
        assert_eq!(
            record.object_path,
            format!("/{}", record.bus_name.replace('.', "/")),
            "{} object path does not match its bus name",
            record.id
        );
    }
}

#[test]
fn every_digest_is_a_lowercase_sha256() {
    // An uppercase or truncated digest is refused by tinybus at download
    // time, which is a slow way to find a typo in this file.
    for record in ALL {
        for asset in record.assets {
            assert_eq!(
                asset.sha256.len(),
                64,
                "{} / {} digest is not 64 characters",
                record.id,
                asset.host_key
            );
            assert!(
                asset
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "{} / {} digest is not lowercase hex",
                record.id,
                asset.host_key
            );
        }
    }
}

#[test]
fn every_asset_name_carries_its_host_key_and_a_known_extension() {
    // tinybus selects the asset by exact name and requires a `.tar.gz` or
    // `.zip` archive. Most archive platform stems match their host keys;
    // TinyMCP's release uses the canonical `archlinux` stem for the rolling
    // Arch host keys.
    for record in ALL {
        for asset in record.assets {
            let archive_host_key = if record.id == "tinymcp" {
                asset
                    .host_key
                    .strip_prefix("archlinux-rolling-")
                    .map(|suffix| format!("archlinux-{suffix}"))
                    .unwrap_or_else(|| asset.host_key.to_owned())
            } else {
                asset.host_key.to_owned()
            };
            assert!(
                asset.archive.contains(&archive_host_key),
                "{} asset {} does not name its host key {}",
                record.id,
                asset.archive,
                asset.host_key
            );
            let windows = asset.host_key.starts_with("windows");
            assert_eq!(
                windows,
                asset.archive.ends_with(".zip"),
                "{} asset {} has the wrong archive format for its host",
                record.id,
                asset.archive
            );
            if !windows {
                assert!(asset.archive.ends_with(".tar.gz"));
            }
        }
    }
}

#[test]
fn every_asset_name_carries_the_pinned_version() {
    // The digests and the version have to describe one release; an asset
    // left behind at an older version would download bytes the digest
    // beside it never matched.
    for record in ALL {
        for asset in record.assets {
            assert!(
                asset.archive.contains(record.version),
                "{} asset {} is not from version {}",
                record.id,
                asset.archive,
                record.version
            );
        }
    }
}

#[test]
fn the_release_url_is_a_tag_on_github() {
    // tinybus refuses a URL that is not a tag, because a branch URL names
    // bytes that can change under a digest that was checked once.
    for record in ALL.iter().filter(|record| !record.assets.is_empty()) {
        assert!(
            record.release_url.starts_with("https://github.com/"),
            "{} release url is not a GitHub URL",
            record.id
        );
        assert!(
            record.release_url.contains("/releases/tag/"),
            "{} release url is not a tag",
            record.id
        );
        assert!(
            record.release_url.ends_with(record.version),
            "{} release url does not name version {}",
            record.id,
            record.version
        );
    }
}

/// Every host key `platform` can produce, across the supported triples.
fn every_host_key() -> Vec<String> {
    let hosts = [
        ("linux", "x86_64", Some((2, 39))),
        ("linux", "aarch64", Some((2, 39))),
        ("linux", "x86_64", Some((2, 35))),
        ("linux", "aarch64", Some((2, 35))),
        ("macos", "x86_64", None),
        ("macos", "aarch64", None),
        ("windows", "x86_64", None),
        ("windows", "aarch64", None),
    ];
    let mut keys: Vec<String> = hosts
        .into_iter()
        .flat_map(|(os, arch, glibc)| candidates_for(os, arch, glibc))
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

fn supported_host_keys(_record: &super::ModuleRecord) -> Vec<String> {
    every_host_key()
}

#[test]
fn a_record_that_pins_a_release_covers_every_host_the_platform_table_offers() {
    // The two tables are written independently and would drift silently:
    // `platform` offering a key no release publishes turns a supported host
    // into an "unsupported host" at first use.
    //
    // Scoped to records that pin a release at all. A record with no assets
    // is a module this build knows but has no published artifact for; it
    // loads from a developer build or the module search path, and asserting
    // release coverage for a release that does not exist would only assert
    // that it does not exist. The partial-coverage case — the one that is
    // actually a bug — is caught below.
    for record in ALL.iter().filter(|record| !record.assets.is_empty()) {
        for key in supported_host_keys(record) {
            assert!(
                record.asset_for(&key).is_some(),
                "{} publishes no asset for {key}, which the platform table would ask for",
                record.id
            );
        }
    }
}

#[test]
fn a_record_publishes_for_every_host_or_for_none() {
    // Partial coverage is the drift that hurts: it looks supported until a
    // user on the missing platform reaches the feature. All-or-nothing keeps
    // "not published yet" distinguishable from "published and incomplete".
    for record in ALL {
        let host_keys = supported_host_keys(record);
        let covered = host_keys
            .into_iter()
            .filter(|key| record.asset_for(key).is_some())
            .count();
        assert!(
            covered == 0 || covered == supported_host_keys(record).len(),
            "{} publishes assets for {covered} of {} host keys",
            record.id,
            supported_host_keys(record).len()
        );
    }
}

#[test]
fn find_resolves_known_ids_only() {
    assert!(find("tinymcp").is_some());
    assert!(find("not-a-module").is_none());
}

#[test]
fn every_record_names_a_source_manifest_that_exists_in_its_submodule() {
    let vendor = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor");
    for record in ALL {
        let spec = &record.source;
        assert!(!spec.package.is_empty(), "{}: package", record.id);
        assert!(!spec.lib_name.is_empty(), "{}: lib_name", record.id);
        assert_eq!(spec.submodule, record.id, "{}: submodule dir", record.id);
        let manifest = vendor.join(spec.submodule).join(spec.manifest);
        assert!(
            manifest.is_file(),
            "{}: source manifest {} is missing (is the submodule initialised?)",
            record.id,
            spec.manifest
        );
    }
}

#[test]
fn source_artifact_file_names_follow_the_platform_convention() {
    for record in ALL {
        let name = record.source.artifact_filename();
        assert!(name.contains(record.source.lib_name), "{}", record.id);
        if cfg!(target_os = "linux") {
            assert!(name.starts_with("lib") && name.ends_with(".so"), "{name}");
        }
    }
}

#[test]
fn tinysearch_registry_matches_bus_contract_and_published_release() {
    let search = find("tinysearch").expect("compiled search module");
    assert_eq!(search.bus_name, tinysearch_bus::names::INTERFACE);
    assert_eq!(search.object_path, tinysearch_bus::names::OBJECT_PATH);
    assert_eq!(search.version, "0.5.8");
    assert_eq!(tinysearch_bus::CONTRACT_VERSION, (2, 2));
    assert_eq!(
        search.asset_for("ubuntu-24.04-x86_64").unwrap().sha256,
        "bf82d1eddffd9c6ff7e500aa6ada50877e4a106163c9b2e3420617885f27bb7d"
    );
}
