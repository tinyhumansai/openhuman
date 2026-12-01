//! Who may execute a prepared Web3 quote, what the person approving it is
//! shown, and its spend-ledger record.

use tinywallet_bus::wire::{Web3QuoteKind, Web3QuoteResponse};

use crate::security::approval::{ApprovalGate, GateOutcome};
use crate::web3::wallet::ledger::{LedgerKind, LedgerRecord, LedgerStatus, SpendLedger};
use crate::web3::wallet::policy::{
    refusal, wall_clock_ms, ExecutionOrigin, PolicyRefusal, RefusalKind,
};

use super::wallet;

/// A module quote with the request parameters the host forwarded to get it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PreparedQuote {
    pub(super) request: serde_json::Value,
    pub(super) response: Web3QuoteResponse,
}

/// The refusal for an origin that may never execute a Web3 quote: a provider
/// transaction carries no asset, amount or recipient the spend caps could
/// hold, so only a person confirming in the wallet UI or approving in chat can
/// let one through.
pub(super) fn execution_refusal(origin: &ExecutionOrigin) -> Option<PolicyRefusal> {
    match origin {
        ExecutionOrigin::Interactive { .. } | ExecutionOrigin::Agent { .. } => None,
        ExecutionOrigin::Automation { class } | ExecutionOrigin::Refused { class } => {
            Some(refusal(
                RefusalKind::Origin,
                format!("a {class} turn cannot execute Web3 swaps, bridges or dapp calls"),
            ))
        }
    }
}

fn execute_tool(kind: Web3QuoteKind) -> &'static str {
    match kind {
        Web3QuoteKind::Swap => "web3_swap_execute",
        Web3QuoteKind::Bridge => "web3_bridge_execute",
        Web3QuoteKind::DappCall => "web3_dapp_execute",
    }
}

fn kind_name(kind: Web3QuoteKind) -> &'static str {
    match kind {
        Web3QuoteKind::Swap => "swap",
        Web3QuoteKind::Bridge => "bridge",
        Web3QuoteKind::DappCall => "dapp call",
    }
}

fn request_text(request: &serde_json::Value, key: &str) -> Option<String> {
    match request.get(key)? {
        serde_json::Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_owned()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn same_address(left: &str, right: &str) -> bool {
    if left.starts_with("0x") || left.starts_with("0X") {
        left.eq_ignore_ascii_case(right)
    } else {
        left == right
    }
}

fn marked_address(address: Option<String>, own_addresses: &[String]) -> String {
    match address {
        None => "this wallet".to_owned(),
        Some(address) if own_addresses.iter().any(|own| same_address(own, &address)) => address,
        Some(address) => format!("{address} (not this wallet)"),
    }
}

/// The fixed facts a person approves for `prepared`, in display order. Only
/// the named request fields are read, whatever else the request carries.
fn approval_fields(
    prepared: &PreparedQuote,
    own_addresses: &[String],
) -> Vec<(&'static str, String)> {
    let request = &prepared.request;
    let text = |key| request_text(request, key).unwrap_or_else(|| "unspecified".to_owned());
    let address = |key| marked_address(request_text(request, key), own_addresses);
    match prepared.response.kind {
        Web3QuoteKind::Swap => {
            let mut fields = vec![
                ("chainId", text("chainId")),
                ("tokenIn", text("tokenIn")),
                ("tokenInAmount", text("tokenInAmount")),
                ("tokenOut", text("tokenOut")),
                ("recipient", address("tokenOutRecipient")),
            ];
            if request_text(request, "senderAddress").is_some() {
                fields.push(("sender", address("senderAddress")));
            }
            fields
        }
        Web3QuoteKind::Bridge => vec![
            ("srcChainId", text("srcChainId")),
            ("srcChainTokenIn", text("srcChainTokenIn")),
            ("srcChainTokenInAmount", text("srcChainTokenInAmount")),
            ("dstChainId", text("dstChainId")),
            ("dstChainTokenOut", text("dstChainTokenOut")),
            ("recipient", address("dstChainTokenOutRecipient")),
            (
                "srcOrderAuthority",
                address("srcChainOrderAuthorityAddress"),
            ),
            (
                "dstOrderAuthority",
                address("dstChainOrderAuthorityAddress"),
            ),
        ],
        Web3QuoteKind::DappCall => {
            let calldata = request_text(request, "calldata").unwrap_or_default();
            let hex = calldata.strip_prefix("0x").unwrap_or(&calldata);
            vec![
                (
                    "evmNetwork",
                    request_text(request, "evmNetwork")
                        .unwrap_or_else(|| "ethereum_mainnet".to_owned()),
                ),
                ("contract", text("contractAddress")),
                (
                    "valueRaw",
                    request_text(request, "valueRaw").unwrap_or_else(|| "0".to_owned()),
                ),
                ("selector", format!("0x{}", hex.get(..8).unwrap_or(hex))),
                ("calldataBytes", (hex.len() / 2).to_string()),
            ]
        }
    }
}

/// The approval card's arguments. `target` is the line the chat card shows.
fn approval_facts(prepared: &PreparedQuote, own_addresses: &[String]) -> serde_json::Value {
    let chain = prepared.response.signing_chain.as_str();
    let fields = approval_fields(prepared, own_addresses);
    let mut target = format!(
        "{} signed by the {chain} wallet",
        kind_name(prepared.response.kind)
    );
    for (label, value) in &fields {
        target.push_str(&format!(" · {label}: {value}"));
    }
    let facts: serde_json::Map<String, serde_json::Value> = fields
        .into_iter()
        .map(|(label, value)| (label.to_owned(), serde_json::Value::String(value)))
        .collect();
    serde_json::json!({
        "quote_id": prepared.response.quote_id,
        "kind": prepared.response.kind,
        "signing_chain": chain,
        "facts": facts,
        "target": target,
    })
}

/// Ask the person in the chat to approve this exact quote. Without a gate, or
/// outside a desktop chat turn, the answer is no.
pub(super) async fn approve(
    gate: Option<&ApprovalGate>,
    prepared: &PreparedQuote,
    own_addresses: &[String],
) -> Result<(), wallet::WalletCallError> {
    let tool = execute_tool(prepared.response.kind);
    let Some(gate) = gate else {
        return Err(wallet::WalletCallError::InvalidInput(format!(
            "{tool} needs a person's approval and no approval gate is running"
        )));
    };
    match gate
        .intercept_forced(
            tool,
            "Sign and broadcast this exact transaction",
            approval_facts(prepared, own_addresses),
        )
        .await
    {
        GateOutcome::Allow => Ok(()),
        GateOutcome::Deny { reason } => Err(wallet::WalletCallError::InvalidInput(reason)),
    }
}

fn ledger_record(
    prepared: &PreparedQuote,
    origin: &ExecutionOrigin,
    status: LedgerStatus,
    now_ms: u64,
) -> LedgerRecord {
    let request = &prepared.request;
    let (token, amount, recipient) = match prepared.response.kind {
        Web3QuoteKind::Swap => ("tokenIn", "tokenInAmount", "tokenOutRecipient"),
        Web3QuoteKind::Bridge => (
            "srcChainTokenIn",
            "srcChainTokenInAmount",
            "dstChainTokenOutRecipient",
        ),
        Web3QuoteKind::DappCall => ("", "valueRaw", "contractAddress"),
    };
    LedgerRecord {
        id: uuid::Uuid::new_v4().to_string(),
        quote_id: prepared.response.quote_id.clone(),
        created_at_ms: now_ms,
        updated_at_ms: now_ms,
        origin: origin.label().into(),
        origin_class: origin.class().into(),
        policy_applied: false,
        chain: prepared.response.signing_chain.as_str().into(),
        evm_network: request_text(request, "evmNetwork"),
        asset_symbol: String::new(),
        token_address: request_text(request, token),
        to_address: request_text(request, recipient).unwrap_or_default(),
        amount_raw: request_text(request, amount).unwrap_or_else(|| "0".into()),
        status,
        transaction_hash: None,
        error: None,
        kind: LedgerKind::Web3,
        account_index: 0,
    }
}

pub(super) fn ledger_unavailable(error: anyhow::Error) -> wallet::WalletCallError {
    wallet::WalletCallError::Failed(format!("wallet spend ledger is unavailable: {error:#}"))
}

/// Record `prepared` as `pending` unless an earlier attempt of the same quote
/// may have moved funds.
pub(super) fn reserve_attempt(
    ledger: &SpendLedger,
    origin: &ExecutionOrigin,
    prepared: &PreparedQuote,
    now_ms: u64,
) -> Result<LedgerRecord, wallet::WalletCallError> {
    let quote_id = &prepared.response.quote_id;
    let reserved = ledger
        .reserve(|records| {
            match records.iter().rev().find(|record| {
                record.kind == LedgerKind::Web3
                    && &record.quote_id == quote_id
                    && record.status.counts_against_caps()
            }) {
                Some(earlier) => Err(refusal(
                    RefusalKind::AlreadyAttempted,
                    format!(
                        "quote {quote_id} was already executed (status {:?}); it is never retried",
                        earlier.status
                    ),
                )),
                None => Ok(ledger_record(
                    prepared,
                    origin,
                    LedgerStatus::Pending,
                    now_ms,
                )),
            }
        })
        .map_err(ledger_unavailable)?;
    reserved.map_err(|refused| wallet::WalletCallError::InvalidInput(refused.to_string()))
}

pub(super) fn record_refusal(
    ledger: &SpendLedger,
    origin: &ExecutionOrigin,
    prepared: &PreparedQuote,
    error: &wallet::WalletCallError,
) {
    let mut record = ledger_record(prepared, origin, LedgerStatus::Refused, wall_clock_ms());
    record.error = Some(error.to_string());
    if let Err(error) = ledger.put(&record) {
        tracing::warn!(%error, "[modules:web3] could not record a refusal");
    }
}

pub(super) fn finish_attempt(
    ledger: &SpendLedger,
    mut record: LedgerRecord,
    result: &Result<serde_json::Value, wallet::WalletCallError>,
) {
    record.updated_at_ms = record.created_at_ms.max(wall_clock_ms());
    match result {
        Ok(executed) => {
            record.status = LedgerStatus::Broadcast;
            record.transaction_hash = executed
                .get("transactionHash")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
        }
        Err(error) => {
            record.status = LedgerStatus::InDoubt;
            record.error = Some(error.to_string());
        }
    }
    if let Err(error) = ledger.put(&record) {
        tracing::warn!(%error, record_id = %record.id, "[modules:web3] could not update the ledger");
    }
}

#[cfg(test)]
#[path = "web3_execution_tests.rs"]
mod tests;
