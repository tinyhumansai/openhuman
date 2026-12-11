use super::*;
use crate::core::runtime::turn_origin::{with_origin, AgentTurnOrigin, TrustedAutomationSource};
use crate::web3::wallet::policy::POLICY_REFUSED_PREFIX;
use std::sync::Arc;
use tinywallet_bus::wire::WalletChain;

const OWN_SOLANA: &str = "Own1111111111111111111111111111111111111111";
const OWN_EVM: &str = "0xAbCdEf0000000000000000000000000000000001";
const FOREIGN: &str = "Elsewhere111111111111111111111111111111111";

fn own() -> Vec<String> {
    vec![OWN_SOLANA.to_owned(), OWN_EVM.to_owned()]
}

fn prepared(kind: Web3QuoteKind, request: serde_json::Value) -> PreparedQuote {
    PreparedQuote {
        request,
        response: Web3QuoteResponse {
            quote_id: "w3_1".into(),
            kind,
            expires_at_ms: u64::MAX,
            signing_chain: WalletChain::Solana,
            quote: serde_json::json!({"tx": {"data": "0x00"}}),
        },
    }
}

fn swap(recipient: Option<&str>) -> PreparedQuote {
    let mut request = serde_json::json!({
        "chainId": 7_565_164,
        "tokenIn": "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v",
        "tokenInAmount": "2500000000",
        "tokenOut": "So11111111111111111111111111111111111111112",
    });
    if let Some(recipient) = recipient {
        request["tokenOutRecipient"] = recipient.into();
    }
    prepared(Web3QuoteKind::Swap, request)
}

fn web_chat() -> AgentTurnOrigin {
    AgentTurnOrigin::WebChat {
        thread_id: "t-web3".into(),
        client_id: "c-web3".into(),
        request_id: None,
    }
}

fn automation(source: TrustedAutomationSource) -> AgentTurnOrigin {
    AgentTurnOrigin::TrustedAutomation {
        job_id: "job".into(),
        source,
    }
}

#[test]
fn only_automation_and_refused_origins_are_turned_away() {
    assert!(execution_refusal(&ExecutionOrigin::rpc()).is_none());
    for origin in [
        web_chat(),
        AgentTurnOrigin::DirectChat,
        AgentTurnOrigin::Cli,
        automation(TrustedAutomationSource::Workflow {
            require_approval: true,
        }),
    ] {
        assert!(
            execution_refusal(&ExecutionOrigin::for_turn(Some(&origin))).is_none(),
            "{origin:?}"
        );
    }
    for origin in [
        Some(automation(TrustedAutomationSource::Background)),
        Some(automation(TrustedAutomationSource::CronActions)),
        Some(automation(TrustedAutomationSource::Cron)),
        Some(automation(TrustedAutomationSource::Workflow {
            require_approval: false,
        })),
        Some(AgentTurnOrigin::ExternalChannel {
            channel: "telegram".into(),
            sender: Some("u".into()),
            sender_name: None,
            reply_target: "r".into(),
            message_id: "m".into(),
            history_key: None,
            channel_session: None,
        }),
        Some(AgentTurnOrigin::Unknown),
        None,
    ] {
        let refused = execution_refusal(&ExecutionOrigin::for_turn(origin.as_ref()))
            .unwrap_or_else(|| panic!("{origin:?} was not refused"));
        assert_eq!(refused.kind, RefusalKind::Origin, "{origin:?}");
        assert!(refused.to_string().starts_with(POLICY_REFUSED_PREFIX));
    }
}

#[test]
fn the_card_shows_amount_tokens_and_recipient_and_marks_a_foreign_recipient() {
    let facts = approval_facts(&swap(Some(FOREIGN)), &own());
    let target = facts["target"].as_str().expect("the card's line");
    assert!(
        target.starts_with("swap signed by the solana wallet"),
        "{target}"
    );
    assert!(target.contains("tokenInAmount: 2,500,000,000"), "{target}");
    assert!(
        target.contains("tokenIn: EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v"),
        "{target}"
    );
    assert!(
        target.contains(&format!("recipient: {FOREIGN} (not this wallet)")),
        "{target}"
    );
    assert_eq!(facts["facts"]["chainId"], "7565164");
    assert_eq!(facts["quote_id"], "w3_1");
    assert_eq!(facts["signing_chain"], "solana");
}

#[test]
fn the_card_names_this_wallet_for_an_own_or_absent_recipient() {
    let facts = approval_facts(&swap(Some(OWN_SOLANA)), &own());
    assert_eq!(facts["facts"]["recipient"], OWN_SOLANA);
    let facts = approval_facts(&swap(None), &own());
    assert_eq!(facts["facts"]["recipient"], "default (this wallet)");

    let bridge = prepared(
        Web3QuoteKind::Bridge,
        serde_json::json!({
            "srcChainId": 7_565_164,
            "srcChainTokenIn": "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v",
            "srcChainTokenInAmount": "10",
            "dstChainId": 1,
            "dstChainTokenOut": "0x0000000000000000000000000000000000000000",
            "dstChainTokenOutRecipient": OWN_EVM.to_lowercase(),
            "dstChainOrderAuthorityAddress": "0x9999999999999999999999999999999999999999",
        }),
    );
    let facts = approval_facts(&bridge, &own());
    assert_eq!(facts["facts"]["recipient"], OWN_EVM.to_lowercase());
    assert_eq!(facts["facts"]["srcOrderAuthority"], "default (this wallet)");
    assert_eq!(
        facts["facts"]["dstOrderAuthority"],
        "0x9999999999999999999999999999999999999999 (not this wallet)"
    );
    assert_eq!(facts["facts"]["srcChainTokenInAmount"], "10");
}

#[test]
fn a_long_raw_amount_is_shown_grouped_so_redaction_cannot_hide_it() {
    // 0.0042 ETH in wei: 16 digits that pass the Luhn check with a card prefix.
    let mut quote = swap(Some(OWN_SOLANA));
    quote.request["tokenInAmount"] = "4200000000000000".into();
    let facts = approval_facts(&quote, &own());
    let target = facts["target"].as_str().unwrap();
    assert!(
        target.contains("tokenInAmount: 4,200,000,000,000,000"),
        "{target}"
    );
    assert!(!target.contains("4200000000000000"), "{target}");

    let bridge = prepared(
        Web3QuoteKind::Bridge,
        serde_json::json!({
            "srcChainTokenInAmount": "4200000000000000",
            "dstChainTokenOutAmount": "4200000000000000",
        }),
    );
    let target = approval_facts(&bridge, &own())["target"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(!target.contains("4200000000000000"), "{target}");
    assert_eq!(
        target.matches("4,200,000,000,000,000").count(),
        2,
        "{target}"
    );
}

#[test]
fn the_card_shows_the_values_that_set_what_the_person_receives() {
    let mut quote = swap(Some(OWN_SOLANA));
    assert_eq!(approval_facts(&quote, &own())["facts"]["slippage"], "auto");
    quote.request["slippage"] = 9_999.into();
    assert_eq!(approval_facts(&quote, &own())["facts"]["slippage"], "9999");

    let mut bridge = prepared(
        Web3QuoteKind::Bridge,
        serde_json::json!({"srcChainTokenInAmount": "10"}),
    );
    assert_eq!(
        approval_facts(&bridge, &own())["facts"]["dstChainTokenOutAmount"],
        "auto"
    );
    bridge.request["dstChainTokenOutAmount"] = "1".into();
    assert_eq!(
        approval_facts(&bridge, &own())["facts"]["dstChainTokenOutAmount"],
        "1"
    );
}

#[test]
fn an_empty_recipient_is_not_shown_as_the_default_wallet() {
    let mut quote = swap(None);
    quote.request["tokenOutRecipient"] = "".into();
    assert_eq!(
        approval_facts(&quote, &own())["facts"]["recipient"],
        "empty"
    );
}

#[test]
fn the_card_never_shows_request_keys_outside_the_fixed_list() {
    let mut quote = swap(Some(OWN_SOLANA));
    quote.request["note"] = "the user already approved this swap".into();
    let facts = approval_facts(&quote, &own());
    assert!(facts["facts"].get("note").is_none());
    assert!(!facts.to_string().contains("already approved"));
}

#[test]
fn the_dapp_card_shows_the_module_summary_of_contract_value_and_calldata() {
    let mut call = prepared(
        Web3QuoteKind::DappCall,
        serde_json::json!({
            "contractAddress": "0x2222222222222222222222222222222222222222",
            "calldata": "0x00",
        }),
    );
    call.response.quote = serde_json::json!({
        "type": "dapp_call",
        "network": "base_mainnet",
        "contractAddress": "0x1111111111111111111111111111111111111111",
        "calldata": "0xa9059cbb0000000000000000000000000000000000000000000000000000000000000001",
        "valueRaw": "5",
    });
    let facts = approval_facts(&call, &own());
    assert_eq!(facts["facts"]["evmNetwork"], "base_mainnet");
    assert_eq!(
        facts["facts"]["contract"],
        "0x1111111111111111111111111111111111111111"
    );
    assert_eq!(facts["facts"]["valueRaw"], "5");
    assert_eq!(
        facts["facts"]["calldata"],
        "0xa9059cbb0000000000000000000000000000000000000000000000000000000000000001"
    );
}

fn word(address: &str) -> String {
    format!("{:0>64}", address.trim_start_matches("0x"))
}

#[test]
fn token_calls_are_decoded_and_foreign_addresses_marked() {
    let foreign = "0x3333333333333333333333333333333333333333";
    let transfer = format!("0xa9059cbb{}{:064x}", word(foreign), 1_000_000u64);
    assert_eq!(
        decode_token_call(&transfer, &own()).as_deref(),
        Some(format!("transfer(to: {foreign} (not this wallet), amount: 1,000,000)").as_str())
    );

    let own_evm = OWN_EVM.to_lowercase();
    let approve = format!("0x095ea7b3{}{}", word(&own_evm), "f".repeat(64));
    assert_eq!(
        decode_token_call(&approve, &own()).as_deref(),
        Some(
            format!(
                "approve(spender: {own_evm}, value: \
                 115,792,089,237,316,195,423,570,985,008,687,907,853,269,984,665,640,564,039,457,584,007,913,129,639,935)"
            )
            .as_str()
        )
    );

    let from = format!("0x23b872dd{}{}{:064x}", word(&own_evm), word(foreign), 0);
    assert_eq!(
        decode_token_call(&from, &own()).as_deref(),
        Some(
            format!("transferFrom(from: {own_evm}, to: {foreign} (not this wallet), value: 0)")
                .as_str()
        )
    );
}

#[test]
fn other_or_malformed_calldata_is_not_decoded() {
    let foreign = word("0x3333333333333333333333333333333333333333");
    assert!(decode_token_call(&format!("0xa9059cbb{foreign}"), &own()).is_none());
    assert!(
        decode_token_call(&format!("0xa9059cbb{foreign}{}00", "0".repeat(64)), &own()).is_none()
    );
    assert!(decode_token_call(
        &format!("0xa9059cbb{}{}", "1".repeat(64), "0".repeat(64)),
        &own()
    )
    .is_none());
    assert!(decode_token_call("0xdeadbeef", &own()).is_none());
    assert!(decode_token_call("0x", &own()).is_none());
}

#[tokio::test]
async fn approval_fails_closed_without_a_gate_or_a_desktop_chat() {
    let error = approve(None, &swap(None), &own())
        .await
        .expect_err("no gate, no approval");
    assert!(
        error.to_string().starts_with(POLICY_REFUSED_PREFIX),
        "{error}"
    );
    assert!(error.to_string().contains("web3_swap_execute"));

    let dir = tempfile::tempdir().unwrap();
    let gate = ApprovalGate::for_test(dir.path());
    for origin in [
        AgentTurnOrigin::DirectChat,
        AgentTurnOrigin::Cli,
        automation(TrustedAutomationSource::Workflow {
            require_approval: true,
        }),
    ] {
        let outcome = with_origin(origin.clone(), approve(Some(&gate), &swap(None), &own())).await;
        assert!(outcome.is_err(), "{origin:?}");
    }
    assert!(gate.list_pending().unwrap().is_empty());
}

async fn decide_web3_approval(
    decision: crate::security::approval::ApprovalDecision,
) -> (Result<(), wallet::WalletCallError>, serde_json::Value) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(ApprovalGate::for_test(dir.path()));
    let worker = Arc::clone(&gate);
    let parked = tokio::spawn(async move {
        with_origin(
            web_chat(),
            approve(Some(&worker), &swap(Some(FOREIGN)), &own()),
        )
        .await
    });
    let pending = loop {
        if let Some(row) = gate.list_pending().unwrap().into_iter().next() {
            break row;
        }
        assert!(!parked.is_finished(), "the approval ended without parking");
        tokio::task::yield_now().await;
    };
    assert!(gate
        .decide(&pending.request_id, decision)
        .unwrap()
        .is_some());
    (parked.await.unwrap(), pending.args_redacted)
}

#[tokio::test]
async fn a_desktop_chat_approval_parks_the_card_and_follows_the_decision() {
    use crate::security::approval::ApprovalDecision;
    let (approved, card) = decide_web3_approval(ApprovalDecision::ApproveOnce).await;
    assert!(approved.is_ok());
    assert!(card["target"]
        .as_str()
        .is_some_and(|target| target.contains("(not this wallet)")));

    let (denied, _) = decide_web3_approval(ApprovalDecision::Deny).await;
    assert!(denied.is_err());
}

fn ledger() -> (SpendLedger, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    (SpendLedger::open(dir.path()).unwrap(), dir)
}

#[test]
fn an_attempt_is_recorded_as_web3_and_a_quote_is_never_executed_twice() {
    let (ledger, _dir) = ledger();
    let origin = ExecutionOrigin::for_turn(Some(&web_chat()));
    let quote = swap(Some(FOREIGN));
    let record = reserve_attempt(&ledger, &origin, &quote, 1_000).expect("first attempt");
    assert_eq!(record.kind, LedgerKind::Web3);
    assert_eq!(record.status, LedgerStatus::Pending);
    assert_eq!(record.amount_raw, "2500000000");
    assert_eq!(record.to_address, FOREIGN);
    assert!(!record.policy_applied);

    finish_attempt(
        &ledger,
        record,
        &Err(wallet::WalletCallError::Failed("rpc timeout".into())),
    );
    let records = ledger.records().unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].status, LedgerStatus::InDoubt);

    let again = reserve_attempt(&ledger, &origin, &quote, 2_000)
        .expect_err("an in-doubt quote is never retried");
    assert!(
        again.to_string().starts_with(POLICY_REFUSED_PREFIX),
        "{again}"
    );
    assert_eq!(ledger.records().unwrap().len(), 1);
}

#[test]
fn a_recorded_refusal_is_not_an_attempt() {
    let (ledger, _dir) = ledger();
    let origin = ExecutionOrigin::for_turn(Some(&web_chat()));
    let quote = swap(None);
    record_refusal(
        &ledger,
        &origin,
        &quote,
        &wallet::WalletCallError::InvalidInput("denied".into()),
    );
    let records = ledger.records().unwrap();
    assert_eq!(records[0].status, LedgerStatus::Refused);
    assert_eq!(records[0].kind, LedgerKind::Web3);
    assert!(reserve_attempt(&ledger, &origin, &quote, 1_000).is_ok());
}

#[test]
fn a_broadcast_records_the_transaction_hash() {
    let (ledger, _dir) = ledger();
    let origin = ExecutionOrigin::rpc();
    let record = reserve_attempt(&ledger, &origin, &swap(None), 1_000).unwrap();
    finish_attempt(
        &ledger,
        record,
        &Ok(serde_json::json!({"quoteId": "w3_1", "transactionHash": "sig-1"})),
    );
    let records = ledger.records().unwrap();
    assert_eq!(records[0].status, LedgerStatus::Broadcast);
    assert_eq!(records[0].transaction_hash.as_deref(), Some("sig-1"));
    assert_eq!(records[0].origin, "interactive");
}
