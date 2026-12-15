//! Digest gate for tests that load the published TinyFlows v0.9.7 module.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const V0_9_7_MODULE_HASHES: &[&str] = &[
    // tinyflows-module-0.9.7-macos-15-arm64.tar.gz
    "e80aba888968820572680d0907e2f2569317a15449eb225c4de1469941586c63",
    // tinyflows-module-0.9.7-macos-15-x86_64.tar.gz
    "7adcca81f4340538fd1f09154e8ce5069834382f3504a5f1588b182987b0453e",
    // tinyflows-module-0.9.7-macos-26-arm64.tar.gz
    "f45db83b68b8c805cbab049a1f7b67844e0dc85d05cbf55a3b91495688d032d7",
    // tinyflows-module-0.9.7-macos-26-x86_64.tar.gz
    "7512c0077e889d48f0df732abedce25d07e71bc01770dfb00f8a6f5609ff3932",
    // tinyflows-module-0.9.7-ubuntu-22.04-arm64.tar.gz
    "ae0cdfb9399fcab7108450a044243bbfedb4b875d9601597e7573ab977a16ce4",
    // tinyflows-module-0.9.7-ubuntu-22.04-x86_64.tar.gz
    "ea024ffb0e06214a698ccbd40cae7de5d2d39a3fb2e1f4452340ffb39b2c015a",
    // tinyflows-module-0.9.7-ubuntu-24.04-arm64.tar.gz
    "52c141859dc5a42ee6c8d7835ef25731a25f8a839a4a95f315777e70cb6812c8",
    // tinyflows-module-0.9.7-ubuntu-24.04-x86_64.tar.gz
    "9e4086554b1b514e69b12438722dcf27deaec6fd33839358fca9f12374c7158e",
    // tinyflows-module-0.9.7-windows-11-arm64.zip
    "1c300af801359c15d65837b8a0a5e82e10e8516e685367cb9926ddab162dc37e",
    // tinyflows-module-0.9.7-windows-2022-x86_64.zip
    "0bdf12468047304123fb670c05579a95161cd65c8c4ce79c43eaa013f46d04e9",
    // tinyflows-module-0.9.7-windows-2025-x86_64.zip
    "36184a8b4f206e43f88ac8f487926ef8b53684e46a1faae8ae65e514efb11fcb",
];

/// Finds the staged platform artifact and confirms it matches a published v0.9.7 bundle.
pub fn staged_v0_9_7_module() -> (PathBuf, String) {
    let artifact = openhuman_core::modules::local_artifact("tinyflows")
        .expect("stage the published TinyFlows v0.9.7 module on OPENHUMAN_MODULE_PATH");
    let digest = verify_v0_9_7_module(&artifact);
    (artifact, digest)
}

/// Confirms `artifact` is one of the public platform bundles for v0.9.7.
pub fn verify_v0_9_7_module(artifact: &Path) -> String {
    let digest = hex::encode(Sha256::digest(
        std::fs::read(artifact).expect("read staged TinyFlows native artifact"),
    ));
    assert!(
        V0_9_7_MODULE_HASHES.contains(&digest.as_str()),
        "staged TinyFlows library is not a published v0.9.7 module: {} sha256={digest}",
        artifact.display()
    );
    digest
}
