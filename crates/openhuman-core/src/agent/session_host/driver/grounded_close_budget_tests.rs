//! The close and the required-output repair run after the harness loop, on a
//! model built for that one call. They spend from the turn's budget like the
//! loop's own calls.

use super::*;
use tinyagents_harness::testkit::ScriptedModel;

fn spent_controls() -> HostControls {
    use crate::agent::tinyagents::budget::{Budget, CallBudget, SpendLimits};
    let budget = tinyagents_harness::cost::ModelBudget::new(
        Budget::new(SpendLimits {
            tokens: Some(0),
            cost_micros: None,
        }),
        CallBudget {
            input_tokens: 10_000,
            output_tokens: 64,
            cost_micros: 0,
        },
    );
    HostControls::new(Some(&budget), None).expect("a budget yields controls")
}

#[tokio::test]
async fn a_close_under_a_spent_budget_makes_no_model_call() {
    let scripted = Arc::new(ScriptedModel::replies(vec![CLEAN_REPLY, "ACCEPT"]));
    let source = TurnModelSource::from_model(scripted.clone());
    let controls = spent_controls();

    let closed = close_if_needed(
        &source,
        "test-model",
        0.0,
        None,
        Some(&controls),
        &tinytools_agent::dialect::NativeDialect,
        &[],
        "Summarize the workspace.",
        &blank_outcome(false),
        None,
        None,
        &SessionRunOptions::default(),
    )
    .await
    .expect("a blank terminal reply is still closed");

    assert!(scripted.requests().is_empty(), "the provider was called");
    assert!(!closed.output.trim().is_empty());
    assert_ne!(closed.output, CLEAN_REPLY);
}

#[tokio::test]
async fn a_repair_under_a_spent_budget_makes_no_model_call() {
    let scripted = Arc::new(ScriptedModel::replies(vec![
        r#"{"result":"ok","status":"ok"}"#,
    ]));
    let source = TurnModelSource::from_model(scripted.clone());
    let controls = spent_controls();
    let contract = tinyagents_harness::config::RequiredOutput {
        block_key: "result".into(),
        required_keys: vec!["status".into()],
    };
    let mut usage = RepairUsage::for_model("test-model");

    let repaired = repair_required_output(
        &source,
        "test-model",
        0.0,
        None,
        Some(&controls),
        &tinytools_agent::dialect::NativeDialect,
        &contract,
        &[],
        "Original reply.",
        false,
        None,
        1,
        &mut usage,
        None,
        &SessionRunOptions::default(),
    )
    .await
    .expect("the reply lacks the required block");

    assert!(scripted.requests().is_empty(), "the provider was called");
    assert_eq!(
        repaired,
        format!("{}\n\nOriginal reply.", r#"{"result":"","status":""}"#)
    );
}
