//! Startup ordering and supervision for the single-process relay.

use std::{
    future::Future,
    path::Path,
    sync::{Arc, Mutex},
};

use tokio::{
    net::TcpListener,
    sync::{oneshot, watch},
    task::{JoinError, JoinSet},
};
use tokio_util::sync::CancellationToken;

use crate::{
    clients::telegram::TelegramClient,
    config::{Config, Secret},
    error::AppError,
    handlers::McpHandler,
    repositories::Database,
    routes::McpEndpoint,
    services::{
        cleanup::CleanupService, downloads::DownloadStore, notices::NoticeService,
        polling::PollingService, typing::TypingService,
    },
};

pub mod probe;

/// Load validated settings/secrets and run until a supervised service fails.
/// No process-wide handlers are installed; the binary uses `run_until` with OS signals.
pub async fn run(config_path: &Path) -> Result<(), AppError> {
    run_until(config_path, std::future::pending()).await
}

/// The embedding host supplies cancellation without installing global signal handlers.
/// Await this future after signaling shutdown to drain admitted outbound bookkeeping.
pub async fn run_until(
    config_path: &Path,
    shutdown: impl Future<Output = ()>,
) -> Result<(), AppError> {
    let config = Config::load(config_path)?;
    let secrets = config.load_secrets()?;
    let telegram = TelegramClient::new(&config, &secrets.bot_token)?;
    let app = Application::new(
        &config,
        telegram,
        secrets.auth_token.as_ref(),
        secrets.delegation_token.as_ref(),
    )?;
    let listener = TcpListener::bind(config.server.listen)
        .await
        .map_err(|_| AppError::McpUnavailable)?;
    app.serve(listener, shutdown).await
}

struct Application {
    handler: Arc<McpHandler>,
    endpoint: McpEndpoint,
    polling: PollingService,
    notices: NoticeService,
    cleanup: CleanupService,
    typing: TypingService,
    downloads: DownloadStore,
    stop: CancellationToken,
}

impl Application {
    fn new(
        config: &Config,
        telegram: TelegramClient,
        auth: Option<&Secret>,
        host_auth: Option<&Secret>,
    ) -> Result<Self, AppError> {
        let database = Arc::new(Mutex::new(Database::open_with_history(
            &config.storage,
            &config.limits,
            &config.history,
            auth.is_some(),
        )?));
        let handler = Arc::new(McpHandler::new(database.clone(), telegram.clone(), config)?);
        let typing = handler.typing();
        let downloads = handler.downloads();
        let cleanup =
            CleanupService::new(database.clone(), &config.storage)?.with_typing(typing.clone());
        let polling = PollingService::new(database.clone(), telegram.clone(), config)?;
        let notices = NoticeService::new(database, telegram, config)?;
        let stop = CancellationToken::new();
        let endpoint = McpEndpoint::new_with_delegation(
            config,
            auth,
            host_auth,
            handler.clone(),
            stop.clone(),
        )?;
        Ok(Self {
            handler,
            endpoint,
            polling,
            notices,
            cleanup,
            typing,
            downloads,
            stop,
        })
    }

    async fn serve(
        self,
        listener: TcpListener,
        shutdown: impl Future<Output = ()>,
    ) -> Result<(), AppError> {
        self.serve_ready(listener, shutdown, None).await
    }

    async fn serve_ready(
        self,
        listener: TcpListener,
        shutdown: impl Future<Output = ()>,
        ready: Option<oneshot::Sender<()>>,
    ) -> Result<(), AppError> {
        let Self {
            handler,
            endpoint,
            polling,
            notices,
            cleanup,
            typing,
            downloads,
            stop,
        } = self;
        // Drop/cancellation unwinds the SDK and every owned service task too.
        let _cancel = stop.clone().drop_guard();
        let _admission = StopAdmission(handler.clone());
        let (stopping, receive) = watch::channel(false);
        let (cleanup_ready, startup) = oneshot::channel();
        let mut workers = JoinSet::new();
        let cleanup_stop = receive.clone();
        workers.spawn(async move {
            let result = cleanup.run_ready(cleanup_stop, Some(cleanup_ready)).await;
            ("cleanup", result)
        });
        tokio::pin!(shutdown);
        let result = async {
            tokio::select! {
                biased;
                _ = &mut shutdown => return Ok(()),
                result = workers.join_next() => return service_exit(result),
                ready = startup => { ready.map_err(|_| AppError::ServiceStopped)?; }
            }
            let poll_stop = receive.clone();
            workers.spawn(async move { ("polling", polling.run(poll_stop).await) });
            workers.spawn(async move { ("notices", notices.run(receive).await) });
            workers.spawn(async move { ("downloads", downloads.run_maintenance().await) });
            workers.spawn(async move { ("mcp", endpoint.serve(listener).await) });
            let typing_stop = stop.clone();
            let observe_handler = handler.clone();
            workers.spawn(async move {
                (
                    "delivery",
                    tokio::select! {
                        biased;
                        _ = typing_stop.cancelled() => Ok(()),
                        _ = typing.failed() => Err(AppError::ServiceStopped),
                        _ = observe_handler.outbound_failed() => Err(AppError::ServiceStopped),
                    },
                )
            });
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "Relay started");
            if let Some(ready) = ready {
                let _ = ready.send(());
            }
            tokio::select! {
                biased;
                _ = &mut shutdown => Ok(()),
                result = workers.join_next() => service_exit(result),
            }
        }
        .await;
        // Fence new effects before cancelling transport/long-lived callers. Already
        // executing ingress transactions are synchronous and finish before yielding.
        handler.stop();
        stop.cancel();
        stopping.send_replace(true);
        let mut result = result;
        while let Some(exited) = workers.join_next().await {
            // During requested shutdown, normal exits are expected; failures still surface.
            let failure = match exited {
                Ok((_, Ok(()))) => continue,
                other => service_exit(Some(other)),
            };
            if result.is_ok() {
                result = failure;
            }
        }
        let drained = handler.drain().await;
        if result.is_ok() {
            result = drained;
        }
        result
    }
}

// Dropping run_until still closes admission; graceful draining requires awaiting it.
struct StopAdmission(Arc<McpHandler>);

impl Drop for StopAdmission {
    fn drop(&mut self) {
        self.0.stop();
    }
}

type ServiceResult = Result<(&'static str, Result<(), AppError>), JoinError>;

fn service_exit(result: Option<ServiceResult>) -> Result<(), AppError> {
    match result {
        Some(Ok((service, result))) => {
            let error = result.err().unwrap_or(AppError::ServiceStopped);
            tracing::error!(service, code = error.code(), "Supervised service stopped");
            Err(error)
        }
        // JoinError may contain a private panic payload. Never format it.
        _ => Err(AppError::ServiceStopped),
    }
}

#[cfg(test)]
mod tests;
