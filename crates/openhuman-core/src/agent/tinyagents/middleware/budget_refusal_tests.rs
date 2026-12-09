use super::*;
use crate::config::{BudgetAction, BudgetPeriod, BudgetPolicy, BudgetScope, Config};
use crate::platform::cost;
use tinyagents_harness::context::RunConfig;
use tinyagents_harness::error::TinyAgentsError;
use tinyinference_llm::message::Message;

fn config_with(budgets: Vec<BudgetPolicy>) -> Arc<Config> {
    let mut config = Config {
        config_path: std::env::temp_dir()
            .join(format!("oh-budget-refusal-{}", uuid::Uuid::new_v4()))
            .join("config.toml"),
        ..Config::default()
    };
    config.cost.budgets = budgets;
    Arc::new(config)
}

fn policy(scope: BudgetScope, matches: &str) -> BudgetPolicy {
    BudgetPolicy {
        name: Some("test cap".into()),
        scope,
        matches: Some(matches.into()),
        period: BudgetPeriod::Month,
        max_usd: None,
        max_tokens: Some(1),
        warn_fraction: 0.8,
        action: BudgetAction::Refuse,
    }
}

fn middleware(
    budgets: Vec<BudgetPolicy>,
    agent: Option<&str>,
) -> (tempfile::TempDir, BudgetRefusalMiddleware) {
    let tmp = tempfile::tempdir().unwrap();
    let tracker = cost::CostTracker::new(crate::config::CostConfig::default(), tmp.path()).unwrap();
    let gate = OpenHumanBudgetGate::new(config_with(budgets)).with_tracker(Arc::new(tracker));
    let middleware =
        BudgetRefusalMiddleware::new(Arc::new(gate), agent.map(str::to_owned), "m".to_owned());
    (tmp, middleware)
}

async fn check(middleware: &BudgetRefusalMiddleware, thread: Option<&str>) -> TaResult<()> {
    let mut config = RunConfig::new("budget-refusal-test");
    if let Some(thread) = thread {
        config = config.with_thread(thread);
    }
    let mut context = RunContext::new(config, OpenHumanRunContext::new());
    let mut request = ModelRequest::new(vec![Message::user("hello there")]);
    middleware
        .before_model(&mut context, &(), &mut request)
        .await
}

fn assert_refused(result: TaResult<()>) {
    match result {
        Err(TinyAgentsError::LimitExceeded(message)) => {
            assert!(message.starts_with("BUDGET_EXCEEDED:"), "{message}");
        }
        other => panic!("expected a budget refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn a_spent_refuse_budget_stops_the_model_call() {
    let budgets = vec![policy(BudgetScope::Agent, "researcher")];
    let (_tmp, researcher) = middleware(budgets.clone(), Some("researcher"));
    assert_refused(check(&researcher, None).await);

    let (_tmp, planner) = middleware(budgets, Some("planner"));
    check(&planner, None)
        .await
        .expect("the cap covers only the researcher");
}

#[tokio::test]
async fn a_thread_budget_is_checked_against_the_runs_thread() {
    let budgets = vec![policy(BudgetScope::Thread, "thread-a")];
    let (_tmp, middleware) = middleware(budgets, None);
    assert_refused(check(&middleware, Some("thread-a")).await);
    check(&middleware, Some("thread-b"))
        .await
        .expect("the cap covers only thread-a");
}

#[tokio::test]
async fn without_budgets_every_call_passes() {
    let (_tmp, middleware) = middleware(Vec::new(), Some("researcher"));
    check(&middleware, None).await.expect("nothing to refuse");
}
