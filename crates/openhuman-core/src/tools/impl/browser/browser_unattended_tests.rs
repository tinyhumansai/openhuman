use super::super::pending::Pending;
use super::super::session_pool::{browser_session_fingerprint, thread_sessions, ThreadSession};
use super::super::task_actions::{approve_task_action, approve_task_run};
use super::super::{approve_browser_action, BrowserTool};
use super::*;
use crate::core::runtime::{CoreContext, DomainSet};
use crate::modules::browser::BrowserClient;
use crate::security::SecurityPolicy;
use serde_json::json;
use std::sync::Arc;
use std::time::Instant;
use tinycomputer_bus::agent::TaskId;
use tinycomputer_bus::browser::{Action, SessionId, Target};
use tinytools::Tool;

/// Tests that reach the allow-path log take this, so a log-capturing test's
/// scoped subscriber never races a sibling registering the same callsite.
static ALLOW_PATH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const ALLOWED_LINE: &str = "[browser] unattended action allowed";

fn listing(actions: &[&str]) -> BrowserConfig {
    BrowserConfig {
        unattended_actions: actions.iter().map(|action| (*action).to_owned()).collect(),
        ..BrowserConfig::default()
    }
}

fn automation(source: TrustedAutomationSource) -> AgentTurnOrigin {
    AgentTurnOrigin::TrustedAutomation {
        job_id: "job-1".into(),
        source,
    }
}

fn cron() -> AgentTurnOrigin {
    automation(TrustedAutomationSource::Cron)
}

fn approval_workflow() -> AgentTurnOrigin {
    automation(TrustedAutomationSource::Workflow {
        require_approval: true,
    })
}

fn web_chat() -> AgentTurnOrigin {
    AgentTurnOrigin::WebChat {
        thread_id: "thread-1".into(),
        client_id: "client-1".into(),
        request_id: None,
    }
}

fn external_channel() -> AgentTurnOrigin {
    AgentTurnOrigin::ExternalChannel {
        channel: "telegram".into(),
        sender: Some("someone".into()),
        sender_name: None,
        reply_target: "chat-1".into(),
        message_id: "m-1".into(),
        history_key: None,
        channel_session: None,
    }
}

#[test]
fn trusted_unattended_sources_may_take_a_listed_action() {
    let browser = listing(&["click"]);
    for origin in [
        cron(),
        automation(TrustedAutomationSource::CronActions),
        automation(TrustedAutomationSource::Background),
        automation(TrustedAutomationSource::Workflow {
            require_approval: false,
        }),
    ] {
        assert!(allowed_for(Some(&origin), &browser, "click"), "{origin:?}");
    }
}

#[test]
fn cron_may_not_take_an_action_that_is_not_listed() {
    assert!(!allowed_for(Some(&cron()), &listing(&["click"]), "fill"));
}

#[test]
fn an_empty_list_allows_nothing_for_any_origin() {
    let browser = BrowserConfig::default();
    for origin in [cron(), web_chat(), external_channel()] {
        assert!(!allowed_for(Some(&origin), &browser, "click"), "{origin:?}");
    }
}

#[test]
fn interactive_remote_and_unlabelled_turns_never_skip_the_gate() {
    let browser = listing(&["click", "task_step"]);
    for origin in [
        web_chat(),
        external_channel(),
        approval_workflow(),
        AgentTurnOrigin::Cli,
        AgentTurnOrigin::DirectChat,
        AgentTurnOrigin::Unknown,
    ] {
        assert!(!allowed_for(Some(&origin), &browser, "click"), "{origin:?}");
    }
    assert!(!allowed_for(None, &browser, "click"));
}

#[tokio::test]
async fn allow_decides_for_the_origin_it_is_given() {
    let _serial = ALLOW_PATH.lock().await;
    let browser = listing(&["press"]);
    assert!(allow(Some(&cron()), &browser, "press", "abc"));
    assert!(!allow(Some(&web_chat()), &browser, "press", "abc"));
    assert!(!allow(None, &browser, "press", "abc"));
}

fn pending() -> Pending {
    Pending {
        task: TaskId::new("t-1"),
        action: "Open the next page".into(),
        target: "Next".into(),
        token: "token".into(),
    }
}

#[tokio::test]
async fn a_listed_task_step_is_approved_for_cron_without_a_gate() {
    let _serial = ALLOW_PATH.lock().await;
    let approved = approve_task_action(&pending(), &listing(&["task_step"]), Some(&cron())).await;
    assert!(approved.unwrap());
}

#[tokio::test]
async fn an_unlisted_or_untrusted_task_step_still_needs_the_gate() {
    // With no interactive gate this errors; with one, the forced gate denies a
    // non-WebChat turn. Either way the step is not approved.
    let unlisted = approve_task_action(&pending(), &listing(&["click"]), Some(&cron())).await;
    assert!(!matches!(unlisted, Ok(true)));
    for origin in [external_channel(), approval_workflow()] {
        let outcome =
            approve_task_action(&pending(), &listing(&["task_step"]), Some(&origin)).await;
        assert!(!matches!(outcome, Ok(true)), "{origin:?}");
    }
}

fn offline_config(actions: &[&str]) -> crate::config::Config {
    let mut config = crate::config::Config::default();
    // No module and no download: a call that reached the module fails fast.
    config.modules.enabled = false;
    config.modules.allow_download = false;
    config.browser = listing(actions);
    config
}

fn offline_client(actions: &[&str]) -> BrowserClient {
    BrowserClient::new(Arc::new(offline_config(actions)))
}

fn click() -> Action {
    Action::Click {
        target: Target::reference("e1"),
        new_tab: false,
    }
}

#[tokio::test]
async fn a_listed_direct_action_runs_for_cron_without_reading_the_page() {
    let _serial = ALLOW_PATH.lock().await;
    let client = offline_client(&["click"]);
    let session = SessionId::new("s-1");
    let outcome = approve_browser_action(&client, &session, &click(), false, Some(&cron())).await;
    assert!(outcome.is_ok(), "{outcome:?}");
}

#[tokio::test]
async fn an_unlisted_or_untrusted_direct_action_is_not_waved_through() {
    let session = SessionId::new("s-1");
    let unlisted = offline_client(&["press"]);
    let outcome = approve_browser_action(&unlisted, &session, &click(), false, Some(&cron())).await;
    assert!(outcome.is_err());
    let listed = offline_client(&["click"]);
    for origin in [Some(external_channel()), Some(approval_workflow()), None] {
        let outcome =
            approve_browser_action(&listed, &session, &click(), false, origin.as_ref()).await;
        assert!(outcome.is_err(), "{origin:?}");
    }
}

#[derive(Clone, Default)]
struct Logs(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Logs {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Logs {
    /// Capture this thread's logs while the returned guard lives.
    fn capture() -> (Self, tracing::subscriber::DefaultGuard) {
        let logs = Logs::default();
        let writer = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .finish();
        let guard = tracing::subscriber::set_default(subscriber);
        tracing::callsite::rebuild_interest_cache();
        (logs, guard)
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

#[tokio::test]
async fn an_allowed_action_is_logged_by_kind_and_digest_without_its_input() {
    let _serial = ALLOW_PATH.lock().await;
    let (logs, _guard) = Logs::capture();
    let client = offline_client(&["fill"]);
    let fill = Action::Fill {
        target: Target::selector("#secret-field"),
        value: "hunter2-password".into(),
    };
    let session = SessionId::new("s-1");
    approve_browser_action(&client, &session, &fill, false, Some(&cron()))
        .await
        .unwrap();
    let text = logs.text();
    let line = text
        .lines()
        .find(|line| line.contains(ALLOWED_LINE))
        .unwrap_or_else(|| panic!("no unattended log line in {text:?}"));
    assert!(
        line.contains("action=\"fill\"") || line.contains("action=fill"),
        "{line}"
    );
    assert!(line.contains("action_digest="), "{line}");
    assert!(line.contains("TrustedAutomation(Cron)"), "{line}");
    assert!(
        !line.contains("hunter2-password") && !line.contains("#secret-field"),
        "{line}"
    );
    assert!(!line.contains("job-1"), "{line}");
}

/// Run one `click` through `BrowserTool::execute` — the production entry
/// point — inside a CoreContext scoped with `origin`, as a cron, workflow or
/// chat entry point scopes its turn. The thread already holds a browser
/// session, so nothing before the approval decision needs the module.
async fn dispatch_click(origin: AgentTurnOrigin, actions: &[&str]) -> (String, String) {
    let (logs, _guard) = Logs::capture();
    let client = Arc::new(offline_client(actions));
    let key = format!("unattended-test:{}", uuid::Uuid::new_v4());
    thread_sessions().lock().await.insert(
        key.clone(),
        ThreadSession {
            id: SessionId::new("held-browser"),
            config_fingerprint: browser_session_fingerprint(&client),
            client: client.clone(),
            last_used: Instant::now(),
            bound_origin: None,
            password_typed: false,
        },
    );
    let tool = BrowserTool::new(client, 3);
    *tool.thread_key.lock().unwrap() = Some(key.clone());
    let context = CoreContext::for_test(DomainSet::full(), None);
    let result = CoreContext::scope_with_turn_origin(
        context,
        Some(origin),
        tool.execute(json!({"action": "click", "selector": "@e1"})),
    )
    .await
    .unwrap();
    thread_sessions().lock().await.remove(&key);
    (result.output(), logs.text())
}

#[tokio::test]
async fn the_tool_lets_a_listed_cron_click_past_approval_to_the_module() {
    let _serial = ALLOW_PATH.lock().await;
    let (output, logs) = dispatch_click(cron(), &["click"]).await;
    // Approval was skipped; the click reached `perform`, which fails only
    // because this test has no module.
    assert!(logs.contains(ALLOWED_LINE), "{logs}");
    assert!(!output.contains("policy-denied"), "{output}");
}

#[tokio::test]
async fn the_tool_lets_a_listed_scheduled_actions_click_past_approval_to_the_module() {
    let _serial = ALLOW_PATH.lock().await;
    let (output, logs) =
        dispatch_click(automation(TrustedAutomationSource::CronActions), &["click"]).await;
    assert!(logs.contains(ALLOWED_LINE), "{logs}");
    assert!(!output.contains("policy-denied"), "{output}");
}

/// The unattended pass lives inside `BrowserTool::execute`, so it is reachable
/// only if the host security gate lets a cron turn call `browser` at all. The
/// gate's read-only cron stage refuses acting and external-effect tools; the
/// browser declares neither (its consequential actions are gated inside
/// `execute`), so a cron turn — with or without the scheduled-actions opt-in —
/// reaches the `[browser] unattended_actions` check.
#[tokio::test]
async fn a_cron_browser_call_passes_the_security_gate_to_reach_the_unattended_pass() {
    use tinyagents_harness::host::security_gate::{SecurityGate, ToolCallRequest};
    let args = json!({"action": "click", "selector": "@e1"});
    let policy = Arc::new(SecurityPolicy {
        enabled: false,
        ..SecurityPolicy::default()
    });
    for origin in [cron(), automation(TrustedAutomationSource::CronActions)] {
        let browser: Box<dyn Tool> =
            Box::new(BrowserTool::new(Arc::new(offline_client(&["click"])), 3));
        assert!(!browser.external_effect_with_args(&args));
        let gate = crate::agent::tinyagents::host::OpenHumanSecurityGate::new(
            policy.clone(),
            vec![Arc::new(vec![browser])],
        );
        let request = ToolCallRequest::new("browser", args.clone(), "lead");
        let decision = CoreContext::scope_with_turn_origin(
            CoreContext::for_test(DomainSet::full(), None),
            Some(origin.clone()),
            gate.authorize_tool(&request),
        )
        .await
        .expect("authorization");
        assert!(decision.is_allowed(), "{origin:?}: {decision:?}");
    }
}

#[tokio::test]
async fn the_tool_keeps_every_other_turn_and_action_behind_the_gate() {
    let _serial = ALLOW_PATH.lock().await;
    for (origin, actions) in [
        (cron(), &["press"][..]),
        (cron(), &[][..]),
        (web_chat(), &["click"][..]),
        (external_channel(), &["click"][..]),
        (approval_workflow(), &["click"][..]),
        (AgentTurnOrigin::Unknown, &["click"][..]),
    ] {
        let (output, logs) = dispatch_click(origin.clone(), actions).await;
        assert!(!logs.contains(ALLOWED_LINE), "{origin:?}: {logs}");
        assert!(!output.is_empty(), "{origin:?}");
    }
}

#[tokio::test]
async fn allow_logs_the_canonical_kind_not_the_callers_string() {
    let _serial = ALLOW_PATH.lock().await;
    let (logs, _guard) = Logs::capture();
    assert!(allow(
        Some(&cron()),
        &listing(&["click"]),
        " CLICK ",
        "not-hex-digest"
    ));
    let text = logs.text();
    let line = text
        .lines()
        .find(|line| line.contains(ALLOWED_LINE))
        .unwrap();
    assert!(
        line.contains("action=\"click\"") || line.contains("action=click"),
        "{line}"
    );
    assert!(
        !line.contains(" CLICK ") && !line.contains("not-hex"),
        "{line}"
    );
}

/// Run one `click` through `BrowserTool::execute_with_context` inside a run
/// whose origin is `origin` and whose agent's browser is (or is not)
/// view-only. The conversation already holds a browser session under the
/// key that run would use, so nothing before the approval decision needs the
/// module.
async fn dispatch_click_in_run(
    origin: AgentTurnOrigin,
    actions: &[&str],
    browser_view_only: bool,
) -> (tinytools::ToolResult, String) {
    let (logs, _guard) = Logs::capture();
    let client = Arc::new(offline_client(actions));
    let thread = format!("unattended-run-{}", uuid::Uuid::new_v4());
    let scope = crate::core::runtime::agent_scope_dir(client.config());
    let key = super::super::view_only::pool_key(&scope, &thread, browser_view_only);
    thread_sessions().lock().await.insert(
        key.clone(),
        ThreadSession {
            id: SessionId::new("held-browser"),
            config_fingerprint: browser_session_fingerprint(&client),
            client: client.clone(),
            last_used: Instant::now(),
            bound_origin: None,
            password_typed: false,
        },
    );
    let tool = BrowserTool::new(client, 3);
    let mut host = crate::agent::tinyagents::host::OpenHumanRunContext::new();
    host.origin = Some(origin);
    host.browser_view_only = browser_view_only;
    let run = host.into_tinyagents(
        tinyagents_harness::context::RunConfig::new("unattended-run").with_thread(&thread),
    );
    let call = tinyagents_harness::tool::ToolExecutionContext::from_run_context(
        &run,
        tinyagents_harness::ids::CallId::new("unattended-run-call"),
    );
    let result = tool
        .execute_with_context(
            json!({"action": "click", "selector": "@e1"}),
            tinytools::ToolCallOptions::default(),
            Some(&call),
        )
        .await
        .unwrap();
    thread_sessions().lock().await.remove(&key);
    (result, logs.text())
}

/// `[browser] unattended_actions` waves a listed click through for a
/// scheduled-actions cron run, but never for a run whose agent's browser is
/// view-only: that run is refused before the unattended pass is consulted.
#[tokio::test]
async fn unattended_actions_cannot_reallow_a_click_for_a_view_only_run() {
    let _serial = ALLOW_PATH.lock().await;
    let scheduled = || automation(TrustedAutomationSource::CronActions);

    let (normal, logs) = dispatch_click_in_run(scheduled(), &["click"], false).await;
    assert!(logs.contains(ALLOWED_LINE), "{logs}");
    assert!(
        !normal.output().contains("view-only"),
        "{}",
        normal.output()
    );

    let (view_only, logs) = dispatch_click_in_run(scheduled(), &["click"], true).await;
    assert!(!logs.contains(ALLOWED_LINE), "{logs}");
    assert!(view_only.is_error, "{}", view_only.output());
    assert!(
        view_only.output().contains("`click`"),
        "{}",
        view_only.output()
    );
    assert!(
        view_only.output().contains("view-only"),
        "{}",
        view_only.output()
    );
}

async fn dispatch_cron_call(args: serde_json::Value, actions: &[&str]) -> String {
    let tool = BrowserTool::new(Arc::new(offline_client(actions)), 3);
    CoreContext::scope_with_turn_origin(
        CoreContext::for_test(DomainSet::full(), None),
        Some(cron()),
        tool.execute(args),
    )
    .await
    .unwrap()
    .output()
}

#[tokio::test]
async fn the_tool_refuses_a_cron_task_before_the_module_unless_task_is_listed() {
    let _serial = ALLOW_PATH.lock().await;
    let calls = [
        json!({"action": "task", "goal": "Read the news"}),
        json!({"action": "task_continue", "task_id": "t-1", "answer": "done"}),
    ];
    for args in calls {
        for actions in [&[][..], &["click", "type", "task_step"][..]] {
            let output = dispatch_cron_call(args.clone(), actions).await;
            assert!(
                output.contains("policy-denied"),
                "{args} {actions:?}: {output}"
            );
            assert!(output.contains("unattended_actions"), "{args}: {output}");
        }
        let output = dispatch_cron_call(args.clone(), &["task"]).await;
        assert!(!output.contains("policy-denied"), "{args}: {output}");
    }
}

#[tokio::test]
async fn a_task_is_refused_for_every_turn_that_is_not_a_live_chat_or_listed() {
    let _serial = ALLOW_PATH.lock().await;
    let args = json!({"action": "task", "goal": "Read the news"});
    let unlisted = listing(&["click", "fill", "type", "task_step"]);
    let listed = listing(&["task"]);
    let unattended = [
        cron(),
        automation(TrustedAutomationSource::CronActions),
        automation(TrustedAutomationSource::Background),
        automation(TrustedAutomationSource::Workflow {
            require_approval: false,
        }),
    ];
    let mut cases: Vec<(Option<AgentTurnOrigin>, &BrowserConfig)> = unattended
        .into_iter()
        .map(|origin| (Some(origin), &unlisted))
        .collect();
    for origin in [
        approval_workflow(),
        external_channel(),
        AgentTurnOrigin::Cli,
        AgentTurnOrigin::DirectChat,
        AgentTurnOrigin::Unknown,
    ] {
        cases.push((Some(origin), &listed));
    }
    cases.push((None, &listed));
    for (origin, browser) in cases {
        let error = approve_task_run(&args, browser, origin.as_ref()).unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with(tinytools::status::POLICY_DENIED_MARKER),
            "{origin:?}: {error}"
        );
    }
}

#[tokio::test]
async fn a_task_runs_in_a_live_chat_and_in_an_unattended_turn_that_lists_it() {
    let _serial = ALLOW_PATH.lock().await;
    let args = json!({"action": "task", "goal": "Read the news"});
    assert!(approve_task_run(&args, &BrowserConfig::default(), Some(&web_chat())).is_ok());
    for origin in [
        cron(),
        automation(TrustedAutomationSource::CronActions),
        automation(TrustedAutomationSource::Background),
        automation(TrustedAutomationSource::Workflow {
            require_approval: false,
        }),
    ] {
        let outcome = approve_task_run(&args, &listing(&["task"]), Some(&origin));
        assert!(outcome.is_ok(), "{origin:?}: {outcome:?}");
    }
}
