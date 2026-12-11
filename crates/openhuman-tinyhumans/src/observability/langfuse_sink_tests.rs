use super::*;
use openhuman_embed::__host::credentials::{
    api_key::store_api_key, session_state::SESSION_EXPIRES_AT_META, state_dir_from_config,
    AuthService, APP_SESSION_PROVIDER, DEFAULT_AUTH_PROFILE_NAME,
};
use std::collections::{BTreeMap, HashMap};
use tinyagents_harness::observability::trace_export::{SpanKind, SpanStatus};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[test]
fn partial_success_error_message_is_rejected_even_when_rejected_count_is_zero() {
    let response = serde_json::json!({
        "partialSuccess": { "rejectedSpans": "0", "errorMessage": "receiver warning" }
    });
    assert!(reject_partial_success(&response).is_err());
}

#[test]
fn partial_success_positive_rejected_count_is_rejected() {
    let response = serde_json::json!({
        "partialSuccess": { "rejectedSpans": "2", "errorMessage": "some spans rejected" }
    });
    assert!(reject_partial_success(&response).is_err());
}

#[test]
fn partial_success_positive_rejected_count_without_message_is_rejected() {
    let string_count = serde_json::json!({
        "partialSuccess": { "rejectedSpans": "2" }
    });
    assert!(reject_partial_success(&string_count).is_err());

    let trimmed_string_count = serde_json::json!({
        "partialSuccess": { "rejectedSpans": " 2 " }
    });
    assert!(reject_partial_success(&trimmed_string_count).is_err());

    let numeric_count = serde_json::json!({
        "partialSuccess": { "rejectedSpans": 2 }
    });
    assert!(reject_partial_success(&numeric_count).is_err());

    let float_count = serde_json::json!({
        "partialSuccess": { "rejectedSpans": 2.0 }
    });
    assert!(reject_partial_success(&float_count).is_err());

    let exponent_count = serde_json::json!({
        "partialSuccess": { "rejectedSpans": "2e0" }
    });
    assert!(reject_partial_success(&exponent_count).is_err());
}

#[test]
fn empty_partial_success_response_is_accepted() {
    assert!(reject_partial_success(&serde_json::json!({ "partialSuccess": {} })).is_ok());
    assert!(reject_partial_success(
        &serde_json::json!({ "partialSuccess": { "rejectedSpans": "0" } })
    )
    .is_ok());
    assert!(reject_partial_success(
        &serde_json::json!({ "partialSuccess": { "rejectedSpans": 0 } })
    )
    .is_ok());
    assert!(reject_partial_success(
        &serde_json::json!({ "partialSuccess": { "rejectedSpans": "NaN" } })
    )
    .is_ok());
    assert!(reject_partial_success(&serde_json::json!({})).is_ok());
}

fn turn_span() -> TraceSpan {
    turn_span_with_id("root")
}

fn turn_span_with_id(span_id: &str) -> TraceSpan {
    TraceSpan {
        trace_id: "thread-one:turn-one".into(),
        span_id: span_id.into(),
        parent_span_id: None,
        name: "agent.turn".into(),
        kind: SpanKind::Turn,
        start_unix_ms: 1_000,
        end_unix_ms: Some(2_000),
        status: SpanStatus::Ok,
        attributes: BTreeMap::new(),
        input: None,
        output: None,
    }
}

fn local_test_config(tmp: &tempfile::TempDir, base_url: &str) -> Config {
    let mut config = Config {
        workspace_dir: tmp.path().join("workspace"),
        action_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("config.toml"),
        ..Config::default()
    };
    config.secrets.encrypt = false;
    config.resolved_endpoints.control_plane_url = Some(base_url.to_string());
    config.resolved_endpoints.tracing_otlp_url = Some(base_url.to_string());
    config
}

async fn seed_app_session(config: &Config, token: &str, expires_at: &str) {
    let mut metadata = HashMap::new();
    metadata.insert(SESSION_EXPIRES_AT_META.to_string(), expires_at.to_string());
    // Write to the document store (`AuthService::new(..., false)`) so this
    // record carries `SecretLocation::EncryptedDocument` and reads/writes stay
    // isolated from OS keychain consent prompts even under `security-module`.
    AuthService::new(&state_dir_from_config(config), false)
        .store_provider_token(
            APP_SESSION_PROVIDER,
            DEFAULT_AUTH_PROFILE_NAME,
            token,
            metadata,
            true,
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn external_backend_is_skipped_before_session_lookup() {
    let mut config = Config::default();
    config.resolved_endpoints.tracing_otlp_url =
        Some("https://external.example.invalid/v1/traces".into());
    config.resolved_endpoints.deployment_environment = None;
    assert_eq!(
        environment_for_base(&config, "https://external.example.invalid/v1/traces"),
        "external"
    );
    assert!(push_spans(&config, &[turn_span()]).await.is_ok());
    assert!(push_spans(&config, &[]).await.is_ok());
}

#[tokio::test]
async fn an_external_backend_is_not_ready() {
    let mut config = Config::default();
    config.resolved_endpoints.tracing_otlp_url = Some("https://external.invalid/v1/traces".into());
    config.resolved_endpoints.deployment_environment = None;
    assert_eq!(
        environment_for_base(&config, "https://external.invalid/v1/traces"),
        "external"
    );
    assert!(!LangfuseSink.ready(&config).await);
    assert!(LangfuseSink.push(&config, &[turn_span()]).await.is_ok());
}

#[tokio::test]
async fn api_key_credential_marks_sink_ready_and_pushes_spans() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/telemetry/langfuse/otel/v1/traces"))
        .and(header("authorization", "Bearer th_test_langfuse_key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
        .mount(&server)
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let config = local_test_config(&tmp, &server.uri());
    store_api_key(&config, "th_test_langfuse_key")
        .await
        .unwrap();

    assert!(journal_push_ready(&config).await);
    assert!(LangfuseSink.ready(&config).await);
    LangfuseSink.push(&config, &[turn_span()]).await.unwrap();

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
}

#[tokio::test]
async fn live_session_credential_marks_sink_ready_and_pushes_spans() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/telemetry/langfuse/otel/v1/traces"))
        .and(header("authorization", "Bearer live.session.jwt"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
        .mount(&server)
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let config = local_test_config(&tmp, &server.uri());
    let future = (chrono::Utc::now() + chrono::Duration::hours(1)).to_rfc3339();
    seed_app_session(&config, "live.session.jwt", &future).await;

    assert!(journal_push_ready(&config).await);
    assert!(LangfuseSink.ready(&config).await);
    push_spans(&config, &[turn_span()]).await.unwrap();

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
}

#[tokio::test]
async fn expired_session_without_api_key_is_not_ready_and_skips_push() {
    let server = MockServer::start().await;
    let tmp = tempfile::tempdir().unwrap();
    let config = local_test_config(&tmp, &server.uri());
    let past = (chrono::Utc::now() - chrono::Duration::hours(1)).to_rfc3339();
    seed_app_session(&config, "expired.session.jwt", &past).await;

    assert!(!journal_push_ready(&config).await);
    assert!(!LangfuseSink.ready(&config).await);
    assert!(push_spans(&config, &[turn_span()]).await.is_ok());

    let requests = server.received_requests().await.unwrap();
    assert!(requests.is_empty());
}

#[tokio::test]
async fn api_key_push_rejects_partial_success_without_error_message() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/telemetry/langfuse/otel/v1/traces"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "partialSuccess": { "rejectedSpans": 1.0 } })),
        )
        .mount(&server)
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let config = local_test_config(&tmp, &server.uri());
    store_api_key(&config, "th_test_langfuse_key")
        .await
        .unwrap();

    let err = push_spans(&config, &[turn_span()]).await.unwrap_err();
    assert!(err.contains("partial success"), "{err}");

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
}

#[tokio::test]
async fn api_key_push_continues_remaining_batches_after_partial_success() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/telemetry/langfuse/otel/v1/traces"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "partialSuccess": { "rejectedSpans": 1.0 } })),
        )
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/telemetry/langfuse/otel/v1/traces"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
        .mount(&server)
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let config = local_test_config(&tmp, &server.uri());
    store_api_key(&config, "th_test_langfuse_key")
        .await
        .unwrap();

    let spans: Vec<TraceSpan> = (0..21)
        .map(|i| turn_span_with_id(&format!("span-{i}")))
        .collect();
    let err = push_spans(&config, &spans).await.unwrap_err();
    assert!(err.contains("partial success"), "{err}");

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
}

#[tokio::test]
async fn api_key_push_preserves_partial_success_error_when_later_batch_fails() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/telemetry/langfuse/otel/v1/traces"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({ "partialSuccess": { "rejectedSpans": 1.0 } })),
        )
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/telemetry/langfuse/otel/v1/traces"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;

    let tmp = tempfile::tempdir().unwrap();
    let config = local_test_config(&tmp, &server.uri());
    store_api_key(&config, "th_test_langfuse_key")
        .await
        .unwrap();

    let spans: Vec<TraceSpan> = (0..21)
        .map(|i| turn_span_with_id(&format!("span-{i}")))
        .collect();
    let err = push_spans(&config, &spans).await.unwrap_err();
    assert_eq!(err, "Langfuse OTLP proxy reported partial success");

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
}
