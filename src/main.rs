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
        Cli::Ingest(args) => {
            let adapter = efms::adapters::get_adapter(&args.adapter)
                .ok_or_else(|| EfmError::Server(format!("unknown adapter: {}", args.adapter)))?;
            let db = efms::db::Db::open(&cwd)?;

            // Read JSON from stdin.
            let mut input = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)?;
            let value: serde_json::Value = serde_json::from_str(&input)?;
            adapter.ingest(&db, &value)?;
        }
        Cli::Import(args) => {
            let adapter = efms::adapters::get_adapter(&args.adapter)
                .ok_or_else(|| EfmError::Server(format!("unknown adapter: {}", args.adapter)))?;
            let path = if args.latest {
                adapter.find_latest_transcript(&cwd)?
            } else if let Some(p) = args.path {
                p
            } else {
                return Err(EfmError::Server(
                    "provide a path or use --latest".to_string(),
                ));
            };

            let db = efms::db::Db::open(&cwd)?;
            let result = adapter.import_transcript(&db, &path)?;
            println!(
                "imported {} traces into session {}",
                result.traces_imported, result.session_id
            );
        }
        Cli::Traces(args) => {
            let db = efms::db::Db::open(&cwd)?;
            match args.command {
                efms::config::TracesCommand::Sessions { limit } => {
                    let sessions = db.list_sessions(limit)?;
                    print!("{}", efms::display::traces::format_sessions(&sessions));
                }
                efms::config::TracesCommand::Show { session, limit } => {
                    let sid = db.resolve_session_id(&session)?;
                    let traces = db.get_traces_limited(&sid, limit)?;
                    print!("{}", efms::display::traces::format_traces(&traces, &sid));
                }
                efms::config::TracesCommand::Summary { session } => {
                    let sid = db.resolve_session_id(&session)?;
                    let counts = db.trace_counts_by_action(&sid)?;
                    print!("{}", efms::display::traces::format_summary(&counts, &sid));
                }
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
