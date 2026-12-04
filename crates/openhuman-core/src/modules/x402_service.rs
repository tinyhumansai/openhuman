//! User-scoped lifecycle for the module-owned x402 ledger.

use crate::core::runtime::DispatchCtx;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use zeroize::Zeroize;

use tinywallet_bus::names::methods;
use tinywallet_bus::wire::{
    X402CloseRequest, X402ConfigResponse, X402ConfigureRequest, X402DetailedSpendingSummary,
    X402ListPaymentsRequest, X402ListPaymentsResponse, X402PreparePaymentRequest,
    X402PreparePaymentResponse, X402RecordPaymentRequest, X402ServiceHandle,
    X402UpdateBudgetRequest,
};

use crate::config::Config;

use super::wallet::{self, WalletCallError};

pub(crate) use super::wallet_host::X402RpcPermitOutcome;

/// Prepare and sign a 402 challenge inside TinyWallet. Both supported rails'
/// secret material is sent only through the attested confidential call; the
/// module parses the challenge and selects the matching chain.
pub(crate) async fn prepare_payment(
    ctx: &DispatchCtx,
    config: &Config,
    url: String,
    payment_required: String,
    owner: Option<tinywallet_bus::wire::QuoteOwner>,
) -> Result<(X402ServiceHandle, X402PreparePaymentResponse), WalletCallError> {
    prepare(ctx, config, url, payment_required, owner, None, None)
        .await
        .0
}

/// [`prepare_payment`] for a direct `openhuman.x402_fetch` RPC caller, which
/// has no turn to approve through. The host's authorization callback approves
/// this payment only while a one-shot permit for `url` is active, and only
/// within `max_amount_atomic` and the per-request budget. The permit is
/// installed while the service lock is held, so it can only be matched by this
/// preparation. Returns how the permit was used so a refusal is recognisable.
pub(crate) async fn prepare_capped_payment(
    ctx: &DispatchCtx,
    config: &Config,
    url: String,
    payment_required: String,
    max_amount_atomic: u64,
    network: Option<String>,
) -> (
    Result<(X402ServiceHandle, X402PreparePaymentResponse), WalletCallError>,
    X402RpcPermitOutcome,
) {
    prepare(
        ctx,
        config,
        url,
        payment_required,
        None,
        Some(max_amount_atomic),
        network,
    )
    .await
}

/// Answer a Sign-In-With-X (CAIP-122) challenge with the wallet's EVM key.
/// TinyWallet builds and signs the message itself and refuses a challenge
/// whose domain or URI is not the requested URL's host, so this is never a
/// sign-anything primitive. Pays nothing and reserves no budget.
pub(crate) async fn sign_in(
    ctx: &DispatchCtx,
    config: &Config,
    url: String,
    payment_required: String,
) -> Result<tinywallet_bus::wire::X402SignInResponse, WalletCallError> {
    let secret = signing_secret(ctx, config, crate::web3::wallet::WalletChain::Evm).await?;
    let mut request = tinywallet_bus::wire::X402SignInRequest {
        url,
        payment_required,
        secret,
    };
    let response = wallet::call_confidential(config, methods::X402_SIGN_IN, &request).await;
    request.secret.mnemonic.zeroize();
    response
}

async fn prepare(
    ctx: &DispatchCtx,
    config: &Config,
    url: String,
    payment_required: String,
    owner: Option<tinywallet_bus::wire::QuoteOwner>,
    rpc_cap: Option<u64>,
    network: Option<String>,
) -> (
    Result<(X402ServiceHandle, X402PreparePaymentResponse), WalletCallError>,
    X402RpcPermitOutcome,
) {
    let mut active = service().lock().await;
    if let Err(error) = ensure_service(ctx, config, &mut active).await {
        return (Err(error), X402RpcPermitOutcome::Unused);
    }
    let Some(service_handle) = active.as_ref().map(|current| current.handle.clone()) else {
        return (
            Err(WalletCallError::Failed(
                "x402 service is unavailable".into(),
            )),
            X402RpcPermitOutcome::Unused,
        );
    };

    let secrets = async {
        let evm = signing_secret(ctx, config, crate::web3::wallet::WalletChain::Evm).await?;
        let solana = signing_secret(ctx, config, crate::web3::wallet::WalletChain::Solana).await?;
        Ok::<_, WalletCallError>((evm, solana))
    };
    let (evm, solana) = match secrets.await {
        Ok(secrets) => secrets,
        Err(error) => return (Err(error), X402RpcPermitOutcome::Unused),
    };
    let permit_url = url.clone();
    let mut request = X402PreparePaymentRequest {
        service: service_handle.clone(),
        url,
        payment_required,
        owner,
        secret: evm,
        additional_secrets: vec![solana],
        network,
    };
    let call = wallet::call_confidential(config, methods::X402_PREPARE_PAYMENT, &request);
    let (response, outcome) = match rpc_cap {
        Some(max_amount_atomic) => {
            super::wallet_host::with_x402_rpc_permit(&permit_url, max_amount_atomic, call).await
        }
        None => (call.await, X402RpcPermitOutcome::Unused),
    };
    request.secret.mnemonic.zeroize();
    for secret in &mut request.additional_secrets {
        secret.mnemonic.zeroize();
    }
    drop(active);
    (response.map(|response| (service_handle, response)), outcome)
}

/// Record the retry result through the same module-owned payment ledger.
pub(crate) async fn record_payment(
    config: &Config,
    service: X402ServiceHandle,
    payment_id: String,
    response_status: u16,
    settlement_response: Option<String>,
) -> Result<(), WalletCallError> {
    wallet::call(
        config,
        methods::X402_RECORD_PAYMENT,
        X402RecordPaymentRequest {
            service,
            payment_id,
            response_status,
            settlement_response,
        },
    )
    .await
}

async fn signing_secret(
    ctx: &DispatchCtx,
    config: &Config,
    chain: crate::web3::wallet::WalletChain,
) -> Result<tinywallet_bus::wire::SecretMaterial, WalletCallError> {
    let stored = crate::web3::wallet::secret_material(ctx, chain, 0)
        .await
        .map_err(WalletCallError::Failed)?;
    let phrase = crate::credentials::ops::decrypt_secret(config, &stored.encrypted_mnemonic)
        .await
        .map_err(|error| WalletCallError::Failed(error.to_string()))?
        .value;
    Ok(tinywallet_bus::wire::SecretMaterial {
        mnemonic: phrase,
        derivation_path: stored.derivation_path,
        chain: chain.to_chain(),
    })
}

struct X402Service {
    workspace: PathBuf,
    accounts: tinywallet_bus::wire::WalletAccountsResponse,
    host_budget: (u64, u64, u64),
    config: X402ConfigResponse,
    handle: X402ServiceHandle,
}

impl X402Service {
    fn opened_for(
        &self,
        workspace: &std::path::Path,
        accounts: &tinywallet_bus::wire::WalletAccountsResponse,
        host_budget: (u64, u64, u64),
    ) -> bool {
        self.workspace == workspace && &self.accounts == accounts && self.host_budget == host_budget
    }
}

/// The per-request budget of the active ledger, readable from the module's
/// authorization callback without the service lock (which the confidential
/// prepare call holds). Zero until a service is configured.
static ACTIVE_PER_REQUEST_MAX: AtomicU64 = AtomicU64::new(0);

/// The per-request x402 budget in atomic units: the active ledger's, else the
/// configured default. Used by the host's automation approval as a second
/// check after the module's own budget reservation.
pub(crate) fn per_request_max_atomic() -> u64 {
    match ACTIVE_PER_REQUEST_MAX.load(Ordering::Acquire) {
        0 => budget_from(|name| std::env::var(name).ok()).0,
        value => value,
    }
}

static X402_SERVICE: OnceLock<tokio::sync::Mutex<Option<X402Service>>> = OnceLock::new();
static X402_SHUTDOWN_HOOK_REGISTERED: AtomicBool = AtomicBool::new(false);

fn service() -> &'static tokio::sync::Mutex<Option<X402Service>> {
    X402_SERVICE.get_or_init(|| tokio::sync::Mutex::new(None))
}

async fn ensure_service(
    ctx: &DispatchCtx,
    config: &Config,
    active: &mut Option<X402Service>,
) -> Result<(), WalletCallError> {
    register_shutdown_hook();
    let workspace = config.workspace_dir.clone();
    let accounts = super::wallet_host::wallet_accounts_snapshot(ctx)
        .await
        .map_err(WalletCallError::Failed)?;
    let budget = budget_from(|name| std::env::var(name).ok());

    if active
        .as_ref()
        .is_some_and(|current| !current.opened_for(&workspace, &accounts, budget))
    {
        if let Some(current) = active.as_ref() {
            wallet::call::<_, ()>(
                config,
                methods::X402_CLOSE,
                X402CloseRequest {
                    service: current.handle.clone(),
                },
            )
            .await?;
        }
        *active = None;
    }

    if active.is_none() {
        // The module's ledger opens on its storage: bring the payments file of
        // an earlier install across first (once per workspace, best effort).
        if !super::import_legacy_x402(ctx, &workspace).await {
            // Opening the ledger without the earlier payments would restore the
            // spending allowance; stay inactive and retry on the next call.
            return Err(WalletCallError::Unavailable(
                "x402 legacy payment import failed; the service is not opened".to_string(),
            ));
        }
        let service_config = X402ConfigResponse {
            workspace_dir: workspace.display().to_string(),
            session_id: format!("x402-{}", uuid::Uuid::new_v4()),
            per_request_max_atomic: budget.0,
            daily_max_atomic: budget.1,
            monthly_max_atomic: budget.2,
        };
        let handle: X402ServiceHandle = wallet::call(
            config,
            methods::X402_CONFIGURE,
            X402ConfigureRequest {
                config: service_config.clone(),
            },
        )
        .await?;
        ACTIVE_PER_REQUEST_MAX.store(service_config.per_request_max_atomic, Ordering::Release);
        *active = Some(X402Service {
            workspace,
            accounts,
            host_budget: budget,
            config: service_config,
            handle,
        });
    }
    Ok(())
}

/// Close the active module ledger on sign-out after joining any current
/// operation. If close fails, the handle stays cached so a later lifecycle
/// attempt can retry instead of silently abandoning pending reservations.
pub(crate) async fn close_service(config: &Config) -> Result<(), WalletCallError> {
    register_shutdown_hook();
    let mut active = service().lock().await;
    let Some(current) = active.as_ref() else {
        return Ok(());
    };
    wallet::call::<_, ()>(
        config,
        methods::X402_CLOSE,
        X402CloseRequest {
            service: current.handle.clone(),
        },
    )
    .await?;
    *active = None;
    Ok(())
}

fn register_shutdown_hook() {
    if X402_SHUTDOWN_HOOK_REGISTERED.swap(true, Ordering::AcqRel) {
        return;
    }
    crate::core::shutdown::register(|| async {
        X402_SHUTDOWN_HOOK_REGISTERED.store(false, Ordering::Release);
        let mut active = service().lock().await;
        let Some(current) = active.as_ref() else {
            return;
        };
        // A shutdown hook carries no context of its own.
        let Ok(config) = DispatchCtx::host_default().load_config().await else {
            tracing::warn!(
                "[modules:x402] could not load configuration to close service at shutdown"
            );
            return;
        };
        match wallet::call::<_, ()>(
            &config,
            methods::X402_CLOSE,
            X402CloseRequest {
                service: current.handle.clone(),
            },
        )
        .await
        {
            Ok(()) => *active = None,
            Err(error) => {
                tracing::warn!(%error, "[modules:x402] failed to close service at shutdown")
            }
        }
    });
}

async fn with_service<R, F, Fut>(
    ctx: &DispatchCtx,
    config: &Config,
    operation: F,
) -> Result<R, WalletCallError>
where
    F: FnOnce(X402ServiceHandle) -> Fut,
    Fut: std::future::Future<Output = Result<R, WalletCallError>>,
{
    let mut active = service().lock().await;
    ensure_service(ctx, config, &mut active).await?;
    let handle = active
        .as_ref()
        .ok_or_else(|| WalletCallError::Failed("x402 service is unavailable".into()))?
        .handle
        .clone();
    operation(handle).await
}

/// Read the module-owned spending totals and budgets.
pub(crate) async fn summary(
    ctx: &DispatchCtx,
    config: &Config,
) -> Result<X402DetailedSpendingSummary, WalletCallError> {
    let config = config.clone();
    let operation_config = config.clone();
    with_service(ctx, &config, move |service| async move {
        wallet::call(
            &operation_config,
            methods::X402_SPENDING_SUMMARY_DETAILED,
            tinywallet_bus::wire::X402SummaryRequest { service },
        )
        .await
    })
    .await
}

/// Read recent module-owned payment records.
pub(crate) async fn list_payments(
    ctx: &DispatchCtx,
    config: &Config,
    limit: u64,
) -> Result<X402ListPaymentsResponse, WalletCallError> {
    let config = config.clone();
    let operation_config = config.clone();
    with_service(ctx, &config, move |service| async move {
        wallet::call(
            &operation_config,
            methods::X402_LIST_PAYMENTS,
            X402ListPaymentsRequest { service, limit },
        )
        .await
    })
    .await
}

/// Update live module-owned spending limits without replacing the ledger.
pub(crate) async fn update_budget(
    ctx: &DispatchCtx,
    config: &Config,
    per_request_max_atomic: Option<u64>,
    daily_max_atomic: Option<u64>,
    monthly_max_atomic: Option<u64>,
) -> Result<tinywallet_bus::wire::X402SpendingSummary, WalletCallError> {
    let mut active = service().lock().await;
    ensure_service(ctx, config, &mut active).await?;
    let current = active
        .as_mut()
        .ok_or_else(|| WalletCallError::Failed("x402 service is unavailable".into()))?;
    let result: tinywallet_bus::wire::X402SpendingSummary = wallet::call(
        config,
        methods::X402_UPDATE_BUDGET,
        X402UpdateBudgetRequest {
            service: current.handle.clone(),
            per_request_max_atomic,
            daily_max_atomic,
            monthly_max_atomic,
        },
    )
    .await?;
    current.config.per_request_max_atomic = result.per_request_max_atomic;
    ACTIVE_PER_REQUEST_MAX.store(result.per_request_max_atomic, Ordering::Release);
    current.config.daily_max_atomic = result.daily_max_atomic;
    current.config.monthly_max_atomic = result.monthly_max_atomic;
    Ok(result)
}

fn budget_from(get: impl Fn(&str) -> Option<String>) -> (u64, u64, u64) {
    let mut per_request_max_atomic = 1_000_000;
    let mut daily_max_atomic = 10_000_000;
    let mut monthly_max_atomic = 100_000_000;
    if let Some(value) = get("OPENHUMAN_X402_PER_REQUEST_MAX").and_then(|value| value.parse().ok())
    {
        per_request_max_atomic = value;
    }
    if let Some(value) = get("OPENHUMAN_X402_DAILY_MAX").and_then(|value| value.parse().ok()) {
        daily_max_atomic = value;
    }
    if let Some(value) = get("OPENHUMAN_X402_MONTHLY_MAX").and_then(|value| value.parse().ok()) {
        monthly_max_atomic = value;
    }
    (per_request_max_atomic, daily_max_atomic, monthly_max_atomic)
}

#[cfg(test)]
#[path = "x402_service_tests.rs"]
mod tests;
