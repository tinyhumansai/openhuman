//! Who may execute a prepared Web3 quote, what the person approving it is
//! shown, and its spend-ledger record.

use tinywallet_bus::wire::{Web3QuoteKind, Web3QuoteResponse};

use crate::security::approval::{ApprovalGate, GateOutcome};
use crate::web3::wallet::ledger::{LedgerKind, LedgerRecord, LedgerStatus, SpendLedger};
use crate::web3::wallet::policy::{
    refusal, wall_clock_ms, ExecutionOrigin, PolicyRefusal, RefusalKind, POLICY_REFUSED_PREFIX,
};

use super::wallet;

/// A module quote with the request parameters the host forwarded to get it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PreparedQuote {
    pub(super) request: serde_json::Value,
    pub(super) response: Web3QuoteResponse,
}

/// The refusal for an origin that may never execute a Web3 quote.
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

fn field_text(request: &serde_json::Value, key: &str) -> Option<String> {
    match request.get(key)? {
        serde_json::Value::String(text) if !text.trim().is_empty() => Some(text.trim().to_owned()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// A raw integer amount with comma thousands separators. The approval card is
/// redacted before display, and a long digit run can pass as a card number
/// there; grouped digits cannot, so the person always sees the amount.
fn grouped_amount(text: String) -> String {
    if text.len() <= 3 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return text;
    }
    let mut grouped = String::with_capacity(text.len() + text.len() / 3);
    for (at, digit) in text.chars().enumerate() {
        if at > 0 && (text.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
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
        None => "default (this wallet)".to_owned(),
        Some(address) if own_addresses.iter().any(|own| same_address(own, &address)) => address,
        Some(address) => format!("{address} (not this wallet)"),
    }
}

fn word_address(word: &str) -> Option<String> {
    let zeros = word.get(..24)?;
    (zeros.bytes().all(|byte| byte == b'0')).then(|| format!("0x{}", &word[24..]))
}

fn word_decimal(word: &str) -> Option<String> {
    let mut bytes = (0..word.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(word.get(at..at + 2)?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    let mut digits = Vec::new();
    while bytes.iter().any(|byte| *byte != 0) {
        let mut remainder = 0u32;
        for byte in &mut bytes {
            let value = (remainder << 8) | u32::from(*byte);
            *byte = (value / 10) as u8;
            remainder = value % 10;
        }
        digits.push(char::from(b'0' + remainder as u8));
    }
    if digits.is_empty() {
        digits.push('0');
    }
    Some(digits.iter().rev().collect())
}

/// `transfer`, `approve` and `transferFrom` calldata as readable text; `None` for anything else.
fn decode_token_call(calldata: &str, own_addresses: &[String]) -> Option<String> {
    let hex = calldata.strip_prefix("0x").unwrap_or(calldata);
    if !hex.is_ascii() || hex.len() < 8 {
        return None;
    }
    let (name, labels): (&str, &[&str]) = match hex[..8].to_ascii_lowercase().as_str() {
        "a9059cbb" => ("transfer", &["to", "amount"]),
        "095ea7b3" => ("approve", &["spender", "value"]),
        "23b872dd" => ("transferFrom", &["from", "to", "value"]),
        _ => return None,
    };
    let args = &hex[8..];
    if args.len() != labels.len() * 64 || !args.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut parts = Vec::new();
    for (label, word) in labels.iter().zip(args.as_bytes().chunks(64)) {
        let word = std::str::from_utf8(word).ok()?;
        let value = if matches!(*label, "amount" | "value") {
            grouped_amount(word_decimal(word)?)
        } else {
            let address = word_address(&word.to_ascii_lowercase())?;
            marked_address(Some(address), own_addresses)
        };
        parts.push(format!("{label}: {value}"));
    }
    Some(format!("{name}({})", parts.join(", ")))
}

/// The fixed facts a person approves for `prepared`, in display order.
fn approval_fields(
    prepared: &PreparedQuote,
    own_addresses: &[String],
) -> Vec<(&'static str, String)> {
    let request = &prepared.request;
    let text = |key| field_text(request, key).unwrap_or_else(|| "unspecified".to_owned());
    let auto = |key| field_text(request, key).unwrap_or_else(|| "auto".to_owned());
    let amount = |key| grouped_amount(text(key));
    let address = |key| {
        if request.get(key).and_then(serde_json::Value::as_str) == Some("") {
            "empty".to_owned()
        } else {
            marked_address(field_text(request, key), own_addresses)
        }
    };
    match prepared.response.kind {
        Web3QuoteKind::Swap => {
            let mut fields = vec![
                ("chainId", text("chainId")),
                ("tokenIn", text("tokenIn")),
                ("tokenInAmount", amount("tokenInAmount")),
                ("tokenOut", text("tokenOut")),
                ("slippage", auto("slippage")),
                ("recipient", address("tokenOutRecipient")),
            ];
            if field_text(request, "senderAddress").is_some() {
                fields.push(("sender", address("senderAddress")));
            }
            fields
        }
        Web3QuoteKind::Bridge => vec![
            ("srcChainId", text("srcChainId")),
            ("srcChainTokenIn", text("srcChainTokenIn")),
            ("srcChainTokenInAmount", amount("srcChainTokenInAmount")),
            ("dstChainId", text("dstChainId")),
            ("dstChainTokenOut", text("dstChainTokenOut")),
            (
                "dstChainTokenOutAmount",
                grouped_amount(auto("dstChainTokenOutAmount")),
            ),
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
            let summary = &prepared.response.quote;
            let summary_text =
                |key| field_text(summary, key).unwrap_or_else(|| "unspecified".to_owned());
            let mut fields = vec![
                ("evmNetwork", summary_text("network")),
                ("contract", summary_text("contractAddress")),
                ("valueRaw", grouped_amount(summary_text("valueRaw"))),
            ];
            if let Some(call) = field_text(summary, "calldata")
                .and_then(|calldata| decode_token_call(&calldata, own_addresses))
            {
                fields.push(("call", call));
            }
            fields.push(("calldata", summary_text("calldata")));
            fields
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

/// Ask the person in the desktop chat to approve this exact quote.
pub(super) async fn approve(
    gate: Option<&ApprovalGate>,
    prepared: &PreparedQuote,
    own_addresses: &[String],
) -> Result<(), wallet::WalletCallError> {
    let tool = execute_tool(prepared.response.kind);
    let Some(gate) = gate else {
        return Err(wallet::WalletCallError::InvalidInput(format!(
            "{POLICY_REFUSED_PREFIX} {tool} needs a person's approval and no approval gate is running"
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
    let (source, token, amount, recipient) = match prepared.response.kind {
        Web3QuoteKind::Swap => (
            &prepared.request,
            "tokenIn",
            "tokenInAmount",
            "tokenOutRecipient",
        ),
        Web3QuoteKind::Bridge => (
            &prepared.request,
            "srcChainTokenIn",
            "srcChainTokenInAmount",
            "dstChainTokenOutRecipient",
        ),
        Web3QuoteKind::DappCall => (&prepared.response.quote, "", "valueRaw", "contractAddress"),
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
        evm_network: field_text(source, "network"),
        asset_symbol: String::new(),
        token_address: field_text(source, token),
        to_address: field_text(source, recipient).unwrap_or_default(),
        amount_raw: field_text(source, amount).unwrap_or_else(|| "0".into()),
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
