use clap::Parser;
use efms::config::{self, Cli, Config};
use efms::environment::Environment;
use efms::error::EfmError;
use efms::server::create_router;
use efms::services::EventBus;
use rmcp::ServiceExt;
use tokio::net::TcpListener;
use tracing::info;

#[tokio::main]
async fn main() -> Result<(), EfmError> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "efms=info".into()),
        )
        .init();

    let cli = Cli::parse();
    let cwd = std::env::current_dir()?;

    match cli {
        Cli::Init => {
            config::init(&cwd)?;
            info!("initialized .efms/ in {}", cwd.display());
        }
        Cli::Status => {
            let status = efms::status::check(&cwd).await?;
            print!("{}", efms::display::status::format(&status));
        }
        Cli::Test(args) => {
            let results = if let Some(name) = &args.module {
                vec![efms::modules::run_one(&cwd, name).await?]
            } else {
                efms::modules::run_all(&cwd).await?
            };
            print!("{}", efms::display::test::format(&results));
            if results.iter().any(|r| !r.passed) {
                std::process::exit(1);
            }
        }
        Cli::Mcp => {
            let service = efms::tools::EfmsTools::new(cwd);
            let transport = rmcp::transport::io::stdio();
            let server = service
                .serve(transport)
                .await
                .map_err(|e| EfmError::Server(format!("mcp server error: {e}")))?;
            server
                .waiting()
                .await
                .map_err(|e| EfmError::Server(format!("mcp server error: {e}")))?;
        }
        Cli::Start(args) => {
            let config = Config::resolve(&cwd, &args)?;
            let port = config.port;
            let pid_file = Config::pid_file(&cwd);

            // Check if already running.
            if pid_file.exists() {
                if let Ok(pid_str) = std::fs::read_to_string(&pid_file) {
                    if let Ok(pid) = pid_str.trim().parse::<u32>() {
                        // Check if process is alive.
                        if is_process_alive(pid) {
                            return Err(EfmError::Server(format!(
                                "efms is already running (pid {pid})"
                            )));
                        }
                    }
                }
                // Stale PID file — remove it.
                let _ = std::fs::remove_file(&pid_file);
            }

            let bus = EventBus::new();
            let mut env = Environment::from_config(&config.environment, &cwd, bus.clone());
            env.start()?;

            let addr = format!("0.0.0.0:{port}");
            let listener = TcpListener::bind(&addr).await?;

            // Write PID file.
            let pid = std::process::id();
            std::fs::write(&pid_file, pid.to_string())?;

            info!("efms server listening on {addr} (pid {pid})");
            info!("websocket: ws://localhost:{port}/events");
            info!("health: http://localhost:{port}/health");

            axum::serve(listener, create_router(bus))
                .with_graceful_shutdown(shutdown_signal())
                .await?;

            // Clean up PID file on graceful shutdown.
            let _ = std::fs::remove_file(&pid_file);
            env.stop()?;
            info!("shutdown complete");
        }
        Cli::Stop => {
            let pid_file = Config::pid_file(&cwd);
            if !pid_file.exists() {
                println!("efms is not running");
                return Ok(());
            }

            let pid_str = std::fs::read_to_string(&pid_file)?;
            let pid: u32 = pid_str
                .trim()
                .parse()
                .map_err(|_| EfmError::Server("invalid pid file".to_string()))?;

            if !is_process_alive(pid) {
                let _ = std::fs::remove_file(&pid_file);
                println!("efms is not running (cleaned up stale pid file)");
                return Ok(());
            }

            // Send SIGTERM.
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGTERM);
            }
            println!("stopped efms (pid {pid})");
            let _ = std::fs::remove_file(&pid_file);
        }
    }

    Ok(())
}

fn is_process_alive(pid: u32) -> bool {
    unsafe { libc::kill(pid as libc::pid_t, 0) == 0 }
}

async fn shutdown_signal() {
    tokio::signal::ctrl_c()
        .await
        .expect("failed to listen for ctrl+c");
    info!("received shutdown signal");
}
