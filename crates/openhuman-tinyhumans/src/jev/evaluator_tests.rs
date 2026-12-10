use tinytools_jev::JevOption;

use super::*;

fn request(instructions: Option<&str>) -> JevRequest {
    JevRequest {
        intent: "ping alex".into(),
        recent_turns: vec!["earlier turn".into()],
        options: vec![
            JevOption {
                key: "SLACK_SEND_MESSAGE".into(),
                description: "send a message (from slack)".into(),
            },
            JevOption {
                key: "none".into(),
                description: "No listed tool accomplishes the request.".into(),
            },
        ],
        model: "jev-latest".into(),
        instructions: instructions.map(str::to_owned),
    }
}

#[test]
fn builds_one_choice_and_one_noul_from_the_request() {
    let wire = TinyJevEvaluator::build(&request(None));
    assert_eq!(wire.model, "jev-latest");
    assert_eq!(wire.state["request"], "ping alex");
    assert_eq!(wire.state["recent_user_turns"][0], "earlier turn");
    assert_eq!(wire.questions.len(), 2);
    match wire.questions.get("tool") {
        Some(Question::Choice(choice)) => {
            assert_eq!(choice.criteria.len(), 2);
            assert!(choice
                .instructions
                .as_str()
                .unwrap()
                .starts_with("Which tool"));
        }
        other => panic!("expected a choice, got {other:?}"),
    }
    assert!(matches!(
        wire.questions.get("needs_tool"),
        Some(Question::Noul(_))
    ));
}

#[test]
fn request_instructions_replace_the_default_wording() {
    let wire = TinyJevEvaluator::build(&request(Some("Which group of tools applies?")));
    match wire.questions.get("tool") {
        Some(Question::Choice(choice)) => {
            assert_eq!(choice.instructions, json!("Which group of tools applies?"));
        }
        other => panic!("expected a choice, got {other:?}"),
    }
}

#[test]
fn failures_map_without_leaking_the_key() {
    let failure = EvaluationFailure {
        error: JevError::Authentication,
        attempts: 2,
        latency: Duration::from_millis(5),
    };
    let text = map_failure(failure).to_string();
    assert!(text.contains("authentication failed"), "{text}");
    assert!(text.contains("2 attempt(s)"), "{text}");
    assert!(matches!(
        map_failure(EvaluationFailure {
            error: JevError::Timeout,
            attempts: 1,
            latency: Duration::ZERO,
        }),
        RankError::Timeout
    ));
}

#[tokio::test]
async fn local_only_refuses_the_evaluation_before_any_request() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    let requests = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&requests);
    let app = axum::Router::new().fallback(move || {
        counter.fetch_add(1, Ordering::SeqCst);
        async { axum::http::StatusCode::SERVICE_UNAVAILABLE }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let mut config = tinyjevclient::ClientConfig::new("key".to_owned());
    config.base_url = base_url;
    let evaluator = TinyJevEvaluator::new(Client::new(config).unwrap());
    let _mode = openhuman_core::security::live_policy::test_privacy_scope(
        openhuman_core::config::PrivacyMode::LocalOnly,
    );

    let error = evaluator
        .evaluate(&request(None))
        .await
        .expect_err("local-only must refuse the evaluation");
    assert!(
        error.to_string().contains("rivacy mode is active"),
        "{error}"
    );
    assert_eq!(requests.load(Ordering::SeqCst), 0);
    server.abort();
}
