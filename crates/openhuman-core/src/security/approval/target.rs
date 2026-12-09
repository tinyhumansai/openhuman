//! What an approval covers: the name a stored "Always allow" is keyed by and
//! the one-line summary the approval card shows.

use std::borrow::Cow;

use serde_json::Value;

use super::summarize_action;

const COMPOSIO_EXECUTE_TOOL: &str = "composio_execute";
const INVALID_COMPOSIO_APPROVAL_NAME: &str = "composio_execute:<invalid-action>";
const MCP_TOOL_CALL_TOOL: &str = "mcp_registry_tool_call";
const INVALID_MCP_APPROVAL_NAME: &str = "mcp_registry_tool_call:<invalid-target>";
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

/// Stable identity used by persistent approval grants.
///
/// `composio_execute` and `mcp_registry_tool_call` each carry many actions
/// under one tool name, so their identity names the action itself.
pub(crate) fn approval_tool_name<'a>(tool_name: &'a str, args: &'a Value) -> Cow<'a, str> {
    match tool_name {
        COMPOSIO_EXECUTE_TOOL => match trimmed(args, "tool") {
            Some(slug) => Cow::Owned(format!("{COMPOSIO_EXECUTE_TOOL}:{slug}")),
            None => Cow::Borrowed(INVALID_COMPOSIO_APPROVAL_NAME),
        },
        MCP_TOOL_CALL_TOOL => match (trimmed(args, "server_id"), trimmed(args, "tool_name")) {
            (Some(server), Some(tool)) => {
                Cow::Owned(format!("{MCP_TOOL_CALL_TOOL}:{server}:{tool}"))
            }
            _ => Cow::Borrowed(INVALID_MCP_APPROVAL_NAME),
        },
        _ => Cow::Borrowed(tool_name),
    }
}

fn call_summary(tool_name: &str, args: &Value) -> String {
    if tool_name == MCP_TOOL_CALL_TOOL {
        if let (Some(server), Some(tool)) = (trimmed(args, "server_id"), trimmed(args, "tool_name"))
        {
            let bytes = serde_json::to_vec(args).map(|b| b.len()).unwrap_or(0);
            return format!("{tool_name}(server={server}, tool={tool}, {bytes} bytes)");
        }
    }
    summarize_action(tool_name, args)
}

/// The target of a prepared wallet transfer: the exact transfer when the quote
/// is known, otherwise an identity no stored grant can name.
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
    let network = quote
        .evm_network
        .map_or(quote.chain.as_str(), |network| network.as_str());
    let asset = quote
        .token_address
        .as_deref()
        .unwrap_or(&quote.asset_symbol);
    ApprovalTarget {
        identity: format!(
            "{tool_name}:{network}:{}:{asset}:{}",
            quote.to_address, quote.amount_raw
        ),
        summary: format!(
            "Send {} {} to {} on {network}",
            quote.amount_formatted, quote.asset_symbol, quote.to_address
        ),
    }
}

/// Resolve what approving this call covers.
pub(crate) async fn approval_target(tool_name: &str, args: &Value) -> ApprovalTarget {
    #[cfg(feature = "web3")]
    if tool_name == crate::web3::wallet::automation_tools::WALLET_EXECUTE_PREPARED_TOOL {
        let quote = match trimmed(args, "quoteId") {
            Some(quote_id) => crate::modules::wallet_service::prepared_quote(quote_id).await,
            None => None,
        };
        return wallet_target(tool_name, args, quote.as_ref());
    }
    ApprovalTarget {
        identity: approval_tool_name(tool_name, args).into_owned(),
        summary: call_summary(tool_name, args),
    }
}

#[cfg(test)]
#[path = "target_tests.rs"]
mod tests;
