use super::*;
use serde_json::json;

const RELAY_THREAD_ID: &str = "channel:telegram/42/-100";

fn params(message_id: &str, text: &str) -> RelayInboundParams {
    serde_json::from_value(json!({
        "channel": "telegram",
        "chat_id": "-100",
        "sender_id": "42",
        "message_id": message_id,
        "text": text,
    }))
    .expect("params")
}

#[tokio::test]
async fn an_inbound_message_is_recorded_once() {
    let tmp = tempfile::tempdir().unwrap();
    let p = params("m1", "hello");
    let thread = RELAY_THREAD_ID.to_owned();
    assert_eq!(
        record_inbound(
            &crate::core::runtime::DispatchCtx::ambient(),
            tmp.path(),
            &p,
            &thread
        )
        .await,
        Ok(Recorded::New)
    );
    assert_eq!(
        record_inbound(
            &crate::core::runtime::DispatchCtx::ambient(),
            tmp.path(),
            &p,
            &thread
        )
        .await,
        Ok(Recorded::Duplicate),
        "a gateway retry is not recorded twice"
    );

    let threads = crate::threads::store::list_threads(
        &crate::core::runtime::DispatchCtx::ambient(),
        tmp.path().to_path_buf(),
    )
    .unwrap();
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].id, thread);
    assert_eq!(threads[0].title, "telegram · 42 · -100");
    let messages = crate::threads::store::get_messages(
        &crate::core::runtime::DispatchCtx::ambient(),
        tmp.path().to_path_buf(),
        &thread,
    )
    .unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].id, "user:m1");
    assert_eq!(messages[0].sender, "user");
    assert_eq!(messages[0].extra_metadata["channel"], "telegram");
}

async fn append_legacy(dir: &Path, thread: &str, id: &str, sender: &str, content: &str) {
    conversations::append_message(
        crate::core::runtime::DispatchCtx::ambient(),
        dir.to_path_buf(),
        thread.to_string(),
        ConversationMessage {
            id: id.to_string(),
            content: content.to_string(),
            message_type: "text".to_string(),
            extra_metadata: json!({ "scope": "channel", "channel": "telegram" }),
            sender: sender.to_string(),
            created_at: Utc::now().to_rfc3339(),
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn legacy_rows_seed_the_next_turn() {
    let tmp = tempfile::tempdir().unwrap();
    let thread = RELAY_THREAD_ID.to_owned();
    record_inbound(
        &crate::core::runtime::DispatchCtx::ambient(),
        tmp.path(),
        &params("m0", "first"),
        &thread,
    )
    .await
    .unwrap();
    append_legacy(tmp.path(), &thread, "user:old1", "user", "hello").await;
    append_legacy(
        tmp.path(),
        &thread,
        "assistant:old1",
        "assistant",
        "hi\n\nthere",
    )
    .await;
    let second = params("m2", "again");
    record_inbound(
        &crate::core::runtime::DispatchCtx::ambient(),
        tmp.path(),
        &second,
        &thread,
    )
    .await
    .unwrap();

    let prior = prior_turns(
        &crate::core::runtime::DispatchCtx::ambient(),
        tmp.path(),
        &thread,
        "m2",
        10,
    )
    .await
    .unwrap();
    let rows: Vec<(String, String)> = prior
        .iter()
        .map(|m| (m.role.clone(), m.content.clone()))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("user".to_string(), "hello".to_string()),
            ("assistant".to_string(), "hi\n\nthere".to_string()),
        ],
        "earlier legacy turns only, not the message being answered"
    );
    let limited = prior_turns(
        &crate::core::runtime::DispatchCtx::ambient(),
        tmp.path(),
        &thread,
        "m2",
        1,
    )
    .await
    .unwrap();
    assert_eq!(limited.len(), 1);
    assert_eq!(limited[0].content, "hi\n\nthere", "the most recent rows");
}

#[tokio::test]
async fn rows_the_relay_records_do_not_seed_the_next_turn() {
    let tmp = tempfile::tempdir().unwrap();
    let first = params("m1", "text the turn never accepted");
    let thread = RELAY_THREAD_ID.to_owned();
    record_inbound(
        &crate::core::runtime::DispatchCtx::ambient(),
        tmp.path(),
        &first,
        &thread,
    )
    .await
    .unwrap();
    record_reply(
        &crate::core::runtime::DispatchCtx::ambient(),
        tmp.path(),
        &first,
        &thread,
        &["refused".into()],
    )
    .await
    .unwrap();
    record_inbound(
        &crate::core::runtime::DispatchCtx::ambient(),
        tmp.path(),
        &params("m2", "again"),
        &thread,
    )
    .await
    .unwrap();

    let prior = prior_turns(
        &crate::core::runtime::DispatchCtx::ambient(),
        tmp.path(),
        &thread,
        "m2",
        10,
    )
    .await
    .unwrap();
    assert!(
        prior.is_empty(),
        "the session owns relayed turns; got {:?}",
        prior.iter().map(|m| &m.content).collect::<Vec<_>>()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_retries_of_one_message_record_it_once() {
    let tmp = tempfile::tempdir().unwrap();
    let p = params("race", "hello");
    let thread = RELAY_THREAD_ID.to_owned();
    let mut tasks = Vec::new();
    for _ in 0..8 {
        let dir = tmp.path().to_path_buf();
        let (p, thread) = (p.clone(), thread.clone());
        tasks.push(tokio::spawn(async move {
            record_inbound(
                &crate::core::runtime::DispatchCtx::ambient(),
                &dir,
                &p,
                &thread,
            )
            .await
        }));
    }
    let mut new = 0;
    for task in tasks {
        if task.await.unwrap() == Ok(Recorded::New) {
            new += 1;
        }
    }
    assert_eq!(new, 1, "exactly one concurrent retry is the new message");
    let messages = crate::threads::store::get_messages(
        &crate::core::runtime::DispatchCtx::ambient(),
        tmp.path().to_path_buf(),
        &thread,
    )
    .unwrap();
    assert_eq!(messages.len(), 1);
}
