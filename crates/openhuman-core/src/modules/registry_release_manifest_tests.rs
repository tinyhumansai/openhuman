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
    assert_eq!(record.version, "0.4.4");
    assert_eq!(tinyvoice_bus::CONTRACT_VERSION, (1, 12));
    let expected = [
        (
            "archlinux-arm64",
            "tinyvoice-module-0.4.4-archlinux-arm64.tar.gz",
            "436c3bb16da6cd2f1a1b464824c6858a6328dda901c6c4aa5b5b43ba84dc2f6a",
        ),
        (
            "archlinux-x86_64",
            "tinyvoice-module-0.4.4-archlinux-x86_64.tar.gz",
            "dbde1ebf00d4a37fe1693cd1ba40579df977b73ff93da1f6ac0166ae310c8da9",
        ),
        (
            "fedora-43-arm64",
            "tinyvoice-module-0.4.4-fedora-43-arm64.tar.gz",
            "1071c911f5d031e2b85ca00ddbe651cd9881f902e059e9eb52024153bd8fa1c5",
        ),
        (
            "fedora-43-x86_64",
            "tinyvoice-module-0.4.4-fedora-43-x86_64.tar.gz",
            "48005863105041c93734f6211e02df577bea2f76ee98e68c426233ccb072f2cd",
        ),
        (
            "fedora-44-arm64",
            "tinyvoice-module-0.4.4-fedora-44-arm64.tar.gz",
            "4f71613c26ea620eca41e3561f55c3e496dcb60895991b2af93b43f81e8c8922",
        ),
        (
            "fedora-44-x86_64",
            "tinyvoice-module-0.4.4-fedora-44-x86_64.tar.gz",
            "4e2e55f93a98c367a004d7c880251b138e426da4a5cb352fc0f352bccfda5dc4",
        ),
        (
            "macos-15-arm64",
            "tinyvoice-module-0.4.4-macos-15-arm64.tar.gz",
            "7b42528b1eb3f71f80b37a0fe3a4b8305a780c12b29b3fb7d8582018d7409e4d",
        ),
        (
            "macos-15-x86_64",
            "tinyvoice-module-0.4.4-macos-15-x86_64.tar.gz",
            "ace11a3bbc407f489051bd33206e525cfb176d07c4ff8544852dc425387de0af",
        ),
        (
            "macos-26-arm64",
            "tinyvoice-module-0.4.4-macos-26-arm64.tar.gz",
            "f789e35f209bfd055532fc8d982529acceaf791b8f9c7a45b06d80fe578a401d",
        ),
        (
            "macos-26-x86_64",
            "tinyvoice-module-0.4.4-macos-26-x86_64.tar.gz",
            "50a7290feda8258ab44d736188cd6e7def9f87263b44437b8a8400d2c224ba8f",
        ),
        (
            "ubuntu-22.04-arm64",
            "tinyvoice-module-0.4.4-ubuntu-22.04-arm64.tar.gz",
            "2955407077d89b29f19a82f693e2189201131b3415fa525f3f1077bf27198638",
        ),
        (
            "ubuntu-22.04-x86_64",
            "tinyvoice-module-0.4.4-ubuntu-22.04-x86_64.tar.gz",
            "973c10d36651515016853804d696bcc0ac199700a12e7004f9bc9b27039f2aaf",
        ),
        (
            "ubuntu-24.04-arm64",
            "tinyvoice-module-0.4.4-ubuntu-24.04-arm64.tar.gz",
            "80f335294826d40ecd2327f5c9f953549a17d51de4f197346c4d43f4aff6e0a0",
        ),
        (
            "ubuntu-24.04-x86_64",
            "tinyvoice-module-0.4.4-ubuntu-24.04-x86_64.tar.gz",
            "4d4af5cc3caf06391165bc7c0318f88fb855219f50ec8e00e21fa4d60a6e7b2f",
        ),
        (
            "windows-11-arm64",
            "tinyvoice-module-0.4.4-windows-11-arm64.zip",
            "6c30bd3ced79fb8181aa5abb29bcd7b82d27f50e8baccdcbb84b9476a1d72a67",
        ),
        (
            "windows-2022-x86_64",
            "tinyvoice-module-0.4.4-windows-2022-x86_64.zip",
            "10212207d3e30c45025f5a124de543ea11803853c528f25937c380b7270641cc",
        ),
        (
            "windows-2025-x86_64",
            "tinyvoice-module-0.4.4-windows-2025-x86_64.zip",
            "a1a6f9a161d858fa0d3da00d3d5a11a7af962bc99ff106cd2bbf58a4fe768d64",
        ),
    ];
    assert_eq!(record.assets.len(), expected.len());
    for (key, archive, digest) in expected {
        let asset = record.asset_for(key).unwrap();
        assert_eq!(asset.archive, archive);
        assert_eq!(asset.sha256, digest);
    }
}
