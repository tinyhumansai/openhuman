//! What an approval covers: the name a stored "Always allow" is keyed by and
//! the one-line summary the approval card shows.

use std::borrow::Cow;

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::summarize_action;

const COMPOSIO_EXECUTE_TOOL: &str = "composio_execute";
const INVALID_COMPOSIO_APPROVAL_NAME: &str = "composio_execute:<invalid-action>";
const MCP_TOOL_CALL_TOOL: &str = "mcp_registry_tool_call";
const INVALID_MCP_APPROVAL_NAME: &str = "mcp_registry_tool_call:<invalid-target>";
const MAX_IDENTITY_BYTES: usize = 256;
const UNAVAILABLE_WALLET_APPROVAL_NAME: &str = "wallet_execute_prepared:<unavailable>";

/// The identity and card summary of one approval-bound tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ApprovalTarget {
    pub(crate) identity: String,
    pub(crate) summary: String,
}

fn trimmed<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// Whether "Always allow" may be saved for, and matched against, `identity`.
/// The placeholder identities of an unreadable call never are.
pub(crate) fn is_grantable(identity: &str) -> bool {
    ![
        INVALID_COMPOSIO_APPROVAL_NAME,
        INVALID_MCP_APPROVAL_NAME,
        UNAVAILABLE_WALLET_APPROVAL_NAME,
    ]
    .contains(&identity)
}

fn digest(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part.as_bytes());
    }
    hex::encode(hasher.finalize())
}

fn escape_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for ch in segment.chars() {
        if matches!(ch, ':' | '%') || ch.is_control() {
            let mut buf = [0u8; 4];
            for byte in ch.encode_utf8(&mut buf).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn mcp_identity(server: &str, tool: &str) -> String {
    let identity = format!(
        "{MCP_TOOL_CALL_TOOL}:{}:{}",
        escape_segment(server),
        escape_segment(tool)
    );
    if identity.len() <= MAX_IDENTITY_BYTES {
        return identity;
    }
    format!("{MCP_TOOL_CALL_TOOL}:%{}", digest(&[server, tool]))
}

/// `composio_execute` and `mcp_registry_tool_call` each carry many actions
/// under one tool name, so their identity names the action itself.
fn approval_tool_name<'a>(tool_name: &'a str, args: &'a Value) -> Cow<'a, str> {
    match tool_name {
        COMPOSIO_EXECUTE_TOOL => match trimmed(args, "tool") {
            Some(slug) => Cow::Owned(format!("{COMPOSIO_EXECUTE_TOOL}:{slug}")),
            None => Cow::Borrowed(INVALID_COMPOSIO_APPROVAL_NAME),
        },
        MCP_TOOL_CALL_TOOL => match (trimmed(args, "server_id"), trimmed(args, "tool_name")) {
            (Some(server), Some(tool)) => Cow::Owned(mcp_identity(server, tool)),
            _ => Cow::Borrowed(INVALID_MCP_APPROVAL_NAME),
        },
        _ => Cow::Borrowed(tool_name),
    }
}

/// The target of a prepared wallet transfer: the exact transfer from the
/// sending account when the quote is known, otherwise a placeholder identity
/// that is never granted. The identity is a digest so transfer details stay
/// out of the tool name that is logged and shown.
#[cfg(feature = "web3")]
fn wallet_target(
    tool_name: &str,
    args: &Value,
    quote: Option<&tinywallet_bus::wire::PreparedTransaction>,
) -> ApprovalTarget {
    let Some(quote) = quote else {
        return ApprovalTarget {
            identity: UNAVAILABLE_WALLET_APPROVAL_NAME.to_string(),
            summary: summarize_action(tool_name, args),
        };
    };
    let network = match quote.evm_network {
        Some(network) => network.as_str().to_string(),
        None if quote.chain == tinywallet_bus::wire::WalletChain::Solana => {
            format!("solana-{:?}", crate::web3::wallet::solana_cluster()).to_lowercase()
        }
        None => quote.chain.as_str().to_string(),
    };
    let asset = quote
        .token_address
        .as_deref()
        .unwrap_or(&quote.asset_symbol);
    ApprovalTarget {
        identity: format!(
            "{tool_name}:{}",
            digest(&[
                &network,
                &quote.from_address,
                &quote.to_address,
                asset,
                &quote.amount_raw
            ])
        ),
        summary: format!(
            "Send {} {} to {} on {network}",
            quote.amount_formatted, quote.asset_symbol, quote.to_address
        ),
    }
}

/// Resolve what approving this call covers.
pub(crate) fn approval_target(tool_name: &str, args: &Value) -> ApprovalTarget {
    #[cfg(feature = "web3")]
    if tool_name == crate::web3::wallet::automation_tools::WALLET_EXECUTE_PREPARED_TOOL {
        let quote =
            trimmed(args, "quoteId").and_then(crate::modules::wallet_service::prepared_quote);
        return wallet_target(tool_name, args, quote.as_ref());
    }
    ApprovalTarget {
        identity: approval_tool_name(tool_name, args).into_owned(),
        summary: summarize_action(tool_name, args),
    }
}

#[cfg(test)]
#[path = "target_tests.rs"]
mod tests;
