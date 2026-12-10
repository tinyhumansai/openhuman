use super::*;

#[tokio::test]
async fn a_flow_that_belongs_to_an_agent_cannot_run_as_another_agent() {
    let root =
        crate::core::runtime::CoreContext::for_test(crate::core::runtime::DomainSet::full(), None);
    let runner = OpenHumanAgentRunner {
        config: std::sync::Arc::new(crate::config::Config::default()),
        ctx: crate::core::runtime::DispatchCtx::new(
            crate::core::runtime::agent_scope::test_agent_context(&root, "alpha"),
        ),
        approval: Default::default(),
        progress: None,
    };
    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        runner.run_agent("beta", serde_json::json!({"prompt": "hello"}), None),
    )
    .await;
    let error = outcome
        .expect("the refusal is immediate")
        .expect_err("a flow of agent alpha must not run as another agent");
    assert!(
        error.to_string().contains("names another agent") && error.to_string().contains("alpha"),
        "{error}"
    );
}
