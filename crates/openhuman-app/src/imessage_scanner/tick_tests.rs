use super::*;
use parking_lot::Mutex;
use std::sync::Arc;

struct FakeDeps {
    gate: anyhow::Result<Option<Vec<String>>>,
    calls: Arc<Mutex<Vec<(String, String, String)>>>,
    fail_keys: Vec<String>,
}

impl FakeDeps {
    fn new(gate: Option<Vec<String>>) -> Self {
        Self {
            gate: Ok(gate),
            calls: Arc::new(Mutex::new(Vec::new())),
            fail_keys: Vec::new(),
        }
    }
}

#[async_trait]
impl TickDeps for FakeDeps {
    async fn fetch_gate(&self) -> anyhow::Result<Option<Vec<String>>> {
        match &self.gate {
            Ok(g) => Ok(g.clone()),
            Err(e) => Err(anyhow::anyhow!("{}", e)),
        }
    }
    async fn ingest_group(
        &self,
        account_id: &str,
        key: &str,
        transcript: String,
    ) -> anyhow::Result<()> {
        if self.fail_keys.iter().any(|k| k == key) {
            anyhow::bail!("forced failure");
        }
        self.calls
            .lock()
            .push((account_id.to_string(), key.to_string(), transcript));
        Ok(())
    }
}

fn chat_db() -> Option<PathBuf> {
    super::super::chat_db_path().filter(|p| p.exists())
}

#[tokio::test]
async fn skips_when_gate_disconnected() {
    let deps = FakeDeps::new(None);
    let out = run_single_tick(
        TickInput {
            db_path: PathBuf::from("/nonexistent/chat.db"),
            last_rowid: 0,
            account_id: "test".into(),
        },
        &deps,
    )
    .await
    .unwrap();
    assert!(out.skipped_unconnected);
    assert_eq!(out.groups_attempted, 0);
    assert_eq!(out.new_rowid, 0);
    assert!(deps.calls.lock().is_empty());
}

#[tokio::test]
#[ignore = "reads the operator's real macOS ~/Library/Messages/chat.db (needs Full Disk Access); run: cargo test --manifest-path crates/openhuman-app/Cargo.toml imessage_scanner::tick_tests -- --ignored"]
async fn run_single_tick_ingests_groups_from_real_chatdb() {
    let Some(db) = chat_db() else {
        eprintln!("chat.db not available — skipping");
        return;
    };
    let deps = FakeDeps::new(Some(vec!["*".into()]));
    let out = run_single_tick(
        TickInput {
            db_path: db,
            last_rowid: 0,
            account_id: "local".into(),
        },
        &deps,
    )
    .await
    .unwrap();
    assert!(!out.skipped_unconnected);
    assert!(
        out.groups_ingested >= 1,
        "expected at least one group ingested from real chat.db, got {:?}",
        out
    );
    assert!(out.new_rowid > 0);
    let calls = deps.calls.lock();
    assert_eq!(calls.len(), out.groups_ingested);
    for (acct, key, transcript) in calls.iter() {
        assert_eq!(acct, "local");
        assert!(key.contains(':'), "key missing YMD: {}", key);
        assert!(!transcript.is_empty());
    }
}

#[tokio::test]
#[ignore = "reads the operator's real macOS ~/Library/Messages/chat.db (needs Full Disk Access); run: cargo test --manifest-path crates/openhuman-app/Cargo.toml imessage_scanner::tick_tests -- --ignored"]
async fn run_single_tick_keeps_cursor_on_group_failure() {
    let Some(db) = chat_db() else {
        return;
    };
    // First, sniff one key so we know what to fail.
    let probe = FakeDeps::new(Some(vec!["*".into()]));
    let _ = run_single_tick(
        TickInput {
            db_path: db.clone(),
            last_rowid: 0,
            account_id: "probe".into(),
        },
        &probe,
    )
    .await
    .unwrap();
    let Some(first_key) = probe.calls.lock().first().map(|(_, k, _)| k.clone()) else {
        eprintln!("no groups in chat.db — skipping");
        return;
    };

    let mut deps = FakeDeps::new(Some(vec!["*".into()]));
    deps.fail_keys = vec![first_key];
    let out = run_single_tick(
        TickInput {
            db_path: db,
            last_rowid: 0,
            account_id: "fail".into(),
        },
        &deps,
    )
    .await
    .unwrap();
    assert!(out.had_group_failure);
    assert_eq!(out.new_rowid, 0, "cursor must stay on failure");
}

struct CapturedLog(Mutex<Vec<String>>);

impl log::Log for CapturedLog {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        self.0.lock().push(record.args().to_string());
    }
    fn flush(&self) {}
}

static CAPTURED_LOG: CapturedLog = CapturedLog(Mutex::new(Vec::new()));

fn chat_db_with_one_message(
    dir: &std::path::Path,
    chat_identifier: &str,
    unix_secs: i64,
) -> PathBuf {
    let path = dir.join("chat.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        "CREATE TABLE handle (ROWID INTEGER PRIMARY KEY, id TEXT);
         CREATE TABLE chat (ROWID INTEGER PRIMARY KEY, chat_identifier TEXT, display_name TEXT);
         CREATE TABLE message (ROWID INTEGER PRIMARY KEY, guid TEXT, text TEXT, attributedBody BLOB,
                               date INTEGER, is_from_me INTEGER, handle_id INTEGER, service TEXT);
         CREATE TABLE chat_message_join (chat_id INTEGER, message_id INTEGER);",
    )
    .unwrap();
    conn.execute("INSERT INTO handle VALUES (1, ?1)", [chat_identifier])
        .unwrap();
    conn.execute("INSERT INTO chat VALUES (1, ?1, NULL)", [chat_identifier])
        .unwrap();
    conn.execute(
        "INSERT INTO message VALUES (1, 'guid-1', 'hello', NULL, ?1, 0, 1, 'iMessage')",
        [(unix_secs - 978_307_200) * 1_000_000_000],
    )
    .unwrap();
    conn.execute("INSERT INTO chat_message_join VALUES (1, 1)", [])
        .unwrap();
    path
}

#[tokio::test]
async fn a_failed_group_is_logged_by_day_without_the_chat_identifier() {
    let chat_identifier = "+15550100";
    let unix_secs = 1_700_000_000;
    let day = seconds_to_ymd(unix_secs);
    let dir = tempfile::tempdir().unwrap();
    let db_path = chat_db_with_one_message(dir.path(), chat_identifier, unix_secs);
    log::set_logger(&CAPTURED_LOG).expect("no other logger is installed in this test binary");
    log::set_max_level(log::LevelFilter::Trace);

    let mut deps = FakeDeps::new(Some(vec![]));
    deps.fail_keys = vec![format!("{chat_identifier}:{day}")];
    let out = run_single_tick(
        TickInput {
            db_path,
            last_rowid: 0,
            account_id: "test".into(),
        },
        &deps,
    )
    .await
    .unwrap();

    assert!(out.had_group_failure);
    let lines = CAPTURED_LOG.0.lock().clone();
    assert!(
        lines
            .iter()
            .any(|line| line.contains(&format!("day={day}"))),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains(chat_identifier)),
        "{lines:?}"
    );
}
