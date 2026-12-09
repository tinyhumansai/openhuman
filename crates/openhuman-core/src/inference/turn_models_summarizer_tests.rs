//! The context-compaction summarizer's model: `[context] summarizer_model`
//! names a model on the turn's own provider route, and an unset (or blank)
//! value keeps the turn's model.

use std::sync::Arc;

use tinyinference_llm::message::Message;
use tinyinference_llm::model::ModelRequest;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::agent::tinyagents::TurnModelSource;
use crate::config::schema::cloud_providers::{AuthStyle, CloudProviderCreds};

const TURN_MODEL: &str = "fixture/turn-model";
const SUMMARIZER_MODEL: &str = "scaledown/summarize";

/// The models one turn's summarizer and primary put on the wire, and the
/// summarizer model id the turn reports for compaction provenance.
struct WireModels {
    summarizer: String,
    primary: String,
    summarizer_model_id: String,
}

/// Build a BYOK OpenRouter turn against a stand-in endpoint, call its
/// summarizer then its primary once each, and read back the `model` field of
/// each request.
async fn wire_models(summarizer_model: Option<&str>) -> WireModels {
    let _guard = crate::inference::inference_test_guard_async().await;
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "chatcmpl-fixture",
            "object": "chat.completion",
            "created": 0,
            "model": "fixture",
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": "ok"},
                "finish_reason": "stop"
            }],
            "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}
        })))
        .mount(&server)
        .await;

    let tmp = tempfile::tempdir().expect("isolated workspace");
    let mut config = crate::config::Config {
        config_path: tmp.path().join("config.toml"),
        workspace_dir: tmp.path().join("workspace"),
        ..Default::default()
    };
    config.cloud_providers.push(CloudProviderCreds {
        id: "p_openrouter".into(),
        slug: "openrouter".into(),
        label: "OpenRouter".into(),
        endpoint: format!("{}/api/v1", server.uri()),
        auth_style: AuthStyle::Bearer,
        default_model: Some(TURN_MODEL.into()),
    });
    config.chat_provider = Some(format!("openrouter:{TURN_MODEL}"));
    config.context.summarizer_model = summarizer_model.map(str::to_owned);
    crate::security::credentials::AuthService::from_config(&config)
        .store_provider_token(
            "provider:openrouter",
            "default",
            "sk-fixture-openrouter",
            Default::default(),
            true,
        )
        .await
        .expect("store isolated provider credential");

    let dispatch = crate::core::runtime::DispatchCtx::new(
        crate::core::runtime::CoreContext::for_test_with_host_kind(
            crate::core::types::HostKind::Library,
            crate::core::runtime::DomainSet::full(),
            None,
        ),
    );
    let models = TurnModelSource::new_crate_native(&dispatch, "chat", Arc::new(config))
        .build(TURN_MODEL, 0.0, None, None)
        .await
        .expect("a BYOK cloud turn builds");
    let request = || ModelRequest::new(vec![Message::user("condense this")]);
    models
        .summarizer
        .invoke(&(), request())
        .await
        .expect("the summarizer reaches the stand-in endpoint");
    models
        .primary
        .invoke(&(), request())
        .await
        .expect("the primary reaches the stand-in endpoint");

    let requests = server
        .received_requests()
        .await
        .expect("the stand-in endpoint records requests");
    let sent: Vec<String> = requests
        .iter()
        .map(|request| {
            let body: serde_json::Value =
                serde_json::from_slice(&request.body).expect("a JSON request body");
            body["model"].as_str().unwrap_or_default().to_owned()
        })
        .collect();
    assert_eq!(
        sent.len(),
        2,
        "one summarizer and one primary call: {sent:?}"
    );
    WireModels {
        summarizer: sent[0].clone(),
        primary: sent[1].clone(),
        summarizer_model_id: models.summarizer_model_id().to_owned(),
    }
}

#[tokio::test]
async fn a_configured_summarizer_model_is_called_on_the_turns_route() {
    let models = wire_models(Some(SUMMARIZER_MODEL)).await;

    assert_eq!(models.summarizer, SUMMARIZER_MODEL);
    assert_eq!(models.summarizer_model_id, SUMMARIZER_MODEL);
    assert_eq!(models.primary, TURN_MODEL, "the turn keeps its own model");
}

#[tokio::test]
async fn without_a_configured_summarizer_model_the_summarizer_uses_the_turn_model() {
    let models = wire_models(None).await;

    assert_eq!(models.summarizer, TURN_MODEL);
    assert_eq!(models.summarizer_model_id, TURN_MODEL);
    assert_eq!(models.primary, TURN_MODEL);
}

#[tokio::test]
async fn a_blank_summarizer_model_counts_as_unset() {
    let models = wire_models(Some("  ")).await;

    assert_eq!(models.summarizer, TURN_MODEL);
    assert_eq!(models.summarizer_model_id, TURN_MODEL);
}

#[tokio::test]
async fn a_configured_summarizer_model_is_pinned_on_the_managed_route() {
    use crate::core::runtime::{CoreContext, DispatchCtx, DomainSet};

    let _guard = crate::inference::inference_test_guard_async().await;
    let extensions = crate::core::slots::Extensions::new();
    crate::inference::registry::register_chat_model_in(
        &extensions,
        crate::inference::provider::factory::PROVIDER_OPENHUMAN,
        // The managed provider serves whichever model the host asks it for.
        tinyinference_llm::providers::overrides::ChatModelEntry::<
            crate::inference::registry::ProviderContext,
        > {
            build: Arc::new(|request| {
                let model = request.model_override.unwrap_or_default().to_owned();
                Ok((Arc::new(super::NamedModel("managed")), model))
            }),
            probe: None,
            models: None,
        },
    );
    let context = CoreContext::for_test_with_host_kind_and_extensions(
        crate::core::types::HostKind::Library,
        DomainSet::full(),
        None,
        extensions,
    );
    let tmp = tempfile::tempdir().expect("isolated workspace");
    let mut config = super::managed_fixture_config(&tmp).await;
    config.context.summarizer_model = Some(SUMMARIZER_MODEL.into());

    let models =
        TurnModelSource::new_crate_native(&DispatchCtx::new(context), "chat", Arc::new(config))
            .build(TURN_MODEL, 0.0, None, None)
            .await
            .expect("a managed turn builds");
    let set = models
        .native_model_set
        .as_ref()
        .expect("a config-built turn keeps its native set");

    assert_eq!(set.summarizer_route().model, SUMMARIZER_MODEL);
    assert_eq!(set.primary_route().model, TURN_MODEL);
    assert_eq!(models.summarizer_model_id(), SUMMARIZER_MODEL);
}

fn token_budget(limit: u64, output_tokens: u32) -> tinyagents_harness::cost::ModelBudget {
    use crate::agent::tinyagents::budget::{Budget, CallBudget, SpendLimits};
    tinyagents_harness::cost::ModelBudget::new(
        Budget::new(SpendLimits {
            tokens: Some(limit),
            cost_micros: None,
        }),
        CallBudget {
            input_tokens: 10_000,
            output_tokens,
            cost_micros: 0,
        },
    )
}

struct RefusingAdmission;

#[async_trait::async_trait]
impl crate::agent::tinyagents::budget::PhysicalDispatchAdmission for RefusingAdmission {
    async fn acquire(
        &self,
    ) -> Result<
        Arc<dyn crate::agent::tinyagents::budget::PhysicalDispatchPermit>,
        crate::agent::tinyagents::budget::DispatchRefusal,
    > {
        Err(crate::agent::tinyagents::budget::DispatchRefusal::new(
            crate::agent::tinyagents::budget::DispatchRefusalReason::CallLimit,
        ))
    }
}

async fn standalone_summary(
    controls: Option<crate::inference::host_controls::HostControls>,
) -> (
    tinyinference_llm::Result<tinyinference_llm::model::ModelResponse>,
    Vec<ModelRequest>,
) {
    let provider = Arc::new(tinyagents_harness::testkit::ScriptedModel::replies(vec![
        "summary",
    ]));
    let model = TurnModelSource::from_model(provider.clone())
        .build_summarizer_controlled(TURN_MODEL, 0.0, None, controls)
        .await
        .expect("standalone summarizer builds");
    let result = model
        .invoke(
            &(),
            ModelRequest::new(vec![Message::user("summarize the run")]).with_max_tokens(4_096),
        )
        .await;
    (result, provider.requests())
}

#[tokio::test]
async fn a_standalone_summarizer_is_charged_to_the_turn_budget() {
    let budget = token_budget(0, 64);
    let controls = crate::inference::host_controls::HostControls::new(Some(&budget), None);
    let (result, requests) = standalone_summary(controls).await;
    let error = result.expect_err("a spent budget serves no summary call");
    assert!(error.to_string().contains("budget exceeded"), "{error}");
    assert!(requests.is_empty(), "the provider was called");
}

#[tokio::test]
async fn a_standalone_summarizer_is_bounded_by_the_turn_call_budget() {
    let budget = token_budget(1_000_000, 64);
    let controls = crate::inference::host_controls::HostControls::new(Some(&budget), None);
    let (result, requests) = standalone_summary(controls).await;
    result.expect("a funded budget serves the summary call");
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].max_tokens, Some(64));
    assert!(budget.ledger.snapshot().spent.tokens > 0);
}

#[tokio::test]
async fn a_standalone_summarizer_passes_dispatch_admission() {
    let controls =
        crate::inference::host_controls::HostControls::new(None, Some(Arc::new(RefusingAdmission)));
    let (result, requests) = standalone_summary(controls).await;
    result.expect_err("a refused dispatch serves no summary call");
    assert!(requests.is_empty(), "the provider was called");
}

#[tokio::test]
async fn a_standalone_summarizer_without_controls_is_unchanged() {
    let (result, requests) = standalone_summary(None).await;
    assert_eq!(
        result.expect("uncontrolled call is served").text(),
        "summary"
    );
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].max_tokens, Some(4_096));
}
