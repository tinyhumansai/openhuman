use super::*;

#[test]
fn single_user_processes_are_not_narrowed() {
    let unlisted = "openhuman.config_update_autonomy_settings";
    assert!(
        visible_in(false, Scope::Operator, unlisted, false),
        "single-user core"
    );
    assert!(
        visible_in(false, Scope::User, unlisted, false),
        "embedded agent"
    );
}

#[test]
fn the_saas_planes_never_overlap() {
    let provision = "openhuman.profiles_provision";
    let threads = "openhuman.threads_list";
    assert!(
        visible_in(true, Scope::Operator, provision, true),
        "operator reaches its plane"
    );
    assert!(
        !visible_in(true, Scope::Operator, threads, false),
        "operator never serves user methods"
    );
    assert!(
        visible_in(true, Scope::User, threads, false),
        "user reaches the allowlist"
    );
    assert!(
        !visible_in(true, Scope::User, provision, true),
        "user never reaches the operator plane"
    );
    assert!(!visible_in(
        true,
        Scope::User,
        "openhuman.config_get_config",
        false
    ));
}

#[test]
fn doctor_report_is_available_to_both_authorized_saas_scopes() {
    let doctor = "openhuman.doctor_report";
    assert!(visible_in(true, Scope::Operator, doctor, false));
    assert!(visible_in(true, Scope::User, doctor, false));
    assert!(!visible_in(true, Scope::None, doctor, false));
    assert!(!visible_in(
        true,
        Scope::User,
        "openhuman.config_get_config",
        false
    ));
}

#[test]
fn chat_is_open_but_other_channel_methods_are_not() {
    assert!(visible_in(
        true,
        Scope::User,
        "openhuman.channel_web_chat",
        false
    ));
    assert!(visible_in(
        true,
        Scope::User,
        "openhuman.threads_regenerate",
        false
    ));
    assert!(visible_in(
        true,
        Scope::User,
        "openhuman.memory_recall",
        false
    ));
    for method in [
        "openhuman.memory_engine_set",
        "openhuman.memory_policy_set",
        "openhuman.memory_sources_add",
        "openhuman.memory_import_start",
        "openhuman.channels_list",
        "openhuman.channels_connect",
        "openhuman.config_update_autonomy_settings",
    ] {
        assert!(!visible_in(true, Scope::User, method, false), "{method}");
    }
}

#[test]
fn every_listed_method_is_registered() {
    let registered: std::collections::HashSet<String> =
        crate::core::all::all_registered_controllers()
            .iter()
            .map(|c| c.rpc_method_name())
            .collect();
    for method in USER_METHODS {
        // The relay lives in the `channels` domain, compiled out without it.
        if !cfg!(feature = "channels") && *method == "openhuman.channel_relay_inbound" {
            continue;
        }
        assert!(
            registered.contains(*method),
            "{method} is not a registered method"
        );
    }
}

#[test]
fn user_thread_ids() {
    for ok in ["thread-1", "abc_DEF-9", &"x".repeat(128)] {
        validate_user_thread_id(ok).unwrap();
    }
    for bad in [
        "",
        "channel:telegram/1",
        "proactive:job",
        "subagent:x",
        "a/b",
        "a:b",
        "../x",
        &"x".repeat(129),
    ] {
        assert!(validate_user_thread_id(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_saas_task_without_scope_sees_nothing() {
    for (method, operator) in [
        ("openhuman.profiles_provision", true),
        ("openhuman.threads_list", false),
    ] {
        assert!(!visible_in(true, Scope::None, method, operator), "{method}");
        assert!(visible_in(false, Scope::None, method, operator), "{method}");
    }
}

#[test]
fn delete_purge_and_the_channel_relay_are_open_to_users() {
    for method in [
        "openhuman.threads_delete",
        "openhuman.threads_purge",
        "openhuman.channel_relay_inbound",
    ] {
        assert!(visible_in(true, Scope::User, method, false), "{method}");
        assert!(
            !visible_in(true, Scope::Operator, method, false),
            "{method} is not on the operator plane"
        );
    }
}

/// A user reads their own threads' live agent state: the goal, the plan, and
/// the whole run state (goal, plan and the agent's notes) in one call.
#[test]
fn the_live_agent_state_reads_are_open_to_users() {
    for method in [
        "openhuman.threads_goal_get",
        "openhuman.threads_todos_get",
        "openhuman.threads_state_get",
    ] {
        assert!(visible_in(true, Scope::User, method, false), "{method}");
    }
}

#[cfg(feature = "channels")]
#[test]
fn users_still_cannot_mint_channel_threads() {
    // The relay derives `channel:` ids itself; a user choosing one is refused.
    let relayed = tinychannels_runtime::channel::derive_inbound_thread_id(
        "telegram",
        Some("1"),
        Some("2"),
        None,
    );
    assert!(relayed.starts_with("channel:"), "{relayed}");
    assert!(validate_user_thread_id(&relayed).is_err());
}

/// Every alias the local-runtime source accepts for `kind`. The match has no
/// wildcard: a runtime kind added upstream stops this test compiling until
/// its aliases are listed here.
fn local_runtime_aliases(
    kind: tinyinference_local::profile::LocalProviderKind,
) -> &'static [&'static str] {
    use tinyinference_local::profile::LocalProviderKind::*;
    match kind {
        Ollama => &["ollama"],
        LmStudio => &["lmstudio", "lm-studio", "lm_studio"],
        Mlx => &["mlx", "mlx-server", "mlx_lm"],
        Omlx => &["omlx", "omlx-server"],
        LocalOpenai => &[
            "local-openai",
            "local_openai",
            "custom-openai",
            "custom_openai",
            "llamacpp",
            "llama.cpp",
            "vllm",
        ],
    }
}

/// Whether a parsed route runs on this host. No wildcard: a route kind added
/// upstream must be placed on one side before this test compiles.
fn route_runs_on_host(kind: &tinyinference_providers::route::RouteKind) -> bool {
    use tinyinference_providers::route::RouteKind;
    match kind {
        RouteKind::Local(_) | RouteKind::ClaudeCode | RouteKind::ClaudeAgentSdk => true,
        RouteKind::Managed | RouteKind::Cloud { .. } | RouteKind::Sentinel => false,
    }
}

#[test]
fn a_profile_chat_model_stays_on_the_operator_providers() {
    use tinyinference_local::profile::LocalProviderKind;
    let other_scopes = [
        (false, Scope::None),
        (false, Scope::Operator),
        (false, Scope::User),
        (true, Scope::None),
        (true, Scope::Operator),
    ];
    let mut host_run = vec![
        crate::inference::provider::factory::CLAUDE_AGENT_SDK_PROVIDER.to_string(),
        // Bare `openai` names the generic local runtime; `openai:<model>` is a
        // cloud slug and stays open below.
        "openai".to_string(),
    ];
    for kind in [
        LocalProviderKind::Ollama,
        LocalProviderKind::LmStudio,
        LocalProviderKind::Mlx,
        LocalProviderKind::Omlx,
        LocalProviderKind::LocalOpenai,
    ] {
        assert!(
            local_runtime_aliases(kind).contains(&kind.as_str()),
            "{kind:?}"
        );
        for alias in local_runtime_aliases(kind) {
            assert_eq!(
                LocalProviderKind::from_str_loose(alias),
                Some(kind),
                "{alias}"
            );
            host_run.push((*alias).to_string());
            host_run.push(format!("{alias}:some-model"));
            host_run.push(format!(" {}:some-model ", alias.to_ascii_uppercase()));
        }
    }
    let routes = [
        "openhuman:some-model",
        "cloud:some-model",
        "claude-code:sonnet",
        "claude_agent_sdk:sonnet",
        "claude-agent-sdk:sonnet",
        "openai:gpt-4o",
        "openrouter:some-model",
        "ollama:llama3",
    ];
    let mut open = vec![
        "gpt-4o".to_string(),
        "openrouter/anthropic/claude-sonnet-4".to_string(),
        "openrouter/meta-llama/llama-3:free".to_string(),
        "hint:coding".to_string(),
    ];
    for route in routes {
        let kind = tinyinference_providers::route::ProviderRoute::parse(route)
            .unwrap()
            .kind();
        if route_runs_on_host(&kind) {
            host_run.push(route.to_string());
        } else {
            open.push(route.to_string());
        }
    }

    for model in &host_run {
        assert!(
            !model_choice_allowed_in(true, Scope::User, model),
            "a user's chat must not pick {model:?}"
        );
        for (saas, scope) in other_scopes {
            assert!(
                model_choice_allowed_in(saas, scope, model),
                "{model:?} stays open for saas={saas} scope={scope:?}"
            );
        }
    }
    for model in &open {
        assert!(
            model_choice_allowed_in(true, Scope::User, model),
            "a user's chat keeps {model:?}"
        );
    }
}
