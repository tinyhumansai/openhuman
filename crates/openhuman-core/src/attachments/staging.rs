//! Staging `[IMAGE:]` / `[FILE:]` markers in a turn into stored attachments.

use super::*;

/// Stage every original before scanning or persistence. Failure rejects the
/// turn rather than silently discarding an accepted upload.
pub(crate) async fn stage(
    message: &str,
    thread: &str,
    config: &Config,
    scope: &AttachmentAccessScope,
) -> anyhow::Result<String> {
    let (text, images) = markers::parse_image_markers(message);
    let (_, files) = markers::parse_file_markers(&text);
    if scope.external_channel && (!images.is_empty() || !files.is_empty()) {
        anyhow::bail!("local attachment reads are disabled for external channel input");
    }
    check_counts(config, images.len(), files.len())?;
    let (_, image_mb) = config.multimodal.effective_limits();
    let (max_files, file_mb, max_text) = config.multimodal_files.effective_limits();
    let client = fetch_client();
    let mut file_count = files.len();
    let mut out = String::new();
    let mut rest = message;
    loop {
        let next = [("[IMAGE:", true), ("[FILE:", false)]
            .into_iter()
            .filter_map(|(prefix, image)| rest.find(prefix).map(|start| (start, prefix, image)))
            .min_by_key(|(start, _, _)| *start);
        let Some((start, prefix, image)) = next else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..start]);
        let tail = &rest[start + prefix.len()..];
        let end = tail
            .find(']')
            .ok_or_else(|| anyhow::anyhow!("unterminated attachment marker"))?;
        let source = tail[..end].trim();
        if source.is_empty() {
            anyhow::bail!("empty attachment reference");
        }
        let max_bytes = if image { image_mb } else { file_mb } * 1024 * 1024;
        let remote = remote_fetch_allowed(
            config,
            if image {
                config.multimodal.allow_remote_fetch
            } else {
                config.multimodal_files.allow_remote_fetch
            },
        );
        let limits = FileLimits {
            max_files: max_files.max(1),
            max_file_size_mb: max_bytes / 1024 / 1024,
            max_extracted_text_chars: max_text,
            allow_remote_fetch: remote,
            allowed_mime_types: Vec::new(),
        };
        let source = if !source.starts_with("data:")
            && !source.starts_with("http://")
            && !source.starts_with("https://")
        {
            let local = legacy::migrate_path(config, source, scope)
                .await?
                .unwrap_or_else(|| source.into());
            resolve_path(config, &local, scope)
                .await?
                .to_string_lossy()
                .into_owned()
        } else {
            source.to_string()
        };
        let resolved = resolve_attachment(
            &source,
            &limits,
            max_bytes,
            &client,
            UnknownMimePolicy::Accept,
        )
        .await?;
        let typed_image = stored_mime(&resolved.mime, &resolved.bytes).starts_with("image/");
        if typed_image && config.multimodal.max_images == 0 {
            anyhow::bail!("attachment count exceeds configured limit");
        }
        if image && !typed_image {
            // Bytes without an image signature are staged as a file, as host
            // uploads are, so the file limits apply.
            file_count += 1;
            tracing::debug!(
                file_count,
                "[attachments] stage: image marker without an image signature staged as a file"
            );
            if file_count > max_files {
                anyhow::bail!("attachment count exceeds configured limit");
            }
            if resolved.bytes.len() > file_mb * 1024 * 1024 {
                anyhow::bail!("attachment exceeds configured size limit");
            }
        }
        let attachment = save(
            config,
            thread,
            &resolved.name,
            &resolved.mime,
            &resolved.bytes,
            scope,
        )
        .await?;
        out.push_str(&attachment.marker());
        rest = &tail[end + 1..];
    }

    Ok(out)
}
