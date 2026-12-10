use super::*;
use serde_json::json;

fn mcp(server: &str, tool: &str) -> Value {
    json!({ "server_id": server, "tool_name": tool, "arguments": { "body": "hello" } })
}

#[test]
fn an_mcp_call_is_identified_and_summarized_by_its_server_and_tool() {
    let target = approval_target("mcp_registry_tool_call", &mcp(" alpha ", " send_message "));
    assert_eq!(target.identity, "mcp_registry_tool_call:alpha:send_message");
    assert_eq!(
        target.summary,
        summarize_action("mcp_registry_tool_call", &mcp(" alpha ", " send_message "))
    );

    let same = approval_target("mcp_registry_tool_call", &mcp("alpha", "send_message"));
    let other_server = approval_target("mcp_registry_tool_call", &mcp("beta", "send_message"));
    let other_tool = approval_target("mcp_registry_tool_call", &mcp("alpha", "delete_message"));
    assert_eq!(target.identity, same.identity);
    assert_ne!(target.identity, other_server.identity);
    assert_ne!(target.identity, other_tool.identity);
}

#[test]
fn colons_in_server_or_tool_names_do_not_collide() {
    let a = approval_target("mcp_registry_tool_call", &mcp("alpha:beta", "send"));
    let b = approval_target("mcp_registry_tool_call", &mcp("alpha", "beta:send"));
    assert_ne!(a.identity, b.identity);
    assert!(is_grantable(&a.identity));
}

#[test]
fn an_overlong_mcp_identity_is_bounded_and_still_distinct() {
    let long = "t".repeat(400);
    let a = approval_target("mcp_registry_tool_call", &mcp("alpha", &long));
    let b = approval_target("mcp_registry_tool_call", &mcp("alpha", &format!("{long}x")));
    assert!(a.identity.len() <= 256);
    assert!(is_grantable(&a.identity));
    assert_ne!(a.identity, b.identity);
}

#[test]
fn an_mcp_call_without_a_server_or_tool_shares_no_identity_with_a_real_target() {
    for args in [
        json!({}),
        json!({ "server_id": "alpha" }),
        json!({ "server_id": " ", "tool_name": "send_message" }),
        json!({ "server_id": "alpha", "tool_name": 7 }),
    ] {
        let target = approval_target("mcp_registry_tool_call", &args);
        assert_eq!(target.identity, "mcp_registry_tool_call:<invalid-target>");
        assert_eq!(
            target.summary,
            summarize_action("mcp_registry_tool_call", &args)
        );
    }
}

#[test]
fn composio_and_plain_tools_keep_their_identity_and_summary() {
    let args = json!({ "tool": " GMAIL_SEND_EMAIL " });
    let composio = approval_target("composio_execute", &args);
    assert_eq!(composio.identity, "composio_execute:GMAIL_SEND_EMAIL");
    assert_eq!(
        composio.summary,
        summarize_action("composio_execute", &args)
    );
    assert_ne!(
        composio.identity,
        approval_target("composio_execute", &json!({ "tool": "GMAIL_DELETE_EMAIL" })).identity
    );
    assert_eq!(
        approval_target("composio_execute", &json!({})).identity,
        "composio_execute:<invalid-action>"
    );

    let args = json!({ "channel": "general", "server_id": "alpha", "tool_name": "x" });
    let plain = approval_target("slack_post", &args);
    assert_eq!(plain.identity, "slack_post");
    assert_eq!(plain.summary, summarize_action("slack_post", &args));
}

#[test]
fn placeholder_identities_are_never_grantable() {
    for identity in [
        "composio_execute:<invalid-action>",
        "mcp_registry_tool_call:<invalid-target>",
        "wallet_execute_prepared:<unavailable>",
    ] {
        assert!(!is_grantable(identity), "{identity}");
    }
    assert!(is_grantable("mcp_registry_tool_call:alpha:send_message"));
    assert!(is_grantable("slack_post"));
}

#[cfg(feature = "web3")]
mod wallet {
    use super::*;
    use crate::config::test_env::EnvVarGuard;
    use tinywallet_bus::wire::{
        EvmNetwork, PreparedKind, PreparedStatus, PreparedTransaction, WalletChain,
    };

    const TOOL: &str = "wallet_execute_prepared";

    fn quote() -> PreparedTransaction {
        PreparedTransaction {
            quote_id: "quote-1".into(),
            kind: PreparedKind::NativeTransfer,
            chain: WalletChain::Evm,
            evm_network: Some(EvmNetwork::BaseMainnet),
            from_address: "0xalice".into(),
            to_address: "0xbob".into(),
            asset_symbol: "ETH".into(),
            amount_raw: "1500000000000000000".into(),
            amount_formatted: "1.5".into(),
            receive_symbol: None,
            min_receive_raw: None,
            calldata: None,
            token_address: None,
            estimated_fee_raw: "1".into(),
            status: PreparedStatus::AwaitingConfirmation,
            created_at_ms: 1,
            expires_at_ms: u64::MAX,
            notes: vec![],
        }
    }

    fn args() -> Value {
        json!({ "quoteId": "quote-1", "confirmed": true })
    }

    #[test]
    fn a_known_quote_names_the_recipient_amount_asset_and_network() {
        let network = EvmNetwork::BaseMainnet.as_str();
        let target = wallet_target(TOOL, &args(), Some(&quote()));
        assert_eq!(
            target.summary,
            format!("Send 1.5 ETH to 0xbob on {network}")
        );
        assert!(target.identity.starts_with("wallet_execute_prepared:"));
        for detail in ["0xalice", "0xbob", "1500000000000000000", network] {
            assert!(!target.identity.contains(detail), "{detail}");
        }
        assert!(target.identity.len() <= 256);
    }

    #[test]
    fn each_field_of_the_transfer_changes_the_identity() {
        let base = wallet_target(TOOL, &args(), Some(&quote())).identity;
        let changed: [fn(&mut PreparedTransaction); 6] = [
            |quote| quote.from_address = "0xdave".into(),
            |quote| quote.to_address = "0xcarol".into(),
            |quote| quote.amount_raw = "2500000000000000000".into(),
            |quote| quote.evm_network = Some(EvmNetwork::EthereumMainnet),
            |quote| quote.asset_symbol = "USDC".into(),
            |quote| quote.token_address = Some("0xtoken".into()),
        ];
        for change in changed {
            let mut other = quote();
            change(&mut other);
            assert_ne!(wallet_target(TOOL, &args(), Some(&other)).identity, base);
        }
    }

    #[test]
    fn a_chain_without_an_evm_network_is_named_by_its_chain() {
        let mut solana = quote();
        solana.chain = WalletChain::Solana;
        solana.evm_network = None;
        let target = wallet_target(TOOL, &args(), Some(&solana));
        assert!(target.summary.contains(" on solana-"));
        assert_ne!(
            target.identity,
            wallet_target(TOOL, &args(), Some(&quote())).identity
        );
    }

    #[test]
    fn the_solana_cluster_is_part_of_the_identity() {
        let mut solana = quote();
        solana.chain = WalletChain::Solana;
        solana.evm_network = None;
        let _guard = crate::web3::wallet::test_support::RPC_ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let before = std::env::var_os("OPENHUMAN_SOLANA_CLUSTER");
        let devnet = {
            let _env = EnvVarGuard::set("OPENHUMAN_SOLANA_CLUSTER", "devnet");
            wallet_target(TOOL, &args(), Some(&solana))
        };
        let mainnet = {
            let _env = EnvVarGuard::set("OPENHUMAN_SOLANA_CLUSTER", "mainnet");
            wallet_target(TOOL, &args(), Some(&solana))
        };
        assert_ne!(devnet.identity, mainnet.identity);
        assert!(devnet.summary.ends_with(" on solana-devnet"));
        assert_eq!(std::env::var_os("OPENHUMAN_SOLANA_CLUSTER"), before);
    }

    #[test]
    fn a_quote_the_wallet_does_not_hold_gets_the_placeholder_identity() {
        let args = json!({ "quoteId": "target-tests-unknown-quote", "confirmed": true });
        for args in [args, json!({ "confirmed": true })] {
            let target = approval_target(TOOL, &args);
            assert_eq!(target.identity, "wallet_execute_prepared:<unavailable>");
            assert!(!is_grantable(&target.identity));
            assert_eq!(target.summary, summarize_action(TOOL, &args));
        }
    }
}
