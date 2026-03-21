use clap::Parser;
use efm::config::Cli;
use efm::environment::{filesystem::FilesystemEnvironment, Environment};
use efm::error::EfmError;
use efm::models::EnvironmentEvent;
use efm::server::create_router;
use efm::services::EventBus;
use tokio::net::TcpListener;
use tracing::info;

#[tokio::main]
async fn main() -> Result<(), EfmError> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "efm=info".into()),
        )
        .init();

    let cli = Cli::parse();

    match cli {
        Cli::Serve(args) => {
            let watch = args.watch.canonicalize().unwrap_or(args.watch);
            let port = args.port;
            let bus = EventBus::new();

            // Bridge environment events into the event bus.
            let (env_tx, mut env_rx) = tokio::sync::mpsc::unbounded_channel::<EnvironmentEvent>();
            let bridge_bus = bus.clone();
            tokio::spawn(async move {
                while let Some(event) = env_rx.recv().await {
                    info!("event: {}", event.kind);
                    bridge_bus.push(event).await;
                }
            });

            // Start filesystem environment.
            let mut fs_env = FilesystemEnvironment::new(watch);
            fs_env.start(env_tx)?;

            // Start HTTP server.
            let addr = format!("0.0.0.0:{port}");
            let listener = TcpListener::bind(&addr).await?;
            info!("efm server listening on {addr}");
            info!("websocket: ws://localhost:{port}/events");
            info!("health: http://localhost:{port}/health");

            axum::serve(listener, create_router(bus))
                .with_graceful_shutdown(shutdown_signal())
                .await?;

            fs_env.stop()?;
            info!("shutdown complete");
        }
    }

    Ok(())
}

async fn shutdown_signal() {
    tokio::signal::ctrl_c()
        .await
        .expect("failed to listen for ctrl+c");
    info!("received shutdown signal");
}
