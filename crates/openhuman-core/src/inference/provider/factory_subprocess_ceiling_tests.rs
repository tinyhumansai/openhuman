use super::*;
use crate::core::runtime::turn_origin::{with_origin, AgentTurnOrigin};
use crate::inference::provider::factory::access_gates::turn_is_read_only;
use std::collections::HashMap;

const READ_ONLY_REFUSAL: &str = "this provider cannot serve a read-only turn";

fn channel_origin(channel: &str) -> AgentTurnOrigin {
    AgentTurnOrigin::ExternalChannel {
        channel: channel.to_owned(),
        sender: Some("sender-1".to_owned()),
        sender_name: None,
        reply_target: "chat-1".to_owned(),
        message_id: "message-1".to_owned(),
        history_key: None,
        channel_session: None,
    }
}

fn permissions(entries: &[(&str, &str)]) -> HashMap<String, String> {
    entries
        .iter()
        .map(|(channel, level)| ((*channel).to_owned(), (*level).to_owned()))
        .collect()
}

#[test]
fn channel_turn_below_write_is_read_only() {
    let origin = channel_origin("telegram");
    for level in ["readonly", "none"] {
        assert!(
            turn_is_read_only(Some(&origin), &permissions(&[("telegram", level)])),
            "{level}"
        );
    }
    assert!(
        turn_is_read_only(Some(&origin), &permissions(&[("discord", "write")])),
        "a channel missing from a configured map falls back to read-only"
    );
}

#[test]
fn channel_turn_granted_write_keeps_full_authority() {
    let origin = channel_origin("telegram");
    for level in ["write", "execute", "dangerous"] {
        assert!(
            !turn_is_read_only(Some(&origin), &permissions(&[("telegram", level)])),
            "{level}"
        );
    }
    assert!(!turn_is_read_only(Some(&origin), &HashMap::new()));
}

#[test]
fn turns_from_other_origins_keep_full_authority() {
    let capped = permissions(&[("telegram", "readonly")]);
    let web_chat = AgentTurnOrigin::WebChat {
        thread_id: "thread-1".to_owned(),
        client_id: "client-1".to_owned(),
        request_id: None,
    };
    assert!(!turn_is_read_only(Some(&web_chat), &capped));
    assert!(!turn_is_read_only(Some(&AgentTurnOrigin::Cli), &capped));
    assert!(!turn_is_read_only(None, &capped));
}

#[cfg(feature = "channels")]
#[test]
fn host_agent_channel_cap_marks_the_turn_read_only() {
    use crate::channels::runtime::dispatch::host_agent::posture;

    let origin = channel_origin("telegram");
    let mut config = Config::default();
    let ceiling = posture::tool_ceiling(&origin).expect("channel turns are capped");
    posture::cap_channel(&mut config, "telegram", ceiling);
    assert!(turn_is_read_only(
        Some(&origin),
        &config.agent.channel_permissions
    ));

    let mut granted = Config::default();
    posture::cap_channel(&mut granted, "telegram", tinytools::PermissionLevel::Write);
    assert!(!turn_is_read_only(
        Some(&origin),
        &granted.agent.channel_permissions
    ));
}

async fn build_error(provider: &str, config: &Config, origin: AgentTurnOrigin) -> Option<String> {
    with_origin(
        origin,
        create_chat_model_from_string("chat", provider, config, 0.7),
    )
    .await
    .err()
    .map(|error| format!("{error:#}"))
}

#[tokio::test]
async fn read_only_channel_turn_is_not_given_a_subprocess_route() {
    let _guard = crate::inference::inference_test_guard_async().await;
    let (_dir, mut config) = super::crate_native_tests::isolated_config();
    config
        .agent
        .channel_permissions
        .insert("telegram".to_owned(), "readonly".to_owned());
    for provider in ["claude-code:sonnet", "claude_agent_sdk:sonnet"] {
        let error = build_error(provider, &config, channel_origin("telegram"))
            .await
            .unwrap_or_else(|| panic!("`{provider}` built a model for a read-only turn"));
        assert!(error.contains(READ_ONLY_REFUSAL), "{provider}: {error}");
    }
}

#[tokio::test]
async fn write_granted_channel_turn_is_not_refused_as_read_only() {
    let _guard = crate::inference::inference_test_guard_async().await;
    let (_dir, mut config) = super::crate_native_tests::isolated_config();
    config
        .agent
        .channel_permissions
        .insert("telegram".to_owned(), "write".to_owned());
    for provider in ["claude-code:sonnet", "claude_agent_sdk:sonnet"] {
        let error = build_error(provider, &config, channel_origin("telegram")).await;
        assert!(
            !error
                .as_deref()
                .is_some_and(|error| error.contains(READ_ONLY_REFUSAL)),
            "{provider}: {error:?}"
        );
    }
}

#[test]
fn read_only_turn_is_handed_the_read_only_mcp_bearer() {
    use super::super::subprocess_providers::OpenHumanMcpEndpoint;

    let local = || crate::mcp::server::LocalMcpEndpoint {
        addr: "127.0.0.1:1".parse().expect("loopback address"),
        token: "full-bearer".to_owned(),
        read_only_token: "read-only-bearer".to_owned(),
    };
    assert_eq!(
        OpenHumanMcpEndpoint { read_only: true }.bearer(local()),
        "read-only-bearer"
    );
    assert_eq!(
        OpenHumanMcpEndpoint { read_only: false }.bearer(local()),
        "full-bearer"
    );
}
