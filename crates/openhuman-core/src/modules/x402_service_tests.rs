//! Budget and service-identity behavior for the Wallet x402 adapter.

use super::*;

#[test]
fn budget_defaults_and_environment_overrides_match_the_host_contract() {
    let defaults = budget_from(|_| None);
    assert_eq!(defaults, (1_000_000, 10_000_000, 100_000_000));

    let configured = budget_from(|name| match name {
        "OPENHUMAN_X402_PER_REQUEST_MAX" => Some("2500".to_string()),
        "OPENHUMAN_X402_DAILY_MAX" => Some("not-a-number".to_string()),
        "OPENHUMAN_X402_MONTHLY_MAX" => Some("9000000".to_string()),
        _ => None,
    });
    assert_eq!(configured, (2_500, 10_000_000, 9_000_000));
}

fn service_with(budget: (u64, u64, u64)) -> X402Service {
    X402Service {
        workspace: PathBuf::from("/workspace"),
        accounts: tinywallet_bus::wire::WalletAccountsResponse {
            configured: true,
            accounts: Vec::new(),
        },
        host_budget: budget,
        config: X402ConfigResponse {
            workspace_dir: "/workspace".into(),
            session_id: "x402-test".into(),
            per_request_max_atomic: budget.0,
            daily_max_atomic: budget.1,
            monthly_max_atomic: budget.2,
        },
        handle: X402ServiceHandle {
            handle: "handle".into(),
        },
    }
}

#[test]
fn an_updated_budget_keeps_the_service_open_while_the_host_budget_is_unchanged() {
    let host_budget = budget_from(|_| None);
    let mut service = service_with(host_budget);
    service.config.per_request_max_atomic = 10;
    service.config.daily_max_atomic = 20;
    service.config.monthly_max_atomic = 30;
    assert!(service.opened_for(
        &service.workspace.clone(),
        &service.accounts.clone(),
        host_budget
    ));
}

#[test]
fn a_changed_host_budget_workspace_or_account_set_reopens_the_service() {
    let host_budget = budget_from(|_| None);
    let service = service_with(host_budget);
    let workspace = service.workspace.clone();
    let accounts = service.accounts.clone();
    assert!(!service.opened_for(&workspace, &accounts, (1, 2, 3)));
    assert!(!service.opened_for(&PathBuf::from("/other"), &accounts, host_budget));
    let unconfigured = tinywallet_bus::wire::WalletAccountsResponse {
        configured: false,
        accounts: Vec::new(),
    };
    assert!(!service.opened_for(&workspace, &unconfigured, host_budget));
}
