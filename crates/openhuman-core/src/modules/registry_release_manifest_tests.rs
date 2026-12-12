use super::*;

#[cfg(feature = "security-module")]
#[test]
fn tinysecurity_registry_matches_the_published_release_manifest() {
    let security = find("tinysecurity").expect("compiled TinySecurity module");
    assert_eq!(security.version, "0.21.2");
    assert_eq!(tinysecurity_bus::CONTRACT_VERSION, (2, 2));
    assert_eq!(
        security.release_url,
        "https://github.com/tinyhumansai/tinysecurity/releases/tag/v0.21.2"
    );

    let mut actual = security
        .assets
        .iter()
        .map(|asset| (asset.host_key, asset.archive, asset.sha256))
        .collect::<Vec<_>>();
    actual.sort_unstable();
    let mut published = [
        (
            "macos-15-arm64",
            "tinysecurity-module-0.21.2-macos-15-arm64.tar.gz",
            "479ee242c9c5982df4abccc4db67287ec7aaef0a5e7fa0a21281b629b97548b9",
        ),
        (
            "macos-15-x86_64",
            "tinysecurity-module-0.21.2-macos-15-x86_64.tar.gz",
            "37bb53ace7184995a0bae4145a5f516c3467e90cbc56fef602329f44fe53dafc",
        ),
        (
            "macos-26-arm64",
            "tinysecurity-module-0.21.2-macos-26-arm64.tar.gz",
            "5498c88c629540dcf00445cf8c97070ca816f095e6cad0232435fd8402b1bd68",
        ),
        (
            "macos-26-x86_64",
            "tinysecurity-module-0.21.2-macos-26-x86_64.tar.gz",
            "1293d299b5af352567f43f59fdcb2e43bb94145712788b97d9ebda1164444beb",
        ),
        (
            "ubuntu-22.04-arm64",
            "tinysecurity-module-0.21.2-ubuntu-22.04-arm64.tar.gz",
            "91f0e3b98bb302f2d1f9d5f1d27e2e42c3b768496fa6c236ba3e28e5da389545",
        ),
        (
            "ubuntu-22.04-x86_64",
            "tinysecurity-module-0.21.2-ubuntu-22.04-x86_64.tar.gz",
            "98c2da0c4a30b0d458d33ae742420addec97e7f1e6d24d0c4b5cde696ad8afcc",
        ),
        (
            "ubuntu-24.04-arm64",
            "tinysecurity-module-0.21.2-ubuntu-24.04-arm64.tar.gz",
            "aee7dcd498a2bc04f93cc16e214eef22ff3cb7e3ed1f0f5813ae9d44816c9fbd",
        ),
        (
            "ubuntu-24.04-x86_64",
            "tinysecurity-module-0.21.2-ubuntu-24.04-x86_64.tar.gz",
            "02dc0e0768f444725c81f6c8770aa28ea74833248e4c0138266faf0bd20d375f",
        ),
        (
            "windows-11-arm64",
            "tinysecurity-module-0.21.2-windows-11-arm64.zip",
            "7020fe672e632acc742392d43774b522d53e74acdb806e43da96c0b1a60976b9",
        ),
        (
            "windows-2022-x86_64",
            "tinysecurity-module-0.21.2-windows-2022-x86_64.zip",
            "52ef1135c094b81da72e86546055ca9bdb777208c9de00ed56daab04f88da5dc",
        ),
        (
            "windows-2025-x86_64",
            "tinysecurity-module-0.21.2-windows-2025-x86_64.zip",
            "162d666fb519e7f34dfa1213521e9d9de4c4e2ada02d5fcdd5bc08d61af4d8ee",
        ),
    ];
    published.sort_unstable();
    assert_eq!(actual, published);
}

#[test]
fn tinychannels_registry_matches_scoped_runtime_release() {
    let record = find("tinychannels").expect("compiled TinyChannels module");
    assert_eq!(record.version, "0.2.2");
    assert_eq!(tinychannels_bus::CONTRACT_VERSION, 33);
    assert_eq!(
        tinychannels_bus::module_relay::MODULE_OPERATION_VERSION,
        (1, 25)
    );
    let expected = [
        (
            "archlinux-arm64",
            "tinychannels-module-0.2.2-archlinux-arm64.tar.gz",
            "2895b9570f82d8aba2025a19fae5a88871f78fc0b23d885eb24c3919814b117a",
        ),
        (
            "archlinux-x86_64",
            "tinychannels-module-0.2.2-archlinux-x86_64.tar.gz",
            "12ca6f9b4db8f082836967bc2114b547e0fc517713a0889f960604e78b13fdd2",
        ),
        (
            "fedora-43-arm64",
            "tinychannels-module-0.2.2-fedora-43-arm64.tar.gz",
            "792b5721843666043dd6b82e7ca4a2b27ba8a90db4b26581549ff683d2791935",
        ),
        (
            "fedora-43-x86_64",
            "tinychannels-module-0.2.2-fedora-43-x86_64.tar.gz",
            "eccb18a5a9fa538208fc1e11ad1347fd657c9c5570dc28af2f3806f88563940a",
        ),
        (
            "fedora-44-arm64",
            "tinychannels-module-0.2.2-fedora-44-arm64.tar.gz",
            "a55abc74d4cd71a9063a9a408adc2c401cf1f8693d7b3efe41d1c87f44f0984a",
        ),
        (
            "fedora-44-x86_64",
            "tinychannels-module-0.2.2-fedora-44-x86_64.tar.gz",
            "9374e61ca21055d60a7ef06f6fce48a273cd597a3e301c8bfe49e256e2e25eb5",
        ),
        (
            "macos-15-arm64",
            "tinychannels-module-0.2.2-macos-15-arm64.tar.gz",
            "091b98ec7a2a8f758676330e6f790868f43eb51189acfefb60e6ce5540e11bf5",
        ),
        (
            "macos-15-x86_64",
            "tinychannels-module-0.2.2-macos-15-x86_64.tar.gz",
            "603c8150554a6119e320ee1d9b0d82844e91cd0cac89bc68c3ac73d4509170c1",
        ),
        (
            "macos-26-arm64",
            "tinychannels-module-0.2.2-macos-26-arm64.tar.gz",
            "b23bb86a25261c9e33c85006f050cac6057bffe58f28c0bebdd35c4d3e4293d2",
        ),
        (
            "macos-26-x86_64",
            "tinychannels-module-0.2.2-macos-26-x86_64.tar.gz",
            "4f771edf8e38c0964ecb4a1952b504640b99c53b44b351aa126b6a1f0788e1f5",
        ),
        (
            "ubuntu-22.04-arm64",
            "tinychannels-module-0.2.2-ubuntu-22.04-arm64.tar.gz",
            "5c3ab9908768f1586eaa41fd7063df698a767c1d391c282a908ba9452150730d",
        ),
        (
            "ubuntu-22.04-x86_64",
            "tinychannels-module-0.2.2-ubuntu-22.04-x86_64.tar.gz",
            "72af42b603f6e3ddb98c1e6a9daefdbd023a81cf80da75de932decfbc4318daf",
        ),
        (
            "ubuntu-24.04-arm64",
            "tinychannels-module-0.2.2-ubuntu-24.04-arm64.tar.gz",
            "64aa2754b641446c088f26dfd6c1cf8fd0eb3faf1f9f9c98a0f9b41f1e775891",
        ),
        (
            "ubuntu-24.04-x86_64",
            "tinychannels-module-0.2.2-ubuntu-24.04-x86_64.tar.gz",
            "fe9e57eaf3ae0fb209acfcd42c8a628205815b8ab6b300aad81adedcadc0c579",
        ),
        (
            "windows-11-arm64",
            "tinychannels-module-0.2.2-windows-11-arm64.zip",
            "fe48a46900a74450785886bf9fa498f319e805604ab3fed6273169836c51a3f2",
        ),
        (
            "windows-2022-x86_64",
            "tinychannels-module-0.2.2-windows-2022-x86_64.zip",
            "c508c98596b5ac42d0e3cf4132cfaf1fa4b100207b292f1dd73ae964c6e371db",
        ),
        (
            "windows-2025-x86_64",
            "tinychannels-module-0.2.2-windows-2025-x86_64.zip",
            "e773331a87fbe75906fbffeeba6759e1f643efea51e756020ac6ed6158524d16",
        ),
    ];
    assert_eq!(record.assets.len(), expected.len());
    for (key, archive, sha256) in expected {
        let asset = record.asset_for(key).expect("supported platform asset");
        assert_eq!(asset.archive, archive);
        assert_eq!(asset.sha256, sha256);
    }
}

#[cfg(feature = "voice")]
#[test]
fn voice_capture_release_pins_summary_contract_and_every_platform_digest() {
    let record = find("tinyvoice").unwrap();
    assert_eq!(record.version, "0.4.3");
    assert_eq!(tinyvoice_bus::CONTRACT_VERSION, (1, 12));
    let expected = [
        (
            "archlinux-arm64",
            "tinyvoice-module-0.4.3-archlinux-arm64.tar.gz",
            "d17a2610a57e023f1492301fd49bbf9ccfe14382add281f4cc0f0ea11b82bcb3",
        ),
        (
            "archlinux-x86_64",
            "tinyvoice-module-0.4.3-archlinux-x86_64.tar.gz",
            "3cef1a9d35c9637a1a31513f1d172717d1293eb7958ee380f773475f33d8979d",
        ),
        (
            "fedora-43-arm64",
            "tinyvoice-module-0.4.3-fedora-43-arm64.tar.gz",
            "565c95f7a677f8d7c619c16ec0bc31c3abbc1b5863fa1f1c8616d25607c71788",
        ),
        (
            "fedora-43-x86_64",
            "tinyvoice-module-0.4.3-fedora-43-x86_64.tar.gz",
            "3d8ef34b8120edd13496a3b51178048ab489f3281fa9bb36890999ea10c01228",
        ),
        (
            "fedora-44-arm64",
            "tinyvoice-module-0.4.3-fedora-44-arm64.tar.gz",
            "21bdaf1e19c1ca858124a38eff712bc7d2b49c6a2806902e93525029de5fae2a",
        ),
        (
            "fedora-44-x86_64",
            "tinyvoice-module-0.4.3-fedora-44-x86_64.tar.gz",
            "ec84a82551cc61bd03a305d7004b763e03dda56b9cfe70d2ab9dc57395f3f1af",
        ),
        (
            "macos-15-arm64",
            "tinyvoice-module-0.4.3-macos-15-arm64.tar.gz",
            "181b588bef33710e2ae3e35bd17da3d3f1390ca6278548cdfbc9321e3a0f2470",
        ),
        (
            "macos-15-x86_64",
            "tinyvoice-module-0.4.3-macos-15-x86_64.tar.gz",
            "ee08802d3b39d2afcbc8cc445ae5c61584d3099df0d1efa2458cfa4648f0ad28",
        ),
        (
            "macos-26-arm64",
            "tinyvoice-module-0.4.3-macos-26-arm64.tar.gz",
            "af827579dded0d0c6b307f332d6907be258831b2b21dd8595a807052d5879acf",
        ),
        (
            "macos-26-x86_64",
            "tinyvoice-module-0.4.3-macos-26-x86_64.tar.gz",
            "b253819adf530d0a97c0299850f4aa72574a4dc4147afce8677240b3abf06cbc",
        ),
        (
            "ubuntu-22.04-arm64",
            "tinyvoice-module-0.4.3-ubuntu-22.04-arm64.tar.gz",
            "dc3a472a525cfe91940bcb30696af3d5c5a2f1a2378d40d282b4834c28187750",
        ),
        (
            "ubuntu-22.04-x86_64",
            "tinyvoice-module-0.4.3-ubuntu-22.04-x86_64.tar.gz",
            "f69566e150bc27b6bbf93eaf5fbf49221e2264bc983ea9f67c5fa96f039b2a3b",
        ),
        (
            "ubuntu-24.04-arm64",
            "tinyvoice-module-0.4.3-ubuntu-24.04-arm64.tar.gz",
            "9cfe3429144f54d12cc3150b3e88ee77748015099b746cabd659bc78dcae8e30",
        ),
        (
            "ubuntu-24.04-x86_64",
            "tinyvoice-module-0.4.3-ubuntu-24.04-x86_64.tar.gz",
            "06d1756f6b470034e83f40d61bdda7d353e9be9df9cdfbd5e6160bfcc300ef1f",
        ),
        (
            "windows-11-arm64",
            "tinyvoice-module-0.4.3-windows-11-arm64.zip",
            "789ba0cbe7f46888493786d76e31b4c5e8c1c20375563c9632ff332f6718f972",
        ),
        (
            "windows-2022-x86_64",
            "tinyvoice-module-0.4.3-windows-2022-x86_64.zip",
            "1c6259d330e5b134a829d4dbdfb8daa2d29f3754f51ab3507a3b28e51f63e9d2",
        ),
        (
            "windows-2025-x86_64",
            "tinyvoice-module-0.4.3-windows-2025-x86_64.zip",
            "b2311f4895ba74b5ec359202d06dc951c0430311f1e38d2dd659e2b030748059",
        ),
    ];
    assert_eq!(record.assets.len(), expected.len());
    for (key, archive, digest) in expected {
        let asset = record.asset_for(key).unwrap();
        assert_eq!(asset.archive, archive);
        assert_eq!(asset.sha256, digest);
    }
}
