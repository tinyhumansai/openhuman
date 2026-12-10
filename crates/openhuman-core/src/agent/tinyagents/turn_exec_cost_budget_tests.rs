//! `[[cost.budgets]]` refuse policies reach every kind of turn: a hosted root
//! through its host bundle, and sub-agent, channel and triage turns through
//! the before-model check installed for a turn without one.

use super::*;
use crate::agent::tinyagents::TurnModelSource;
use crate::config::{BudgetAction, BudgetPeriod, BudgetPolicy, BudgetScope};
use std::sync::Arc;
use tinyagents_harness::testkit::ScriptedModel;

fn base_with(budgets: Vec<BudgetPolicy>) -> Arc<crate::agent::tinyagents::host::OpenHumanHostBase> {
    static LEDGER: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    let ledger = LEDGER.get_or_init(|| tempfile::tempdir().expect("ledger dir"));
    crate::platform::cost::init_global(crate::config::CostConfig::default(), ledger.path());

    let mut config = crate::config::Config {
        config_path: std::env::temp_dir()
            .join(format!("oh-turn-budget-{}", uuid::Uuid::new_v4()))
            .join("config.toml"),
        ..crate::config::Config::default()
    };
    config.cost.budgets = budgets;
    Arc::new(crate::agent::tinyagents::host::OpenHumanHostBase {
        config: Arc::new(config),
        definitions: Arc::new(
            crate::agent_registry::host_definition::AgentDefinitionRegistry::builtins_only(),
        ),
        security_policy: Arc::new(crate::security::policy::SecurityPolicy::default()),
        session_definition: None,
    })
}

fn spent(scope: BudgetScope, matches: Option<&str>) -> BudgetPolicy {
    BudgetPolicy {
        name: Some("test cap".into()),
        scope,
        matches: matches.map(str::to_owned),
        period: BudgetPeriod::Month,
        max_usd: None,
        max_tokens: Some(1),
        warn_fraction: 0.8,
        action: BudgetAction::Refuse,
    }
}

struct Turn {
    provider: Arc<ScriptedModel>,
    spec: TurnSpec<'static>,
}

async fn turn(
    base: &Arc<crate::agent::tinyagents::host::OpenHumanHostBase>,
    subagent: Option<&str>,
) -> Turn {
    let provider = Arc::new(ScriptedModel::replies(vec!["done"]));
    let turn_models = TurnModelSource::from_model(provider.clone())
        .build("budget-test-model", 0.0, None, None)
        .await
        .expect("scripted turn models build");
    let mut run_context = OpenHumanRunContext::new();
    run_context.hosted_base = Some(base.clone());
    let spec = TurnSpec {
        run_context,
        turn_models,
        provider_id: "test".to_string(),
        model: "budget-test-model",
        history: vec![
            TranscriptMessage::system("system"),
            TranscriptMessage::user("hello"),
        ],
        tool_sets: vec![Arc::new(Vec::new())],
        allowed: Some(Default::default()),
        max_iterations: 2,
        context_window: None,
        run_queue: None,
        message_run_queue: None,
        early_exit_tools: &[],
        pause_at_cap: false,
        max_output_tokens: None,
        context_mw: TurnContextMiddleware::default(),
        tool_policy: None,
        defer_turn_completed_to_caller: true,
        subagent_scope: subagent.map(|agent| SubagentScope {
            agent_id: agent.to_string(),
            task_id: "task".to_string(),
            extended_policy: false,
        }),
        deterministic_cacheable: false,
    };
    Turn { provider, spec }
}

fn assert_refused(result: Result<TinyagentsTurnOutcome>, provider: &ScriptedModel, marker: &str) {
    let error = match result {
        Ok(outcome) => panic!("the turn answered: {:?}", outcome.text),
        Err(error) => format!("{error:#}"),
    };
    assert!(error.contains(marker), "{error}");
    assert!(provider.requests().is_empty(), "the provider was called");
}

#[tokio::test]
async fn a_turn_without_a_host_bundle_is_refused_by_a_spent_budget() {
    let base = base_with(vec![spent(BudgetScope::Global, None)]);
    let Turn { provider, spec } = turn(&base, None).await;
    assert_refused(spec.run().await, &provider, "BUDGET_EXCEEDED");
}

#[tokio::test]
async fn a_sub_agent_turn_is_refused_by_its_agents_spent_budget() {
    let base = base_with(vec![spent(BudgetScope::Agent, Some("researcher"))]);
    let Turn { provider, spec } = turn(&base, Some("researcher")).await;
    assert_refused(spec.run().await, &provider, "BUDGET_EXCEEDED");

    let Turn { provider, spec } = turn(&base, Some("planner")).await;
    let outcome = spec
        .run()
        .await
        .expect("the cap covers only the researcher");
    assert_eq!(outcome.text, "done");
    assert_eq!(provider.requests().len(), 1);
}

#[tokio::test]
async fn a_hosted_root_turn_is_refused_by_a_spent_budget() {
    let base = base_with(vec![spent(BudgetScope::Global, None)]);
    let Turn { provider, spec } = turn(&base, None).await;
    assert_refused(
        spec.run_hosted(base, "main".to_string()).await,
        &provider,
        "limit exceeded",
    );
}

#[tokio::test]
async fn a_turn_without_budgets_is_served() {
    let base = base_with(Vec::new());
    let Turn { provider, spec } = turn(&base, None).await;
    let outcome = spec.run().await.expect("nothing to refuse");
    assert_eq!(outcome.text, "done");
    assert_eq!(provider.requests().len(), 1);
}

#[tokio::test]
async fn a_root_turn_is_refused_by_its_definitions_spent_budget() {
    let base = base_with(vec![spent(BudgetScope::Agent, Some("researcher"))]);
    let Turn { provider, mut spec } = turn(&base, None).await;
    spec.run_context.memory_identity = Some(
        tinymemory_tools::layout::identity::Identity::team_member("acme", "researcher"),
    );
    assert_refused(spec.run().await, &provider, "BUDGET_EXCEEDED");
}

#[tokio::test]
async fn a_turn_without_a_thread_is_not_counted_against_a_thread_budget() {
    let base = base_with(vec![spent(BudgetScope::Thread, None)]);
    let Turn { provider, spec } = turn(&base, None).await;
    let outcome = spec
        .run()
        .await
        .expect("a call with no thread is outside every thread budget");
    assert_eq!(outcome.text, "done");
    assert_eq!(provider.requests().len(), 1);
}
