use super::*;

#[test]
fn tinycomputer_registry_matches_bus_contract_and_published_release() {
    let desktop = find("tinycomputer").expect("compiled computer module");
    assert_eq!(desktop.bus_name, tinycomputer_bus::names::INTERFACE);
    assert_eq!(desktop.object_path, tinycomputer_bus::names::OBJECT_PATH);
    assert_eq!(desktop.version, "0.21.0");
    assert_eq!(tinycomputer_bus::CONTRACT_VERSION, (3, 3));

    let mut actual = desktop
        .assets
        .iter()
        .map(|asset| (asset.host_key, asset.archive, asset.sha256))
        .collect::<Vec<_>>();
    let mut published = [
        (
            "archlinux-arm64",
            "tinycomputer-0.21.0-archlinux-arm64.tar.gz",
            "7f194be3e4e817dae4f315cd828f48ddde5717fa5b49d34fb9af3c8dbee25443",
        ),
        (
            "archlinux-x86_64",
            "tinycomputer-0.21.0-archlinux-x86_64.tar.gz",
            "09ac53075d78ccaf5d4b5b1dc072ed1d23701553a44be406ba834cd7b7439e92",
        ),
        (
            "fedora-43-arm64",
            "tinycomputer-0.21.0-fedora-43-arm64.tar.gz",
            "29d5c27e6fffd477fc0c9ab46351390db5d762b32ffbf9dfb489911df4da8347",
        ),
        (
            "fedora-43-x86_64",
            "tinycomputer-0.21.0-fedora-43-x86_64.tar.gz",
            "c9bdd12b1e2a50e7b28565db8a88ccb1020c22a883725c53269e65444fd87ec7",
        ),
        (
            "fedora-44-arm64",
            "tinycomputer-0.21.0-fedora-44-arm64.tar.gz",
            "27789f3027acde86a9221b153007cd797d01aac644b54e0690d39e6ba80f9750",
        ),
        (
            "fedora-44-x86_64",
            "tinycomputer-0.21.0-fedora-44-x86_64.tar.gz",
            "ca16d359bfc523cbfd58b6097056117df629d4bd677479ff28bce60047679d30",
        ),
        (
            "macos-15-arm64",
            "tinycomputer-0.21.0-macos-15-arm64.tar.gz",
            "94a82ac022201bf6ef1f6c6be1a9a8a60e13de8dcca8f003b4b19954bd02e4ec",
        ),
        (
            "macos-15-x86_64",
            "tinycomputer-0.21.0-macos-15-x86_64.tar.gz",
            "3f991634fe1d617365ce69bfbdb65e3da185a962f684c92abfe5eb2392de81a8",
        ),
        (
            "macos-26-arm64",
            "tinycomputer-0.21.0-macos-26-arm64.tar.gz",
            "4ffb621adf17242875265cfaad7266e2f42f3431e234c6f8a893a99d4b32da12",
        ),
        (
            "macos-26-x86_64",
            "tinycomputer-0.21.0-macos-26-x86_64.tar.gz",
            "1453c9437a0be84af86a6031226879990446c653d87719d8ab15d08a82beffc7",
        ),
        (
            "ubuntu-22.04-arm64",
            "tinycomputer-0.21.0-ubuntu-22.04-arm64.tar.gz",
            "fff51dd8fd779f5c1dbfe253cf7a28ca380ed87cd2c279488238f4d32edcbbdb",
        ),
        (
            "ubuntu-22.04-x86_64",
            "tinycomputer-0.21.0-ubuntu-22.04-x86_64.tar.gz",
            "fb31c56d3902af82107de8e623a40c837350920647dbbf1896ef12a377e6d4b1",
        ),
        (
            "ubuntu-24.04-arm64",
            "tinycomputer-0.21.0-ubuntu-24.04-arm64.tar.gz",
            "0957e820535b54d6f9c1b06ddf92513f575e5d3875b8cfc45f5ea3134d572821",
        ),
        (
            "ubuntu-24.04-x86_64",
            "tinycomputer-0.21.0-ubuntu-24.04-x86_64.tar.gz",
            "0cfdd6f224bf526ea01046ada0aed6932ce038ffa4c41f4993996be754f4c9e1",
        ),
        (
            "windows-11-arm64",
            "tinycomputer-0.21.0-windows-11-arm64.zip",
            "ab47ab49e83ea091d2f244f5e3fff90865c20a15110074d1dbd3a2c41289c2dc",
        ),
        (
            "windows-2022-x86_64",
            "tinycomputer-0.21.0-windows-2022-x86_64.zip",
            "4262e38496b78a8c95e65efcdc80065c0ee3fa0da38368d2c6269a46c24bdd5f",
        ),
        (
            "windows-2025-x86_64",
            "tinycomputer-0.21.0-windows-2025-x86_64.zip",
            "9430b1ac77077343bed92406fada5fe011dd20a568fa5264b8ab6e750d44ab50",
        ),
    ];
    assert_eq!(desktop.assets.len(), published.len());
    actual.sort_unstable();
    published.sort_unstable();
    assert_eq!(actual, published);
}
