use clap::Parser;
use std::path::PathBuf;

/// Top-level CLI for the EFM binary.
#[derive(Parser, Debug)]
#[command(name = "efm", about = "Environment Feedback Models server")]
pub enum Cli {
    /// Start the EFM server.
    Serve(ServeArgs),
}

/// Arguments for the `serve` subcommand.
#[derive(Parser, Debug, Clone)]
pub struct ServeArgs {
    /// Directory to watch for filesystem changes.
    #[arg(long)]
    pub watch: PathBuf,

    /// Port to listen on.
    #[arg(long, default_value = "3100")]
    pub port: u16,
}
