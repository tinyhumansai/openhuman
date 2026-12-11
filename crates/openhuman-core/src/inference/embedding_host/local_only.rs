//! Local-only privacy mode for the embedding providers this host builds.
//!
//! Embedding input is user text. Under `[privacy] mode = "local_only"` it may
//! only go to an embedder on this machine: Ollama or a custom endpoint on
//! loopback. The live mode is read on every batch, so a model built before the
//! mode changed still stops.

use async_trait::async_trait;
use tinyinference_embeddings::{
    EmbeddingModel, EmbeddingRequest, EmbeddingResponse, EmbeddingUsage, Error, Result,
};

use crate::config::PrivacyMode;
use crate::inference::provider::factory::access_gates::{
    is_loopback_endpoint, is_ollama_cloud_model,
};

/// The provider that receives the input when `provider` is not on this
/// machine, or `None` when it is.
pub(super) fn remote_provider(
    provider: &str,
    model: &str,
    ollama_base_url: &str,
) -> Option<String> {
    let provider = provider.trim();
    if let Some(endpoint) = provider.strip_prefix("custom:") {
        return (!is_loopback_endpoint(endpoint)).then(|| "custom".to_owned());
    }
    match provider {
        "none" => None,
        "ollama" => (!is_loopback_endpoint(ollama_base_url)
            || is_ollama_cloud_model(&format!("ollama:{model}")))
        .then(|| "ollama".to_owned()),
        "" | "cloud" | "managed" => Some("managed".to_owned()),
        other => Some(other.to_owned()),
    }
}

/// Refuses sending embedding input to `remote` when the live privacy mode, or
/// the `selected` config's mode, is local-only.
pub(super) fn enforce(remote: Option<&str>, selected: Option<PrivacyMode>) -> anyhow::Result<()> {
    let Some(remote) = remote else {
        return Ok(());
    };
    let local_only = selected == Some(PrivacyMode::LocalOnly)
        || crate::security::live_policy::current_privacy_mode() == PrivacyMode::LocalOnly;
    if !local_only {
        return Ok(());
    }
    log::warn!("[privacy][embeddings] LocalOnly BLOCK: provider={remote} is not on this machine");
    anyhow::bail!(
        "Local-only privacy mode is active: the `{remote}` embeddings provider would send text \
         to another machine, so embeddings are unavailable. Use Ollama on this computer for \
         embeddings or change privacy mode in Settings."
    )
}

/// `inner`, refusing every batch while local-only mode is active when
/// `provider` sends its input off this machine.
pub(super) fn guard(
    inner: Box<dyn EmbeddingModel>,
    provider: &str,
    model: &str,
    ollama_base_url: &str,
    selected: Option<PrivacyMode>,
) -> Box<dyn EmbeddingModel> {
    match remote_provider(provider, model, ollama_base_url) {
        None => inner,
        Some(remote) => Box::new(LocalOnlyEmbeddingGuard {
            inner,
            remote,
            selected,
        }),
    }
}

struct LocalOnlyEmbeddingGuard {
    inner: Box<dyn EmbeddingModel>,
    remote: String,
    selected: Option<PrivacyMode>,
}

impl LocalOnlyEmbeddingGuard {
    fn check(&self) -> Result<()> {
        enforce(Some(&self.remote), self.selected)
            .map_err(|error| Error::Validation(error.to_string()))
    }
}

#[async_trait]
impl EmbeddingModel for LocalOnlyEmbeddingGuard {
    fn is_enabled(&self) -> bool {
        self.inner.is_enabled()
    }

    fn name(&self) -> &str {
        self.inner.name()
    }

    fn model_id(&self) -> &str {
        self.inner.model_id()
    }

    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        self.check()?;
        self.inner.embed(texts).await
    }

    async fn embed_with_usage(
        &self,
        texts: &[String],
    ) -> Result<(Vec<Vec<f32>>, Option<EmbeddingUsage>)> {
        self.check()?;
        self.inner.embed_with_usage(texts).await
    }

    async fn embed_request(&self, request: EmbeddingRequest) -> Result<EmbeddingResponse> {
        self.check()?;
        self.inner.embed_request(request).await
    }

    async fn embed_one(&self, text: &str) -> Result<Vec<f32>> {
        self.check()?;
        self.inner.embed_one(text).await
    }

    async fn embed_query(&self, query: &str) -> Result<Vec<f32>> {
        self.check()?;
        self.inner.embed_query(query).await
    }

    fn dimensions(&self) -> usize {
        self.inner.dimensions()
    }

    fn signature(&self) -> String {
        self.inner.signature()
    }
}
