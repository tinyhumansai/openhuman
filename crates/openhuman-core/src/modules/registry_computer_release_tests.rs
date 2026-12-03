use super::*;

#[test]
fn tinycomputer_registry_matches_bus_contract_and_published_release() {
    let desktop = find("tinycomputer").expect("compiled computer module");
    assert_eq!(desktop.bus_name, tinycomputer_bus::names::INTERFACE);
    assert_eq!(desktop.object_path, tinycomputer_bus::names::OBJECT_PATH);
    assert_eq!(desktop.version, "0.20.0");
    assert_eq!(tinycomputer_bus::CONTRACT_VERSION, (3, 3));

    let mut actual = desktop
        .assets
        .iter()
        .map(|asset| (asset.host_key, asset.archive, asset.sha256))
        .collect::<Vec<_>>();
    let mut published = [
        (
            "archlinux-arm64",
            "tinycomputer-0.20.0-archlinux-arm64.tar.gz",
            "c7b1dc902eb966079e6a5e98a001758c14b2249cb1507d6856bdbd1d162336fb",
        ),
        (
            "archlinux-x86_64",
            "tinycomputer-0.20.0-archlinux-x86_64.tar.gz",
            "e5e2a86709f20a63070d72681845fdcd6e693dc26ff89da98b5ffd3ea5ea96fd",
        ),
        (
            "fedora-43-arm64",
            "tinycomputer-0.20.0-fedora-43-arm64.tar.gz",
            "8968c8373c512574b16a4ec878bae05b86c89b96b1baea0624da9c7ca52b63a7",
        ),
        (
            "fedora-43-x86_64",
            "tinycomputer-0.20.0-fedora-43-x86_64.tar.gz",
            "24d2817e5db7e3275f32e15fc5fa0f56a3b78d8b5a854965bec62f4fe86e89ea",
        ),
        (
            "fedora-44-arm64",
            "tinycomputer-0.20.0-fedora-44-arm64.tar.gz",
            "d715e69c6374236de154095c47ba4229b2161bec0737d61240ea448025b26839",
        ),
        (
            "fedora-44-x86_64",
            "tinycomputer-0.20.0-fedora-44-x86_64.tar.gz",
            "14d7dbece8ab1bf0e4cf01375f097102762ed656a6dd4a1405e3ab92f654632a",
        ),
        (
            "macos-15-arm64",
            "tinycomputer-0.20.0-macos-15-arm64.tar.gz",
            "e45cd1094d0517e2a74f4014f2eb7a58c159bb9cc5edbdc8c00796b19055ffc3",
        ),
        (
            "macos-15-x86_64",
            "tinycomputer-0.20.0-macos-15-x86_64.tar.gz",
            "09adc15f8b258b392180e6f2ef92a47af6d42720072a4ba0a8bd4fb06cb6be90",
        ),
        (
            "macos-26-arm64",
            "tinycomputer-0.20.0-macos-26-arm64.tar.gz",
            "793fd83f1dd984eeeb45d377f8ff6fe6457e104efdbab53b34f65b289d89cc66",
        ),
        (
            "macos-26-x86_64",
            "tinycomputer-0.20.0-macos-26-x86_64.tar.gz",
            "cc147cd0e71e511ecff516067eab09fc2be6e7642bc1235cd7ebb397a1ce3c8d",
        ),
        (
            "ubuntu-22.04-arm64",
            "tinycomputer-0.20.0-ubuntu-22.04-arm64.tar.gz",
            "c45cd4f257286a7cebf6e00d83e833a2752c034724def9fd1970bfd1011789cf",
        ),
        (
            "ubuntu-22.04-x86_64",
            "tinycomputer-0.20.0-ubuntu-22.04-x86_64.tar.gz",
            "a30ec896e11823b6226e163d8f84d6dfb89e17c6b3dff749bf6114a4abbdac09",
        ),
        (
            "ubuntu-24.04-arm64",
            "tinycomputer-0.20.0-ubuntu-24.04-arm64.tar.gz",
            "336bde0b66ca2bc8772af6944c18ff2d210bb8f3a0cbf8eb568a0813609a888f",
        ),
        (
            "ubuntu-24.04-x86_64",
            "tinycomputer-0.20.0-ubuntu-24.04-x86_64.tar.gz",
            "8b8ca5fa4accc01573fdd29c1cad4f9f8e4fa0ecbd1210781dc3317c114ffff7",
        ),
        (
            "windows-11-arm64",
            "tinycomputer-0.20.0-windows-11-arm64.zip",
            "9a772c44db67d8db72512a3a93b14ffa15a325bebf5e6665ee0b075e4c7a949c",
        ),
        (
            "windows-2022-x86_64",
            "tinycomputer-0.20.0-windows-2022-x86_64.zip",
            "7b43999f068dce867c505807e870e1fe5a0bdcf5a39127ee1e0adc34da95ec1c",
        ),
        (
            "windows-2025-x86_64",
            "tinycomputer-0.20.0-windows-2025-x86_64.zip",
            "656146334a94158645367880c787dd4eba19854f5d08d1e33bb7736838b99d81",
        ),
    ];
    assert_eq!(desktop.assets.len(), published.len());
    actual.sort_unstable();
    published.sort_unstable();
    assert_eq!(actual, published);
}
