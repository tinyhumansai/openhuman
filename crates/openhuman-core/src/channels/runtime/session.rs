//! Host-owned logout generation and cancellation for channel orchestration.
use std::future::Future;
use std::sync::{Arc, LazyLock, Mutex};
use tokio_util::sync::CancellationToken;

struct SessionState {
    token: CancellationToken,
    paused: bool,
}

/// Controls one listener-service generation and its post-logout restart signal.
#[derive(Clone)]
pub(crate) struct ChannelSessionController(Arc<ControllerState>);

struct ControllerState {
    session: Mutex<SessionState>,
    resume: tokio::sync::Notify,
    service: tokio::sync::watch::Sender<ServiceStatus>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ServiceState {
    Idle,
    Running,
    Failed,
}

#[derive(Clone, Copy)]
struct ServiceStatus {
    generation: u64,
    state: ServiceState,
}

const RESTART_ACKNOWLEDGEMENT: std::time::Duration = std::time::Duration::from_secs(20);

impl ChannelSessionController {
    fn new() -> Self {
        Self(Arc::new(ControllerState {
            session: Mutex::new(SessionState {
                token: CancellationToken::new(),
                paused: false,
            }),
            resume: tokio::sync::Notify::new(),
            service: tokio::sync::watch::channel(ServiceStatus {
                generation: 0,
                state: ServiceState::Idle,
            })
            .0,
        }))
    }

    fn set_service(&self, state: ServiceState) {
        self.0.service.send_modify(|status| {
            if state == ServiceState::Running {
                status.generation += 1;
            }
            status.state = state;
        });
    }

    /// Restart the running generation and wait until its replacement has
    /// started. Returns `false` when the service has stopped for good, or when
    /// the replacement is not confirmed in time, so the caller can report that
    /// the listeners may not be coming back.
    async fn restart_acknowledged(&self, within: std::time::Duration) -> bool {
        let mut service = self.0.service.subscribe();
        let before = *service.borrow();
        self.restart();
        match before.state {
            ServiceState::Failed => false,
            ServiceState::Idle => true,
            ServiceState::Running => {
                let replaced = service.wait_for(|status| {
                    status.generation > before.generation || status.state == ServiceState::Failed
                });
                match tokio::time::timeout(within, replaced).await {
                    Ok(Ok(status)) => status.state != ServiceState::Failed,
                    _ => false,
                }
            }
        }
    }

    fn current(&self) -> CancellationToken {
        self.0
            .session
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .token
            .clone()
    }

    fn invalidate(&self) {
        let mut state = self
            .0
            .session
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.token.cancel();
        state.token = CancellationToken::new();
        state.paused = true;
    }

    fn restart(&self) {
        let mut state = self
            .0
            .session
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.token.cancel();
        state.token = CancellationToken::new();
    }

    fn resume(&self) {
        let resumed = {
            let mut state = self
                .0
                .session
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if state.paused {
                state.paused = false;
                true
            } else {
                false
            }
        };
        if resumed {
            self.0.resume.notify_one();
        }
    }

    async fn wait_for_resume(&self) -> CancellationToken {
        loop {
            let resumed = self.0.resume.notified();
            let token = {
                let state = self
                    .0
                    .session
                    .lock()
                    .unwrap_or_else(|error| error.into_inner());
                (!state.paused).then(|| state.token.clone())
            };
            if let Some(token) = token {
                return token;
            }
            resumed.await;
        }
    }
}

static SESSION: LazyLock<ChannelSessionController> = LazyLock::new(ChannelSessionController::new);

pub(crate) fn channel_session() -> CancellationToken {
    SESSION.current()
}

pub(crate) fn invalidate_channel_session() {
    SESSION.invalidate();
}

/// Resume channel listeners after a credential has been successfully installed.
pub(crate) fn resume_channel_service() {
    SESSION.resume();
}

/// Stop the running listener generation so a fresh one loads the saved channel
/// config, and report whether its replacement is
/// running (or still starting). `false` means the service stopped and will not
/// come back until the app restarts.
pub(crate) async fn restart_channel_service_acknowledged() -> bool {
    SESSION.restart_acknowledged(RESTART_ACKNOWLEDGEMENT).await
}

fn spawn_channel_service_with<F, Fut>(
    dispatch: &crate::core::runtime::DispatchCtx,
    controller: ChannelSessionController,
    mut run: F,
) -> tokio::task::JoinHandle<()>
where
    F: FnMut(CancellationToken) -> Fut + Send + 'static,
    Fut: Future<Output = anyhow::Result<()>> + Send + 'static,
{
    dispatch.spawn(async move {
        // A logout can race the service task's first poll. Do not let a
        // service created during that window start with the replacement
        // token before a credential has been installed again.
        let mut session = controller.wait_for_resume().await;
        loop {
            controller.set_service(ServiceState::Running);
            if let Err(error) = run(session.clone()).await {
                tracing::error!(domain = "channels", operation = "service", error = %error, "channel service generation stopped");
                // In particular, a failed close must retain ownership and
                // stop here instead of admitting a second listener against
                // the still-live generation.
                controller.set_service(ServiceState::Failed);
                return;
            }
            controller.set_service(ServiceState::Idle);
            if !session.is_cancelled() {
                return;
            }
            session = controller.wait_for_resume().await;
        }
    })
}

pub(crate) fn spawn_current_channel_service_with<F, Fut>(
    dispatch: &crate::core::runtime::DispatchCtx,
    run: F,
) -> tokio::task::JoinHandle<()>
where
    F: FnMut(CancellationToken) -> Fut + Send + 'static,
    Fut: Future<Output = anyhow::Result<()>> + Send + 'static,
{
    spawn_channel_service_with(dispatch, SESSION.clone(), run)
}

/// Stop the host dispatch generation on logout, even with independent model auth.
pub(super) async fn run_in_session(
    session: CancellationToken,
    runtime: impl Future<Output = anyhow::Result<()>>,
) -> anyhow::Result<()> {
    tokio::select! {
        biased;
        _ = session.cancelled() => Ok(()),
        result = runtime => result,
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
