use clap::Parser;
use efms::config::{self, Cli, Config};
use efms::environment::Environment;
use efms::error::EfmError;
use efms::server::create_router;
use efms::services::EventBus;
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
        Cli::Ingest(args) => {
            let db = efms::db::Db::open(&cwd)?;

            // Read JSON from stdin.
            let mut input = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)?;
            let value: serde_json::Value = serde_json::from_str(&input)?;

            let adapter = if args.adapter == "auto" {
                efms::adapters::detect_adapter(&value)
            } else {
                efms::adapters::get_adapter(&args.adapter)
                    .ok_or_else(|| EfmError::Server(format!("unknown adapter: {}", args.adapter)))?
            };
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
        Cli::DownloadModel => {
            efms::classifier::download::download_model(&cwd).await?;
        }
        Cli::Classify(args) => {
            use efms::classifier::download::default_model_dir;
            use efms::classifier::embedder::Embedder;
            use efms::classifier::store::ClassifierStore;
            use efms::classifier::Classifier;
            use efms::instructions::eval::eval_action;
            use efms::instructions::extract::extract_text;
            use efms::instructions::InstructionSet;
            use efms::models::TraceAction;

            // Read hook JSON from stdin.
            let mut input = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)?;
            let value: serde_json::Value = serde_json::from_str(&input)?;

            let tool_name = value
                .get("tool_name")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            let tool_input = value
                .get("tool_input")
                .cloned()
                .unwrap_or(serde_json::Value::Null);

            let action = TraceAction::ToolCall {
                tool: tool_name.to_string(),
                input: tool_input,
            };

            let extracted = match extract_text(&action) {
                Some(e) => e,
                None => std::process::exit(0), // Nothing to classify — allow.
            };

            // Load config + model.
            let config = Config::load(&cwd)?.unwrap_or_default();
            let model_dir = config
                .model_dir
                .as_ref()
                .map(|d| cwd.join(d))
                .unwrap_or_else(|| default_model_dir(&cwd));

            if !model_dir.join("model.safetensors").exists() {
                std::process::exit(0); // No model — allow.
            }

            let embedder = Embedder::load(&model_dir)
                .map_err(|e| EfmError::Classifier(format!("{e}")))?;

            // Audit against instructions.
            let instructions =
                InstructionSet::load(&cwd, &config.instructions, &embedder)
                    .map_err(|e| EfmError::Classifier(format!("{e}")))?;

            let audit_result = eval_action(&extracted, &instructions, &embedder, 3)
                .map_err(|e| EfmError::Classifier(format!("{e}")))?;

            // Classify if trained.
            let store = ClassifierStore::new(&cwd);
            let head = store.load("default")?.unwrap_or_else(|| {
                efms::classifier::head::LinearHead::new(embedder.hidden_size(), 0.01)
            });
            let classifier = Classifier::with_head(&model_dir, head)?;

            if !classifier.labels().is_empty() {
                if let Ok(pred) = classifier.classify(&extracted.text) {
                    if pred.label == "bad" && pred.confidence >= args.threshold {
                        // Build feedback message.
                        let mut msg = format!(
                            "EFMS: classified as \"{}\" (confidence: {:.0}%)\n",
                            pred.label,
                            pred.confidence * 100.0
                        );
                        for m in &audit_result.matches {
                            if let Some(ref heading) = m.directive.heading {
                                msg.push_str(&format!(
                                    "  relates to: {} (similarity: {:.2})\n",
                                    heading, m.similarity
                                ));
                            }
                        }
                        eprint!("{msg}");
                        std::process::exit(2); // Block.
                    }
                }
            }

            // Allow.
            std::process::exit(0);
        }
        Cli::Label(args) => {
            use efms::classifier::download::default_model_dir;
            use efms::classifier::embedder::Embedder;
            use efms::classifier::store::ClassifierStore;
            use efms::classifier::{Classifier, Example};

            let config = Config::load(&cwd)?.unwrap_or_default();
            let model_dir = config
                .model_dir
                .as_ref()
                .map(|d| cwd.join(d))
                .unwrap_or_else(|| default_model_dir(&cwd));

            let embedder = Embedder::load(&model_dir)
                .map_err(|e| EfmError::Classifier(format!("{e}")))?;
            let store = ClassifierStore::new(&cwd);
            let head = store.load(&args.name)?.unwrap_or_else(|| {
                efms::classifier::head::LinearHead::new(embedder.hidden_size(), 0.01)
            });
            let mut classifier = Classifier::with_head(&model_dir, head)?;

            let example = Example {
                code: args.code,
                label: args.label.clone(),
            };
            let loss = classifier
                .train_step(&example)
                .map_err(|e| EfmError::Classifier(format!("{e}")))?;
            store.save(&args.name, classifier.head())?;

            println!(
                "trained (label: \"{}\", loss: {:.4})\nclassifier \"{}\": {} labels {:?}",
                args.label,
                loss,
                args.name,
                classifier.labels().len(),
                classifier.labels()
            );
        }
        Cli::Eval(args) => {
            use efms::classifier::download::default_model_dir;
            use efms::classifier::embedder::Embedder;
            use efms::instructions::eval::{eval_action, Compliance};
            use efms::instructions::extract::extract_text;
            use efms::instructions::InstructionSet;
            use efms::models::TraceAction;

            // Read hook JSON from stdin.
            let mut input = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)?;
            let value: serde_json::Value = serde_json::from_str(&input)?;

            let tool_name = value
                .get("tool_name")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            let tool_input = value
                .get("tool_input")
                .cloned()
                .unwrap_or(serde_json::Value::Null);

            let action = TraceAction::ToolCall {
                tool: tool_name.to_string(),
                input: tool_input,
            };

            let extracted = match extract_text(&action) {
                Some(e) => e,
                None => {
                    println!("no evaluable content");
                    return Ok(());
                }
            };

            let config = Config::load(&cwd)?.unwrap_or_default();
            let model_dir = config
                .model_dir
                .as_ref()
                .map(|d| cwd.join(d))
                .unwrap_or_else(|| default_model_dir(&cwd));

            let embedder = Embedder::load(&model_dir)
                .map_err(|e| EfmError::Classifier(format!("{e}")))?;
            let instructions =
                InstructionSet::load(&cwd, &config.instructions, &embedder)
                    .map_err(|e| EfmError::Classifier(format!("{e}")))?;

            let result = eval_action(&extracted, &instructions, &embedder, args.top_k)
                .map_err(|e| EfmError::Classifier(format!("{e}")))?;

            println!("evaluating {} action (field: {})\n", result.tool, result.field);
            for (i, m) in result.matches.iter().enumerate() {
                let heading = m.directive.heading.as_deref().unwrap_or("(preamble)");
                let compliance = match m.compliance {
                    Compliance::Compliant => "relevant",
                    Compliance::Violation => "VIOLATION",
                    Compliance::Irrelevant => "weak match",
                };
                let text = m.directive.text.lines()
                    .map(|l| format!("     {l}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                println!(
                    "{}. {} (similarity: {:.2}, {})\n   source: {}:{}-{}\n{}",
                    i + 1,
                    heading,
                    m.similarity,
                    compliance,
                    m.directive.source.display(),
                    m.directive.line_start,
                    m.directive.line_end,
                    text,
                );
            }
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
            if config.mcp {
                info!("mcp: http://localhost:{port}/mcp");
            }

            axum::serve(listener, create_router(bus, config.mcp, cwd.clone()))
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
