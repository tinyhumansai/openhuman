use super::*;
use crate::channels::runtime::{ChannelHandle, TestChannel};
use crate::core::runtime::Tenant;
use std::sync::atomic::Ordering;

fn channel(name: &str, target: Option<&str>) -> (Arc<ChannelHandle>, Arc<TestChannel>) {
    let mut channel = TestChannel::new(name);
    channel.proactive_target = target.map(str::to_owned);
    let channel = Arc::new(channel);
    (Arc::new(ChannelHandle::Test(Arc::clone(&channel))), channel)
}

fn proactive_event() -> DomainEvent {
    proactive_event_for(None)
}

fn proactive_event_for(tenant: Option<Tenant>) -> DomainEvent {
    DomainEvent::ProactiveMessageRequested {
        source: "cron:test".into(),
        message: "Hello!".into(),
        job_name: Some("test".into()),
        tenant,
    }
}

fn agent(id: &str) -> Option<Tenant> {
    Some(Tenant {
        profile: None,
        agent: Some(id.into()),
    })
}

fn telegram_subscriber(
    bindings: &[(&str, &str)],
) -> (ProactiveMessageSubscriber, Arc<TestChannel>) {
    let (ch, state) = channel("telegram", Some("telegram"));
    let map: HashMap<String, Arc<ChannelHandle>> = [("telegram".into(), ch)].into();
    let bindings = bindings
        .iter()
        .map(|(channel, agent)| ((*channel).to_owned(), (*agent).to_owned()))
        .collect();
    let sub = ProactiveMessageSubscriber::new(Arc::new(map), Some("telegram".into()), bindings);
    (sub, state)
}

#[tokio::test]
async fn an_embedded_agents_output_is_not_sent_to_an_unbound_host_channel() {
    let (sub, state) = telegram_subscriber(&[]);

    sub.handle(&proactive_event_for(agent("teeny"))).await;

    assert_eq!(state.send_count.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_bound_agents_output_reaches_its_own_channel() {
    let (sub, state) = telegram_subscriber(&[("telegram", "teeny")]);

    sub.handle(&proactive_event_for(agent("teeny"))).await;

    assert_eq!(state.send_count.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn output_of_another_tenant_is_not_sent_to_a_bound_channel() {
    let (sub, state) = telegram_subscriber(&[("telegram", "teeny")]);

    sub.handle(&proactive_event_for(agent("other"))).await;
    sub.handle(&proactive_event()).await;
    sub.handle(&proactive_event_for(Some(Tenant::default())))
        .await;

    assert_eq!(state.send_count.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_profiles_output_is_not_sent_to_host_channels() {
    let (sub, state) = telegram_subscriber(&[]);

    sub.handle(&proactive_event_for(Some(Tenant {
        profile: Some("u-alice".into()),
        agent: None,
    })))
    .await;

    assert_eq!(state.send_count.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn the_hosts_own_output_reaches_an_unbound_channel() {
    let (sub, state) = telegram_subscriber(&[]);

    sub.handle(&proactive_event_for(Some(Tenant::default())))
        .await;

    assert_eq!(state.send_count.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn routes_to_active_external_channel() {
    let (ch, state) = channel("telegram", Some("telegram"));
    let map: HashMap<String, Arc<ChannelHandle>> = [("telegram".into(), ch)].into();
    let sub =
        ProactiveMessageSubscriber::new(Arc::new(map), Some("telegram".into()), HashMap::new());

    sub.handle(&proactive_event()).await;

    assert_eq!(state.send_count.load(Ordering::SeqCst), 1);
    assert_eq!(state.outbound_intent_count.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn web_and_external_proactive_subscribers_deliver_each_destination_once() {
    let (ch, state) = channel("telegram", Some("telegram"));
    let map: HashMap<String, Arc<ChannelHandle>> = [("telegram".into(), ch)].into();
    let external =
        ProactiveMessageSubscriber::new(Arc::new(map), Some("telegram".into()), HashMap::new());
    let web = crate::web_chat::proactive::WebProactiveSubscriber;
    let mut web_events = crate::web_chat::subscribe_web_channel_events();
    let event = proactive_event();

    web.handle(&event).await;
    external.handle(&event).await;

    let delivered = web_events.recv().await.expect("web event");
    assert_eq!(delivered.event_name(), "proactive_message");
    assert!(matches!(
        delivered.wire_event(),
        crate::web_chat::WebChannelEvent::ProactiveMessage {
            full_response: Some(response), ..
        } if response == "Hello!"
    ));
    assert!(
        web_events.try_recv().is_err(),
        "web event must not be duplicated"
    );
    assert_eq!(state.send_count.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn skips_external_when_channel_has_no_proactive_target() {
    // The active channel is the configured default, but it has no resolvable
    // delivery target (e.g. Telegram with no stored chat). Proactive routing
    // must skip it rather than calling `send` with an empty recipient
    // (#3794 review — Codex P2).
    let (ch, state) = channel("telegram", None);
    let map: HashMap<String, Arc<ChannelHandle>> = [("telegram".into(), ch)].into();
    let sub =
        ProactiveMessageSubscriber::new(Arc::new(map), Some("telegram".into()), HashMap::new());

    sub.handle(&proactive_event()).await;

    assert_eq!(state.send_count.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn skips_external_when_active_is_web() {
    let (ch, state) = channel("telegram", Some("telegram"));
    let map: HashMap<String, Arc<ChannelHandle>> = [("telegram".into(), ch)].into();
    let sub = ProactiveMessageSubscriber::new(Arc::new(map), Some("web".into()), HashMap::new());

    sub.handle(&proactive_event()).await;

    // Active channel is "web" — external channel should NOT be called.
    assert_eq!(state.send_count.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn skips_external_when_active_is_none() {
    let (ch, state) = channel("telegram", Some("telegram"));
    let map: HashMap<String, Arc<ChannelHandle>> = [("telegram".into(), ch)].into();
    let sub = ProactiveMessageSubscriber::new(Arc::new(map), None, HashMap::new());

    sub.handle(&proactive_event()).await;

    assert_eq!(state.send_count.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn runtime_update_active_channel() {
    let (ch, state) = channel("discord", Some("discord"));
    let map: HashMap<String, Arc<ChannelHandle>> = [("discord".into(), ch)].into();
    let sub = ProactiveMessageSubscriber::new(Arc::new(map), None, HashMap::new());

    // Initially no active channel — external not called.
    sub.handle(&proactive_event()).await;
    assert_eq!(state.send_count.load(Ordering::SeqCst), 0);

    // Update at runtime.
    sub.set_active_channel(Some("discord".into()));
    sub.handle(&proactive_event()).await;
    assert_eq!(state.send_count.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn ignores_non_proactive_events() {
    let (ch, state) = channel("telegram", Some("telegram"));
    let map: HashMap<String, Arc<ChannelHandle>> = [("telegram".into(), ch)].into();
    let sub =
        ProactiveMessageSubscriber::new(Arc::new(map), Some("telegram".into()), HashMap::new());

    sub.handle(&DomainEvent::CronJobTriggered {
        job_id: "j".into(),
        job_name: "test-job".into(),
        job_type: "agent".into(),
    })
    .await;

    assert_eq!(state.send_count.load(Ordering::SeqCst), 0);
}
