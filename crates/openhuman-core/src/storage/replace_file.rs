use std::path::Path;

/// Replace `path` with `bytes`: the bytes go to a new file beside it that is
/// then renamed over it, so a link at `path` is replaced, not written through.
pub fn replace_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    tinystoragedrivers_document::fsio::write_atomic(path, bytes)
        .map_err(|error| std::io::Error::other(error.to_string()))
}
